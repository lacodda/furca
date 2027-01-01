//! The run: the plan carried out step by step - bump, changelog, gate,
//! commit, push, CI, tag, mirrors, publish, verify, install, deploy, record -
//! with a checkpoint after each.
//!
//! Before the release commit the steps are local and cheap, and a stop
//! there is undone rather than resumed: a red gate puts the files back as
//! they were, and the next run starts from a fresh plan. A fix made on top
//! of uncommitted release edits would ride into `chore(release)` and miss
//! the changelog written before it. After the commit the steps are remote
//! and slow - a push, a CI run, a tag, a publish, the shop windows, the
//! install and the deploy - and `resume` carries a stopped run on from the
//! step it stopped at. The steps after the publish prove what they did
//! (ADR 0008): an install is the release's own bytes, not an exit code.
//!
//! The invariants hold whoever calls: a tag only on a commit whose CI is
//! green; nothing pushed is ever rewritten and a tag is never moved; the
//! changelog gets one new section and keeps the rest; the number is the
//! one the plan proved free.
//!
//! A release goes out from the commit that was pushed, whatever has been
//! committed on top of it since (ADR 0029): only a red CI, which a new commit
//! mends, moves it on. A tag that stands already - a CI that releases in one
//! pass sets it itself - is taken from the remote, not made a second time.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use furca_core::GitRun;
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::bump::{self, Touched};
use crate::changelog;
use crate::channels::{CHANNELS, PutOut};
use crate::config::{PageAssets, Provider, filled};
use crate::due::release_subject;
use crate::error::Error;
use crate::hosting::{Forge, Page, Run, State, Waited, Watch, failures};
use crate::install::{self, InstallTo, Machine, Order};
use crate::patience::{Patience, Patient};
use crate::plan::{Bumps, Release, Sources, Status};
use crate::record::{Record, Shipped};
use crate::registry::Registries;
use crate::verify::{Shops, Web, first_publish};
use crate::{version, workflow};

mod abandon;

pub use abandon::Abandoned;

/// The checkpoint, inside the repository's `.git`: never committed, kept
/// between runs, one per repository.
pub const CHECKPOINT: &str = "furca-release.json";
/// The file a run holds a lock on for as long as it goes, beside its checkpoint.
/// The system lets go of it when the process ends, however it ended, so a run
/// that was killed leaves nothing to clear and a process id reused by something
/// else cannot pass for a run (ADR 0018).
pub const LOCK: &str = "furca-release.lock";

/// The steps of a run, in order.
pub const STEPS: [&str; 15] = [
    "plan",
    "bump",
    "changelog",
    "gate",
    "commit",
    "push",
    "ci",
    "tag",
    "mirrors",
    "publish",
    "verify",
    "install",
    "deploy",
    "notes",
    "record",
];

/// The heading of the list the line's release notes end with.
const LIVE_LIST: &str = "### Checked live";

/// `notes` with the first box of their `Checked live` list ticked; `None` when
/// there is no such list, it is empty, or its first box is ticked already.
/// Everything else stays as it was written, line endings included.
fn tick_first_live_box(notes: &str) -> Option<String> {
    let mut in_list = false;
    let mut at = 0;
    for line in notes.split_inclusive('\n') {
        let trimmed = line.trim();
        if in_list {
            if trimmed.starts_with('#') {
                return None;
            }
            let indent = line.len() - line.trim_start().len();
            if trimmed.starts_with("- [ ]") {
                let start = at + indent;
                return Some(format!("{}- [x]{}", &notes[..start], &notes[start + 5..]));
            }
            if trimmed.starts_with("- [x]") || trimmed.starts_with("- [X]") {
                return None;
            }
        } else if trimmed == LIVE_LIST {
            in_list = true;
        }
        at += line.len();
    }
    None
}

/// How long the registries may take to show a version after its publish
/// workflow passed: crates.io's index lags its API by a minute or two.
const REGISTRY_LAG: Duration = Duration::from_secs(10 * 60);

/// How soon git goes to a remote again after it lost the way there.
const GIT_AGAIN: Duration = Duration::from_secs(15);

/// The forge behind a remote's address, as `release.toml` names its
/// provider; `None` when the address is not one furca can read.
pub type ForgeFor<'a> = dyn Fn(&str, Provider) -> Option<Box<dyn Forge + 'a>> + 'a;

/// What a run asks of the world besides the repository.
pub struct Runner<'a> {
    pub registries: &'a dyn Registries,
    /// Asked whether the links the manifests show answer.
    pub web: &'a dyn Web,
    /// The owner's record; `None` to neither read nor write one.
    pub record: Option<&'a dyn Record>,
    pub forge: &'a ForgeFor<'a>,
    /// Where the install and the deploy happen.
    pub machine: &'a dyn Machine,
    pub now: &'a dyn Fn() -> SystemTime,
    pub sleep: &'a dyn Fn(Duration),
    /// Told of each thing the run does as it does it.
    pub tell: &'a dyn Fn(Told),
}

impl Runner<'_> {
    fn say(&self, step: &'static str, line: &str) {
        (self.tell)(Told::said(step, line));
    }

    /// Has git go to a remote, and go again when it lost the way there: a
    /// release that waited an hour for its CI does not end on a push that met
    /// a broken connection.
    fn over_the_network<T>(
        &self,
        step: &'static str,
        ask: impl FnMut() -> Result<T, furca_core::Error>,
    ) -> Result<T, Error> {
        Ok(Patience {
            every: GIT_AGAIN,
            sleep: self.sleep,
            tell: &|line| self.say(step, line),
        }
        .ask(ask)?)
    }

    /// Tells how the step `name` ended, if it has.
    fn tell_ended(&self, report: &Report, name: &str) {
        if let Some(step) = report.steps.iter().find(|s| s.name == name)
            && step.status != StepStatus::Ahead
        {
            (self.tell)(Told::Ended { step: step.clone() });
        }
    }

    /// Does the step `name`, telling that it began and how it ended.
    fn stepping(
        &self,
        report: &mut Report,
        name: &'static str,
        step: impl FnOnce(&Self, &mut Report) -> Flow,
    ) -> Flow {
        (self.tell)(Told::Began { step: name });
        let flow = step(self, report);
        self.tell_ended(report, name);
        flow
    }
}

/// What a run tells as it goes, for whoever shows it. The [`Report`] it returns
/// is the whole of it; this is the same run, while it is happening.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Told {
    /// A step has started.
    Began { step: &'static str },
    /// A thing the step is doing.
    Said { step: &'static str, line: String },
    /// A step has ended, in this way.
    Ended { step: Step },
}

impl Told {
    fn said(step: &'static str, line: &str) -> Told {
        Told::Said {
            step,
            line: line.to_owned(),
        }
    }
}

/// A run that has not finished, as its checkpoint has it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UnderWay {
    pub tag: String,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub version: Version,
    /// It is past its commit, and `resume` carries it on. Before the commit
    /// there is nothing to carry on: the next run takes its edits back.
    pub resumable: bool,
    /// Every step in order: done, or not reached.
    pub steps: Vec<Step>,
    /// The step `resume` starts from.
    pub next: Option<&'static str>,
}

/// What a run did, step by step, and where it stopped if it did.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Report {
    pub project: String,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub version: Option<Version>,
    pub tag: Option<String>,
    /// The release is out: tagged, published, in every shop window,
    /// installed and deployed where `release.toml` asks, recorded.
    pub released: bool,
    /// Every step in order.
    pub steps: Vec<Step>,
    /// The release commit, once there is one.
    pub commit: Option<String>,
    /// The registries that hold the version.
    pub registries: Vec<String>,
    /// The release page the tag's workflows put out.
    pub page: Option<Page>,
    /// Every git command the run made, in order.
    pub git: Vec<GitRun>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "RunStep"))]
pub struct Step {
    pub name: &'static str,
    pub status: StepStatus,
    pub summary: String,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Done,
    /// There was nothing to do: done before, or not asked for.
    Skipped,
    /// The run stopped here.
    Stopped,
    /// Not reached.
    Ahead,
}

impl Report {
    fn new(project: &str) -> Report {
        Report {
            project: project.to_owned(),
            version: None,
            tag: None,
            released: false,
            steps: STEPS
                .iter()
                .map(|name| Step {
                    name,
                    status: StepStatus::Ahead,
                    summary: String::new(),
                    details: Vec::new(),
                })
                .collect(),
            commit: None,
            registries: Vec::new(),
            page: None,
            git: Vec::new(),
        }
    }

    fn mark(&mut self, name: &str, status: StepStatus, summary: String, details: Vec<String>) {
        if let Some(step) = self.steps.iter_mut().find(|s| s.name == name) {
            step.status = status;
            step.summary = summary;
            step.details = details;
        }
    }

    /// Where the run stopped, if it did.
    pub fn stopped(&self) -> Option<&Step> {
        self.steps.iter().find(|s| s.status == StepStatus::Stopped)
    }
}

/// The checkpoint: what a run has done so far, written after every step.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Checkpoint {
    /// The shape of this file; another number is another furca's.
    format: u32,
    project: String,
    version: Version,
    tag: String,
    /// The last release's tag, if there is one.
    since: Option<String>,
    /// The tags of the other line whose releases have told a part of what is
    /// new since `since`, for an early build.
    #[serde(default)]
    beside: Vec<String>,
    /// The record's stages that go out in this release, first to last.
    #[serde(default)]
    stages: Vec<Version>,
    branch: String,
    remote: String,
    /// The branch on the remote, as a full name.
    merge: String,
    /// What the run has written and not yet committed.
    touched: Vec<Touched>,
    /// The release commit.
    commit: Option<String>,
    /// The commit last pushed.
    pushed: Option<String>,
    /// The commit CI passed on.
    green: Option<String>,
    /// The commit the tag names, once the tag is on the remote.
    tagged: Option<String>,
    /// The run stopped on a workflow of the tag that failed, and said so. A
    /// resume after it judges the release by what is out: the workflow of a
    /// tag cannot be mended, and one run again by hand is no run of the tag's.
    #[serde(default)]
    told_red: bool,
    /// The registries that hold the version, once they do.
    published: Option<Vec<String>>,
    page: Option<Page>,
    /// Every shop window passed.
    #[serde(default)]
    verified: bool,
    /// The install is proven, or none was asked.
    #[serde(default)]
    installed: bool,
    /// The deploy went through, or none was asked.
    #[serde(default)]
    deployed: bool,
}

const FORMAT: u32 = 2;

/// How a step ended: carry on, or stop - the report says where and why.
type Flow = Result<bool, Error>;

/// Run or resume.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Run,
    Resume,
}

impl Release {
    /// Plans the next release and carries it out: bump, changelog, gate,
    /// commit, push, CI, tag, publish, record. Stops at the first step that
    /// is not green; a stop before the commit takes its edits back, a stop
    /// after it is carried on by [`Release::resume`].
    pub fn run(&self, runner: &Runner) -> Result<Report, Error> {
        self.go(runner, Mode::Run)
    }

    /// Carries on a run that stopped after its commit, from the step it
    /// stopped at. A run that stopped before its commit has nothing to carry
    /// on: its edits are taken back and it starts over.
    pub fn resume(&self, runner: &Runner) -> Result<Report, Error> {
        self.go(runner, Mode::Resume)
    }

    /// The run that has not finished here, if there is one: stopped, killed,
    /// or still going in another door.
    pub fn under_way(&self) -> Result<Option<UnderWay>, Error> {
        let Some(state) = load(&self.checkpoint_path())? else {
            return Ok(None);
        };
        let mut report = Report::new(&self.config.project.name);
        let resumable = state.commit.is_some();
        let post = &self.config.post;
        let early = version::is_early(&state.version);
        let passed = [
            ("plan", resumable),
            ("bump", resumable),
            ("changelog", resumable),
            ("gate", resumable),
            ("commit", resumable),
            ("push", state.pushed.is_some()),
            ("ci", state.green.is_some() && state.green == state.pushed),
            ("tag", state.tagged.is_some()),
            ("mirrors", state.published.is_some()),
            ("publish", state.published.is_some()),
            ("verify", state.verified),
            (
                "install",
                state.installed || post.install.is_none() || early,
            ),
            ("deploy", state.deployed || post.deploy.is_none() || early),
        ];
        // A step counts only with every step before it: a commit pushed after
        // a red CI has its `green` behind it, and its place is that step again.
        for (name, _) in passed.iter().take_while(|(_, passed)| *passed) {
            report.mark(
                name,
                StepStatus::Done,
                "before the stop".to_owned(),
                Vec::new(),
            );
        }
        let next = report
            .steps
            .iter()
            .find(|s| s.status == StepStatus::Ahead)
            .map(|s| s.name);
        Ok(Some(UnderWay {
            tag: state.tag,
            version: state.version,
            resumable,
            steps: report.steps,
            next: next.filter(|_| resumable),
        }))
    }

    fn checkpoint_path(&self) -> PathBuf {
        self.repo.git_dir().join(CHECKPOINT)
    }

    fn go(&self, runner: &Runner, mode: Mode) -> Result<Report, Error> {
        let mut report = Report::new(&self.config.project.name);
        let result = self.steps(runner, mode, &mut report);
        report.git = self.repo.git_log();
        result.map(|()| report)
    }

    fn steps(&self, runner: &Runner, mode: Mode, report: &mut Report) -> Result<(), Error> {
        (runner.tell)(Told::Began { step: "plan" });
        // Before the checkpoint is read: a second run would take the edits of
        // the first for ones an interrupted run left behind, and put them back.
        let Some(_held) = hold(&self.repo.git_dir().join(LOCK))? else {
            report.mark(
                "plan",
                StepStatus::Stopped,
                "a run of this release is going already, in a terminal or a window".to_owned(),
                vec!["wait for it to end, then look at where it got to".to_owned()],
            );
            return Ok(());
        };
        let path = self.checkpoint_path();
        let mut state = load(&path)?;
        if let Some(saved) = &state {
            report.version = Some(saved.version.clone());
            report.tag = Some(saved.tag.clone());
            report.commit.clone_from(&saved.commit);
            if saved.commit.is_none() {
                let changed = bump::take_back(&self.root, &saved.touched)?;
                if !changed.is_empty() {
                    report.mark(
                        "plan",
                        StepStatus::Stopped,
                        format!(
                            "an interrupted run of {} left edits that were changed since",
                            saved.tag
                        ),
                        changed
                            .iter()
                            .map(|p| {
                                format!("{p}: put it back as it was, or commit it, then run again")
                            })
                            .chain([format!("then delete .git/{CHECKPOINT}")])
                            .collect(),
                    );
                    return Ok(());
                }
                runner.say(
                    "plan",
                    &format!("took back the edits of an interrupted run of {}", saved.tag),
                );
                remove(&path)?;
                state = None;
            } else if mode == Mode::Run {
                report.mark(
                    "plan",
                    StepStatus::Stopped,
                    format!(
                        "{} is under way past its commit: `furca release resume` carries it on",
                        saved.tag
                    ),
                    Vec::new(),
                );
                return Ok(());
            }
        } else if mode == Mode::Resume {
            report.mark(
                "plan",
                StepStatus::Stopped,
                "no release is under way here: `furca release run` starts one".to_owned(),
                Vec::new(),
            );
            return Ok(());
        }

        let mut state = match state {
            Some(state) => {
                for step in ["plan", "bump", "changelog", "gate", "commit"] {
                    report.mark(
                        step,
                        StepStatus::Done,
                        "before the resume".to_owned(),
                        Vec::new(),
                    );
                    runner.tell_ended(report, step);
                }
                state
            }
            None => match self.local(runner, report)? {
                Some(state) => state,
                None => return Ok(()),
            },
        };
        self.remote(runner, report, &mut state)
    }

    /// The steps up to the release commit. `None` when the run stopped.
    fn local(&self, runner: &Runner, report: &mut Report) -> Result<Option<Checkpoint>, Error> {
        let path = self.checkpoint_path();
        let Some(upstream) = self.repo.upstream()? else {
            report.mark(
                "plan",
                StepStatus::Stopped,
                "HEAD is not on a branch that follows a remote: the release has nowhere to go"
                    .to_owned(),
                Vec::new(),
            );
            return Ok(None);
        };
        let Some(head) = self.repo.head()?.commit else {
            report.mark(
                "plan",
                StepStatus::Stopped,
                "there are no commits".to_owned(),
                Vec::new(),
            );
            return Ok(None);
        };
        // Asked now, while nothing is written: a release commit on a remote
        // whose CI cannot be read is one nobody can tag.
        if (runner.forge)(&upstream.url, self.config.ci.provider).is_none() {
            report.mark(
                "plan",
                StepStatus::Stopped,
                self.no_forge(&upstream.remote, &upstream.url),
                Vec::new(),
            );
            return Ok(None);
        }
        let changed = self.repo.changed_paths()?;
        if !changed.is_empty() {
            report.mark(
                "plan",
                StepStatus::Stopped,
                "the working tree has changes: commit them or put them aside first".to_owned(),
                changed,
            );
            return Ok(None);
        }
        if let Some(tip) = self
            .repo
            .git()
            .remote_ref(&upstream.remote, &upstream.merge)?
            && tip != head
            && !self.repo.is_ancestor(&tip, &head).unwrap_or(false)
        {
            report.mark(
                "plan",
                StepStatus::Stopped,
                format!(
                    "{} has commits this branch does not: pull them first",
                    upstream.tracking.as_deref().unwrap_or(&upstream.merge)
                ),
                Vec::new(),
            );
            return Ok(None);
        }

        let now = (runner.now)();
        let (plan, bumps) = self.survey(&Sources {
            registries: Some(runner.registries),
            record: runner.record,
            now,
        })?;
        let Some(proposed) = plan.proposed.clone() else {
            report.mark(
                "plan",
                StepStatus::Stopped,
                "nothing to release".to_owned(),
                plan.checks.iter().map(|c| c.summary.clone()).collect(),
            );
            return Ok(None);
        };
        report.version = Some(proposed.version.clone());
        report.tag = Some(proposed.tag.clone());
        let notes: Vec<String> = plan
            .checks
            .iter()
            .filter(|c| c.status == Status::Fail || c.status == Status::Warn)
            .flat_map(|c| {
                let word = if c.status == Status::Fail {
                    "fail"
                } else {
                    "warn"
                };
                std::iter::once(format!("{word} {}: {}", c.name, c.summary))
                    .chain(c.details.iter().map(|d| format!("  {d}")))
            })
            .collect();
        if !plan.ready {
            report.mark(
                "plan",
                StepStatus::Stopped,
                format!(
                    "{} is not ready: `furca release plan` says why",
                    proposed.tag
                ),
                notes,
            );
            return Ok(None);
        }
        let mut told = bumps.told.iter().cloned();
        let since = told.next();
        report.mark(
            "plan",
            StepStatus::Done,
            format!(
                "{} {} -> {}",
                plan.project,
                plan.released
                    .as_ref()
                    .map_or("nothing".to_owned(), ToString::to_string),
                proposed.version
            ),
            notes,
        );
        runner.say("plan", &format!("{} is ready", proposed.tag));
        runner.tell_ended(report, "plan");

        let mut state = Checkpoint {
            format: FORMAT,
            project: plan.project.clone(),
            version: proposed.version.clone(),
            tag: proposed.tag.clone(),
            since,
            beside: told.collect(),
            stages: plan
                .stage
                .iter()
                .chain(&plan.together)
                .map(|stage| stage.version.clone())
                .collect(),
            branch: upstream.branch.clone(),
            remote: upstream.remote.clone(),
            merge: upstream.merge.clone(),
            touched: Vec::new(),
            commit: None,
            pushed: None,
            green: None,
            tagged: None,
            told_red: false,
            published: None,
            page: None,
            verified: false,
            installed: false,
            deployed: false,
        };
        save(&path, &state)?;

        let to = proposed.version.to_string();
        if !runner.stepping(report, "bump", |runner, report| {
            self.bump(runner, report, &mut state, &bumps, &to)
        })? {
            return Ok(None);
        }
        if !runner.stepping(report, "changelog", |runner, report| {
            self.changelog(runner, report, &mut state, now)
        })? {
            return Ok(None);
        }
        if !runner.stepping(report, "gate", |runner, report| {
            self.gate(runner, report, &mut state)
        })? {
            return Ok(None);
        }
        if !runner.stepping(report, "commit", |runner, report| {
            self.commit(runner, report, &mut state, &head)
        })? {
            return Ok(None);
        }
        Ok(Some(state))
    }

    fn bump(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
        bumps: &Bumps,
        to: &str,
    ) -> Flow {
        let Bumps {
            fields,
            mentions,
            trigger,
            told: _,
        } = bumps;
        if fields.is_empty() && mentions.is_empty() && trigger.is_none() {
            let Some(made) = self.after_bump(runner, report, state)? else {
                return Ok(false);
            };
            if made.is_empty() {
                report.mark(
                    "bump",
                    StepStatus::Skipped,
                    format!("the files say {to} already"),
                    Vec::new(),
                );
            } else {
                report.mark(
                    "bump",
                    StepStatus::Done,
                    format!(
                        "the files say {to} already; the commands after it changed {}",
                        made.len()
                    ),
                    made,
                );
            }
            return Ok(true);
        }
        let touched = bump::apply(&self.root, fields, mentions, trigger.as_deref(), to)?;
        state.touched = touched;
        save(&self.checkpoint_path(), state)?;
        let details: Vec<String> = fields
            .iter()
            .map(|f| format!("{} {}: {} -> {to}", f.path, f.key, f.version))
            .chain(
                mentions
                    .iter()
                    .map(|m| format!("{} line {}: {}", m.path, m.line, m.text)),
            )
            .chain(
                trigger
                    .iter()
                    .map(|path| format!("{path} on: push ({}) is back", crate::workflow::PUT_BACK)),
            )
            .collect();
        for line in &details {
            runner.say("bump", line);
        }

        // The manifests read back as the new number, every one of them.
        let tracked: BTreeSet<String> = self.repo.tracked_paths()?.into_iter().collect();
        let versions = self.versions(&|p| tracked.contains(p))?;
        let wrong: Vec<String> = versions
            .fields
            .iter()
            .filter(|f| f.version != to)
            .map(|f| format!("{} {} still says {}", f.path, f.key, f.version))
            .collect();
        if !wrong.is_empty() {
            self.stop_local(
                report,
                state,
                "bump",
                "the bump left versions behind".to_owned(),
                wrong,
            )?;
            return Ok(false);
        }
        let Some(made) = self.after_bump(runner, report, state)? else {
            return Ok(false);
        };
        let places = fields.len() + mentions.len();
        let mut summary = match trigger {
            Some(_) => format!("{places} places say {to}; the tag trigger is back"),
            None => format!("{places} places say {to}"),
        };
        if !made.is_empty() {
            summary.push_str(&format!("; the commands after it changed {}", made.len()));
        }
        let mut details = details;
        details.extend(made);
        report.mark("bump", StepStatus::Done, summary, details);
        Ok(true)
    }

    /// Runs the commands `[bump] after` names, now that the new number is
    /// written, and takes what they changed and the files `new` names into the
    /// release's edits, so they are committed with the bump or taken back with
    /// it. What they did, in words; `None` when one failed, made a file nobody
    /// named or did not make one that is, and the run stopped.
    fn after_bump(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
    ) -> Result<Option<Vec<String>>, Error> {
        let bump = &self.config.bump;
        let commands: Vec<&String> = bump.after.iter().filter(|c| !c.trim().is_empty()).collect();
        if commands.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let untracked = || -> Result<BTreeSet<String>, Error> {
            let files = self.repo.status()?.untracked.into_iter();
            Ok(files.map(|file| file.path).collect())
        };
        let expected: BTreeSet<String> = bump
            .new
            .iter()
            .map(|name| filled(name, &state.tag, &state.version))
            .collect();
        let untracked_before = untracked()?;
        // One that is there before its time is kept as it was, for a run that
        // stops.
        let mut earlier: BTreeMap<String, String> = BTreeMap::new();
        for path in untracked_before.intersection(&expected) {
            earlier.insert(path.clone(), self.text_of(path)?);
        }
        for command in commands {
            runner.say("bump", command);
            let code = runner
                .machine
                .shell(command, &self.root)
                .map_err(|source| Error::AfterBump {
                    command: command.clone(),
                    source,
                })?;
            if code != Some(0) {
                let exit = code.map_or("was stopped".to_owned(), |c| format!("exited {c}"));
                self.stop_local(
                    report,
                    state,
                    "bump",
                    format!("`{command}` after the bump {exit}"),
                    vec![
                        "the release edits were taken back".to_owned(),
                        "fix it, commit the fix, then `furca release run` again".to_owned(),
                    ],
                )?;
                return Ok(None);
            }
        }

        // What they changed joins the release's edits: a file the bump wrote is
        // taken as it is now, any other is taken back to what HEAD holds, and a
        // new one is removed again.
        let mut changed = Vec::new();
        for path in self.repo.changed_paths()? {
            let now = self.text_of(&path)?;
            match state.touched.iter_mut().find(|file| file.path == path) {
                Some(file) if file.after == now => {}
                Some(file) => {
                    file.after = now;
                    changed.push(format!(
                        "{path}: changed again by the commands after the bump"
                    ));
                }
                None => {
                    let held = self.repo.file_at("HEAD", &path)?.unwrap_or_default();
                    let before = String::from_utf8(held).map_err(|_| Error::Read {
                        path: self.root.join(&path),
                        source: std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "HEAD holds it as bytes that are not UTF-8",
                        ),
                    })?;
                    state.touched.push(Touched {
                        path: path.clone(),
                        before: Some(before),
                        after: now,
                    });
                    changed.push(format!("{path}: changed by the commands after the bump"));
                }
            }
        }
        let untracked = untracked()?;
        for path in untracked.intersection(&expected) {
            state.touched.push(Touched {
                path: path.clone(),
                before: earlier.remove(path),
                after: self.text_of(path)?,
            });
            changed.push(format!("{path}: made by the commands after the bump"));
        }
        state.touched.sort_by(|a, b| a.path.cmp(&b.path));
        save(&self.checkpoint_path(), state)?;

        let stray: Vec<String> = untracked
            .difference(&untracked_before)
            .filter(|path| !expected.contains(*path))
            .map(|path| {
                format!(
                    "{path}: name it in `bump.new` when each release makes its own, \
                     commit it once by hand, or have the command leave it"
                )
            })
            .collect();
        let mut missing = Vec::new();
        for path in expected.difference(&untracked) {
            if self.repo.file_at("HEAD", path)?.is_none() {
                missing.push(if self.root.join(path).is_file() {
                    format!("{path}: git ignores it, so nothing would commit it")
                } else {
                    format!("{path}: `bump.new` names it, and it is not there")
                });
            }
        }
        let wrong = if !stray.is_empty() {
            "a command after the bump made files git does not track"
        } else if !missing.is_empty() {
            "the commands after the bump did not make every new file"
        } else {
            return Ok(Some(changed));
        };
        let taken_back = "the release edits were taken back".to_owned();
        self.stop_local(
            report,
            state,
            "bump",
            wrong.to_owned(),
            stray
                .into_iter()
                .chain(missing)
                .chain([taken_back])
                .collect(),
        )?;
        Ok(None)
    }

    /// The text of the file at `path`, relative to the root.
    fn text_of(&self, path: &str) -> Result<String, Error> {
        let full = self.root.join(path);
        std::fs::read_to_string(&full).map_err(|source| Error::Read { path: full, source })
    }

    fn changelog(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
        now: SystemTime,
    ) -> Flow {
        let relative = self.config.project.changelog.clone();
        let full = self.root.join(&relative);
        let before = std::fs::read_to_string(&full).map_err(|source| Error::Read {
            path: full.clone(),
            source,
        })?;
        let version = state.version.to_string();
        if changelog::has_section(&before, &version) {
            report.mark(
                "changelog",
                StepStatus::Skipped,
                format!("{relative} has its section for {version} already"),
                Vec::new(),
            );
            return Ok(true);
        }
        let seconds = now
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let section = changelog::section(
            &self.root,
            &self.repo,
            &state
                .since
                .iter()
                .chain(&state.beside)
                .map(String::as_str)
                .collect::<Vec<_>>(),
            &state.tag,
            seconds,
        )?;
        if section.is_empty() {
            report.mark(
                "changelog",
                StepStatus::Skipped,
                format!(
                    "{} shows none of the commits, so {relative} gets no section",
                    changelog::CLIFF
                ),
                Vec::new(),
            );
            return Ok(true);
        }
        let after = changelog::insert(&before, &section);
        let file = Touched {
            path: relative.clone(),
            before: Some(before),
            after,
        };
        bump::write(&self.root, std::slice::from_ref(&file))?;
        state.touched.push(file);
        save(&self.checkpoint_path(), state)?;
        let heading = section.lines().next().unwrap_or_default().to_owned();
        runner.say("changelog", &heading);
        report.mark(
            "changelog",
            StepStatus::Done,
            format!("{heading} in {relative}"),
            section
                .lines()
                .skip(1)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect(),
        );
        Ok(true)
    }

    fn gate(&self, runner: &Runner, report: &mut Report, state: &mut Checkpoint) -> Flow {
        let commands = self.config.gate.commands.clone();
        for command in commands.iter().filter(|c| !c.trim().is_empty()) {
            runner.say("gate", command);
            let code = runner
                .machine
                .shell(command, &self.root)
                .map_err(|source| Error::Gate {
                    command: command.clone(),
                    source,
                })?;
            if code != Some(0) {
                let exit = code.map_or("was stopped".to_owned(), |c| format!("exited {c}"));
                self.stop_local(
                    report,
                    state,
                    "gate",
                    format!("`{command}` {exit}"),
                    vec![
                        "the release edits were taken back".to_owned(),
                        "fix it, commit the fix, then `furca release run` again".to_owned(),
                    ],
                )?;
                return Ok(false);
            }
        }

        // A gate checks; it does not edit. Anything it changed besides the
        // release's own edits would be left out of the release commit.
        let ours: BTreeSet<&str> = state.touched.iter().map(|t| t.path.as_str()).collect();
        let changed: BTreeSet<String> = self.repo.changed_paths()?.into_iter().collect();
        let mut odd: Vec<String> = changed
            .iter()
            .filter(|p| !ours.contains(p.as_str()))
            .map(|p| format!("{p}: changed by the gate"))
            .collect();
        for file in &state.touched {
            let now = std::fs::read_to_string(self.root.join(&file.path)).unwrap_or_default();
            if now != file.after {
                odd.push(format!(
                    "{}: the gate changed the release's edit",
                    file.path
                ));
            }
        }
        if !odd.is_empty() {
            self.stop_local(
                report,
                state,
                "gate",
                "the gate changed files: a gate checks, it does not edit".to_owned(),
                odd,
            )?;
            return Ok(false);
        }
        report.mark(
            "gate",
            StepStatus::Done,
            format!("{} commands passed", commands.len()),
            commands,
        );
        Ok(true)
    }

    fn commit(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
        head: &str,
    ) -> Flow {
        if state.touched.is_empty() {
            state.commit = Some(head.to_owned());
            save(&self.checkpoint_path(), state)?;
            report.commit = Some(head.to_owned());
            report.mark(
                "commit",
                StepStatus::Skipped,
                format!("nothing to commit: {} is the release commit", short(head)),
                Vec::new(),
            );
            return Ok(true);
        }
        let owned: Vec<String> = state.touched.iter().map(|t| t.path.clone()).collect();
        let paths: Vec<&str> = owned.iter().map(String::as_str).collect();
        let message = release_subject(&state.tag);
        let made = self
            .repo
            .git()
            .add(&paths)
            .and_then(|()| self.repo.git().commit(&message));
        let id = match made {
            Ok(id) => id,
            Err(error) => {
                self.stop_local(
                    report,
                    state,
                    "commit",
                    "git did not make the release commit".to_owned(),
                    vec![
                        error.to_string(),
                        "the release edits were taken back".to_owned(),
                    ],
                )?;
                // Unstage what was added, now that the files are back.
                let _ = self.repo.git().reset(&paths);
                return Ok(false);
            }
        };
        state.commit = Some(id.clone());
        state.touched.clear();
        save(&self.checkpoint_path(), state)?;
        runner.say("commit", &format!("{} {message}", short(&id)));
        report.commit = Some(id.clone());
        report.mark(
            "commit",
            StepStatus::Done,
            format!("{} {message}", short(&id)),
            paths.iter().map(|p| (*p).to_owned()).collect(),
        );
        Ok(true)
    }

    /// Stops before the commit: the edits go back and the checkpoint goes.
    fn stop_local(
        &self,
        report: &mut Report,
        state: &Checkpoint,
        step: &str,
        summary: String,
        mut details: Vec<String>,
    ) -> Result<(), Error> {
        let changed = bump::take_back(&self.root, &state.touched)?;
        for path in changed {
            details.push(format!(
                "{path} was changed during the run and is left as it is"
            ));
        }
        remove(&self.checkpoint_path())?;
        report.mark(step, StepStatus::Stopped, summary, details);
        Ok(())
    }

    /// The steps after the release commit.
    fn remote(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
    ) -> Result<(), Error> {
        // By the remote's name, not through the branch checked out now: once
        // the tag is out a resume may be made from any branch.
        let url = self.push_url(&state.remote)?;
        let Some(forge) = (runner.forge)(&url, self.config.ci.provider) else {
            report.mark(
                "push",
                StepStatus::Stopped,
                self.no_forge(&state.remote, &url),
                Vec::new(),
            );
            return Ok(());
        };

        // From here on the run lives on the network for an hour or more, and
        // asks everything there again when a connection breaks. What it says
        // of that belongs to the step it is in.
        let outer = runner.tell;
        let step = Cell::new("push");
        let tell = |told: Told| {
            if let Told::Began { step: began } = &told {
                step.set(began);
            }
            outer(told);
        };
        let line = |line: &str| outer(Told::said(step.get(), line));
        let patience = Patience {
            every: forge.pace().every,
            sleep: runner.sleep,
            tell: &line,
        };
        let (registries, web) = (
            Patient::new(runner.registries, patience),
            Patient::new(runner.web, patience),
        );
        let forge_at = runner.forge;
        let forge_at = |url: &str, provider: Provider| forge_at(url, provider);
        let runner = &Runner {
            registries: &registries,
            web: &web,
            record: runner.record,
            forge: &forge_at,
            machine: runner.machine,
            now: runner.now,
            sleep: runner.sleep,
            tell: &tell,
        };
        let forge = &Patient::new(forge.as_ref(), patience);

        if !runner.stepping(report, "push", |runner, report| {
            self.push(runner, report, state, forge)
        })? {
            return Ok(());
        }
        if !runner.stepping(report, "ci", |runner, report| {
            self.ci(runner, report, state, forge)
        })? {
            return Ok(());
        }
        if !runner.stepping(report, "tag", |runner, report| {
            self.tag(runner, report, state, forge)
        })? {
            return Ok(());
        }
        runner.stepping(report, "mirrors", |runner, report| {
            self.mirrors_step(runner, report, state)?;
            Ok(true)
        })?;
        if !runner.stepping(report, "publish", |runner, report| {
            self.publish(runner, report, state, forge)
        })? {
            return Ok(());
        }
        if !runner.stepping(report, "verify", |runner, report| {
            self.verify_step(runner, report, state, forge)
        })? {
            return Ok(());
        }
        if !runner.stepping(report, "install", |runner, report| {
            self.install_step(runner, report, state, forge)
        })? {
            return Ok(());
        }
        if !runner.stepping(report, "deploy", |runner, report| {
            self.deploy_step(runner, report, state)
        })? {
            return Ok(());
        }
        runner.stepping(report, "notes", |runner, report| {
            self.notes_step(runner, report, state, forge);
            Ok(true)
        })?;
        runner.stepping(report, "record", |runner, report| {
            self.record(runner, report, state, forge)?;
            Ok(true)
        })?;
        remove(&self.checkpoint_path())?;
        report.released = true;
        Ok(())
    }

    /// The address a push to `remote` goes to.
    fn push_url(&self, remote: &str) -> Result<String, Error> {
        Ok(self
            .repo
            .remotes()?
            .into_iter()
            .find(|r| r.name == remote)
            .and_then(|r| r.push_url.or(r.url))
            .unwrap_or_else(|| remote.to_owned()))
    }

    /// Why a run cannot go to `remote`: there is no CI to wait for.
    fn no_forge(&self, remote: &str, url: &str) -> String {
        format!(
            "`{remote}` ({url}) is not a repository on {} furca can read the CI of",
            self.config.ci.provider.label()
        )
    }

    /// The commit the tag names on the release's remote, when the tag stands
    /// there and the release commit is in it. One on another commit is none of
    /// this release's.
    fn standing_tag(
        &self,
        runner: &Runner,
        step: &'static str,
        state: &Checkpoint,
        commit: &str,
    ) -> Result<Option<String>, Error> {
        let name = format!("refs/tags/{}", state.tag);
        let target =
            runner.over_the_network(step, || self.repo.git().remote_ref(&state.remote, &name))?;
        let Some(target) = target else {
            return Ok(None);
        };
        let ours = self.holds(runner, step, state, &name, &target, commit)?;
        Ok(ours.then_some(target))
    }

    /// Whether `target`, which `name` names on the release's remote, has
    /// `commit` in its history. What this clone has not seen is fetched.
    fn holds(
        &self,
        runner: &Runner,
        step: &'static str,
        state: &Checkpoint,
        name: &str,
        target: &str,
        commit: &str,
    ) -> Result<bool, Error> {
        if self.repo.commit(target).is_err() {
            runner.over_the_network(step, || self.repo.git().fetch_refs(&state.remote, &[name]))?;
        }
        Ok(self.repo.is_ancestor(commit, target)?)
    }

    /// Whether CI has nothing good to say of the commit `pushed`: its run
    /// failed, was cancelled by a person or a newer push, or never was, or
    /// another workflow failed on it, while ours may still be going. Such a
    /// commit is mended by a new one. A run still going, passed or left
    /// without a machine is the release's. Another workflow cancelled is no
    /// word against it: a newer push does that to the ones it overtakes.
    fn needs_a_new_commit(
        &self,
        state: &Checkpoint,
        forge: &dyn Forge,
        pushed: &str,
    ) -> Result<bool, Error> {
        let runs = forge.runs(pushed)?;
        let (ours, others): (Vec<_>, Vec<_>) = runs
            .iter()
            .filter(|run| run.reference.as_deref() == Some(state.branch.as_str()))
            .partition(|run| run.workflow == self.config.ci.workflow);
        Ok(ours.first().is_none_or(|run| run.state.red())
            || others.iter().any(|run| run.state == State::Failure))
    }

    fn push(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
        forge: &dyn Forge,
    ) -> Flow {
        let Some(commit) = state.commit.clone() else {
            return Ok(false);
        };
        // The tag names the commit that was pushed and went green. What has
        // been committed since is the next release's: it is not pushed here,
        // and its CI says nothing of this one.
        if state.tagged.is_some() {
            report.mark(
                "push",
                StepStatus::Skipped,
                format!("{} is out: there is nothing left to push", state.tag),
                Vec::new(),
            );
            return Ok(true);
        }
        // Before the first push there is no tag to look for: the plan has
        // proved the number free.
        if state.pushed.is_some()
            && let Some(target) = self.standing_tag(runner, "push", state, &commit)?
        {
            report.mark(
                "push",
                StepStatus::Skipped,
                format!(
                    "{} stands on {} at {} already",
                    state.tag,
                    short(&target),
                    state.remote
                ),
                Vec::new(),
            );
            state.pushed = Some(target);
            save(&self.checkpoint_path(), state)?;
            return Ok(true);
        }
        let Some(head) = self.repo.head()?.commit else {
            return Ok(false);
        };
        if let Some(pushed) = state.pushed.clone()
            && !self.needs_a_new_commit(state, forge, &pushed)?
        {
            let since = (pushed != head)
                .then(|| "what has been committed since is the next release's".to_owned());
            report.mark(
                "push",
                StepStatus::Skipped,
                format!(
                    "{} has {} already: {} goes out from it",
                    state.remote,
                    short(&pushed),
                    state.tag
                ),
                since.into_iter().collect(),
            );
            return Ok(true);
        }
        if !self.repo.is_ancestor(&commit, &head)? {
            report.mark(
                "push",
                StepStatus::Stopped,
                format!("HEAD no longer holds the release commit {}", short(&commit)),
                vec![
                    "a release commit that was pushed stays: check out a branch that has it"
                        .to_owned(),
                ],
            );
            return Ok(false);
        }
        let tip = runner.over_the_network("push", || {
            self.repo.git().remote_ref(&state.remote, &state.merge)
        })?;
        if tip.as_deref() == Some(head.as_str()) {
            report.mark(
                "push",
                StepStatus::Skipped,
                format!("{} has {} already", state.remote, short(&head)),
                Vec::new(),
            );
        } else {
            if let Some(tip) = &tip
                && !self.repo.is_ancestor(tip, &head).unwrap_or(false)
            {
                // The run was killed between its push and the word that it had
                // pushed, and somebody has pushed on top since.
                if state.pushed.is_none()
                    && self.holds(runner, "push", state, &state.merge, tip, &commit)?
                {
                    report.mark(
                        "push",
                        StepStatus::Skipped,
                        format!("{} has {} already", state.remote, short(&commit)),
                        Vec::new(),
                    );
                    state.pushed = Some(commit);
                    save(&self.checkpoint_path(), state)?;
                    return Ok(true);
                }
                report.mark(
                    "push",
                    StepStatus::Stopped,
                    format!(
                        "{} {} moved on: pull, then `furca release resume`",
                        state.remote, state.merge
                    ),
                    Vec::new(),
                );
                return Ok(false);
            }
            let refspec = format!("HEAD:{}", state.merge);
            runner.over_the_network("push", || self.repo.git().push(&state.remote, &[&refspec]))?;
            runner.say(
                "push",
                &format!("{} to {} {}", short(&head), state.remote, state.merge),
            );
            report.mark(
                "push",
                StepStatus::Done,
                format!("{} to {} {}", short(&head), state.remote, state.merge),
                Vec::new(),
            );
        }
        state.pushed = Some(head);
        save(&self.checkpoint_path(), state)?;
        Ok(true)
    }

    fn ci(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
        forge: &dyn Forge,
    ) -> Flow {
        let Some(pushed) = state.pushed.clone() else {
            return Ok(false);
        };
        let green = state.green.as_deref();
        if let Some(green) = green.filter(|green| *green == pushed || state.tagged.is_some()) {
            report.mark(
                "ci",
                StepStatus::Skipped,
                format!("green on {} already", short(green)),
                Vec::new(),
            );
            return Ok(true);
        }
        let workflow = self.config.ci.workflow.clone();
        let branch = state.branch.clone();
        let waited = Watch {
            forge,
            sha: &pushed,
            keep: &|run| run.reference.as_deref() == Some(branch.as_str()),
            expect: &[workflow.as_str()],
            restarted: &[],
            sleep: runner.sleep,
            tell: &|line| runner.say("ci", line),
        }
        .wait()?;
        let lines = run_lines(forge, waited.runs());
        match waited {
            Waited::Green { runs } => {
                let ours = runs.iter().find(|r| r.workflow == workflow);
                if ours.map(|r| r.state) != Some(State::Success) {
                    report.mark(
                        "ci",
                        StepStatus::Stopped,
                        format!(
                            "{workflow} did not pass on {}: a skipped run proves nothing",
                            short(&pushed)
                        ),
                        lines,
                    );
                    return Ok(false);
                }
                state.green = Some(pushed.clone());
                save(&self.checkpoint_path(), state)?;
                report.mark(
                    "ci",
                    StepStatus::Done,
                    format!("{workflow} passed on {}", short(&pushed)),
                    lines,
                );
                Ok(true)
            }
            Waited::Red { .. } => {
                let mut details = lines;
                let commit = state.commit.clone().unwrap_or_else(|| pushed.clone());
                details.push(match self.standing_tag(runner, "ci", state, &commit)? {
                    // A CI that releases in one pass can fail past its tag.
                    Some(_) => format!(
                        "{} stands on it: `furca checks {} --rerun` starts what failed again, then `furca release resume`; `furca release abandon` gives the release up",
                        state.tag,
                        short(&pushed)
                    ),
                    None => "the release commit is pushed and nothing is tagged: fix it with a new commit, then `furca release resume`".to_owned(),
                });
                report.mark(
                    "ci",
                    StepStatus::Stopped,
                    format!("CI failed on {}", short(&pushed)),
                    details,
                );
                Ok(false)
            }
            Waited::Dropped { .. } => {
                let mut details = lines;
                details.push(
                    "the commit is as good as it was: `furca release resume` asks for a machine again"
                        .to_owned(),
                );
                report.mark(
                    "ci",
                    StepStatus::Stopped,
                    format!(
                        "{} had no machine for CI on {}",
                        self.config.ci.provider.label(),
                        short(&pushed)
                    ),
                    details,
                );
                Ok(false)
            }
            Waited::Missing { missing, .. } => {
                report.mark(
                    "ci",
                    StepStatus::Stopped,
                    format!(
                        "{} did not start on {}: does its trigger cover {branch}?",
                        missing.join(", "),
                        short(&pushed)
                    ),
                    vec![format!(
                        "start it by hand at {}, then `furca release resume`",
                        forge.actions_url()
                    )],
                );
                Ok(false)
            }
            Waited::Timeout { .. } => {
                let mut details = lines;
                details.push("`furca release resume` waits again".to_owned());
                report.mark(
                    "ci",
                    StepStatus::Stopped,
                    format!("CI is still running on {}", short(&pushed)),
                    details,
                );
                Ok(false)
            }
        }
    }

    fn tag(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
        forge: &dyn Forge,
    ) -> Flow {
        let Some(green) = state.green.clone() else {
            return Ok(false);
        };
        let tag = state.tag.clone();
        if state.tagged.is_some() {
            report.mark(
                "tag",
                StepStatus::Skipped,
                format!("{tag} is out already"),
                Vec::new(),
            );
            return Ok(true);
        }

        let name = format!("refs/tags/{tag}");
        let mut remote =
            runner.over_the_network("tag", || self.repo.git().remote_ref(&state.remote, &name))?;
        let one_pass = self.releases_in_one_pass();
        let mut green = green;
        // Two commits of one number can be in CI at once - the release commit
        // and a fix pushed on top of it - and whichever is green first goes
        // out. The tag is on a green commit either way.
        if one_pass
            && let Some(target) = remote.clone().filter(|target| *target != green)
            && let commit = state.commit.clone().unwrap_or_else(|| green.clone())
            && self.holds(runner, "tag", state, &name, &target, &commit)?
        {
            state.pushed = Some(target.clone());
            state.green = Some(target.clone());
            green = target;
        }
        if remote.is_none() && one_pass {
            report.mark(
                "tag",
                StepStatus::Stopped,
                format!(
                    "{} passed on {} and set no {tag}: it did not take the commit for a release",
                    self.config.ci.workflow,
                    short(&green)
                ),
                vec![format!(
                    "its log at {} says why; `furca release due` says what it was asked",
                    forge.actions_url()
                )],
            );
            return Ok(false);
        }

        // A tag cannot create a package its registry has never seen: the
        // first publish is by hand, from this very commit, before the tag.
        let mut first = Vec::new();
        for package in self
            .packages_of(&state.version)
            .iter()
            .filter(|_| remote.as_ref() != Some(&green))
        {
            match runner.registries.versions(package.registry, &package.name) {
                Ok(Some(_)) => {}
                Ok(None) => first.push(format!(
                    "{} `{}`: {}",
                    package.registry.label(),
                    package.name,
                    first_publish(package.registry, &package.name)
                )),
                Err(why) => {
                    report.mark(
                        "tag",
                        StepStatus::Stopped,
                        "could not ask the registries before the tag".to_owned(),
                        vec![why.into(), "`furca release resume` asks again".to_owned()],
                    );
                    return Ok(false);
                }
            }
        }
        if !first.is_empty() {
            first.push(format!(
                "publish by hand from {} - the commit about to be tagged - then `furca release resume`",
                short(&green)
            ));
            report.mark(
                "tag",
                StepStatus::Stopped,
                "a package its registry has never seen cannot be published by a tag".to_owned(),
                first,
            );
            return Ok(false);
        }

        let local = self
            .repo
            .refs()?
            .tags
            .into_iter()
            .find(|t| t.name == tag)
            .map(|t| t.target);
        for (place, target) in [("here", &local), (state.remote.as_str(), &remote)] {
            if let Some(target) = target
                && target != &green
            {
                report.mark(
                    "tag",
                    StepStatus::Stopped,
                    format!(
                        "{tag} {place} names {}, not {}: a tag is never moved",
                        short(target),
                        short(&green)
                    ),
                    Vec::new(),
                );
                return Ok(false);
            }
        }
        // One tag, not two of a name: a tag made here beside the one the
        // remote has is another object, and `git fetch --tags` then refuses.
        let taken = remote.is_some();
        match (&local, &remote) {
            (None, Some(_)) => {
                let refspec = format!("{name}:{name}");
                runner.over_the_network("tag", || {
                    self.repo.git().fetch_refs(&state.remote, &[&refspec])
                })?;
            }
            (None, None) => self.repo.git().tag(&tag, &green, Some(&tag))?,
            (Some(_), _) => {}
        }
        if remote.is_none() {
            runner.over_the_network("tag", || self.repo.git().push(&state.remote, &[&name]))?;
            remote = Some(green.clone());
        }
        state.tagged = remote;
        save(&self.checkpoint_path(), state)?;
        runner.say("tag", &format!("{tag} on {}", short(&green)));
        report.mark(
            "tag",
            StepStatus::Done,
            if taken {
                format!(
                    "{tag} on {}, as it stands at {}",
                    short(&green),
                    state.remote
                )
            } else {
                format!("{tag} on {}, pushed to {}", short(&green), state.remote)
            },
            Vec::new(),
        );
        Ok(true)
    }

    /// Whether the CI of `release.toml` sets the tag and puts the page out
    /// itself.
    pub(crate) fn releases_in_one_pass(&self) -> bool {
        let path = self
            .root
            .join(self.config.ci.provider.workflow_dir())
            .join(&self.config.ci.workflow);
        std::fs::read_to_string(path).is_ok_and(|text| workflow::sets_the_tag(&text))
    }

    /// Takes the branch, as far as the tag, and the tag to the mirrors
    /// `release.toml` names. The release is out by now, and a mirror that is
    /// down or has gone its own way is no reason to hold it up: what could not
    /// be pushed is said, with the command that does it.
    fn mirrors_step(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &Checkpoint,
    ) -> Result<(), Error> {
        let Some(tagged) = &state.tagged else {
            return Ok(());
        };
        let mirrors = self.mirrors()?;
        if mirrors.is_empty() {
            report.mark(
                "mirrors",
                StepStatus::Skipped,
                if self.config.project.mirrors.is_empty() {
                    "release.toml names no mirror".to_owned()
                } else {
                    format!(
                        "this clone has no remote {}",
                        self.config.project.mirrors.join(", ")
                    )
                },
                Vec::new(),
            );
            return Ok(());
        }
        let branch = format!("refs/heads/{}", state.branch);
        let tag = format!("refs/tags/{0}:refs/tags/{0}", state.tag);
        let (mut done, mut behind) = (Vec::new(), Vec::new());
        for mirror in &mirrors {
            // A mirror that has the commit and more is ahead, not in the way.
            let pushed = self.repo.git().remote_ref(mirror, &branch).and_then(|tip| {
                let has =
                    tip.is_some_and(|tip| self.repo.is_ancestor(tagged, &tip).unwrap_or(false));
                let to_branch = format!("{tagged}:{branch}");
                let mut refspecs = vec![tag.as_str()];
                if !has {
                    refspecs.push(&to_branch);
                }
                self.repo.git().push(mirror, &refspecs)
            });
            match pushed {
                Ok(()) => done.push(mirror.clone()),
                Err(error) => {
                    behind.push(format!("{mirror}: {error}"));
                    behind.push(format!(
                        "by hand: `git push {mirror} {} {}`",
                        state.branch, state.tag
                    ));
                }
            }
        }
        let what = format!("{} and {}", state.branch, state.tag);
        if !done.is_empty() {
            runner.say("mirrors", &format!("{what} to {}", done.join(", ")));
        }
        if behind.is_empty() {
            report.mark(
                "mirrors",
                StepStatus::Done,
                format!("{what} to {}", done.join(", ")),
                Vec::new(),
            );
        } else {
            let summary = if done.is_empty() {
                format!("{what} did not reach a mirror")
            } else {
                format!("{what} to {}, and not to every mirror", done.join(", "))
            };
            report.mark("mirrors", StepStatus::Skipped, summary, behind);
        }
        Ok(())
    }

    /// Whether everything `release.toml` says the tag puts out is out: the
    /// version in every registry - the caller has asked - and the release page
    /// with every file it lists. Without a `[page]` there is nothing to hold
    /// the page to, and only the workflows can say.
    fn is_out_whole(&self, state: &Checkpoint, forge: &dyn Forge) -> Result<bool, Error> {
        let Some(listed) = &self.config.page else {
            return Ok(false);
        };
        let page = forge.page(&state.tag)?;
        Ok(page.is_some_and(|page| {
            !page.draft
                && listed
                    .names(&state.tag, &state.version)
                    .iter()
                    // The list of channels is the run's own to put there.
                    .filter(|name| *name != CHANNELS)
                    .all(|name| page.assets.contains(name))
        }))
    }

    fn publish(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
        forge: &dyn Forge,
    ) -> Flow {
        let Some(tagged) = state.tagged.clone() else {
            return Ok(false);
        };
        if let Some(published) = &state.published {
            report.registries.clone_from(published);
            report.page.clone_from(&state.page);
            report.mark(
                "publish",
                StepStatus::Skipped,
                "published already".to_owned(),
                Vec::new(),
            );
            return Ok(true);
        }
        let tag = state.tag.clone();
        let version = state.version.clone();

        // What the registries hold decides whether the packages are out: a
        // publish re-run by hand starts from another commit and the tag's own
        // runs never show it. Once they hold the version a red publish
        // workflow no longer matters - but the tag's other workflows, the
        // release page among them, still have to end green.
        let mut lines = Vec::new();
        let mut missing = self.missing_from_registries(runner.registries, &version)?;
        let packages = self.packages_of(&version);
        // An early build goes to no registry, and the workflow that publishes
        // packages is not started for it.
        let publish = self
            .config
            .ci
            .publish
            .clone()
            .filter(|_| !packages.is_empty() || self.config.package.is_empty());
        // With no registries nothing is held, and the workflow is what puts the
        // release out at all: it is waited for like any other publish.
        let held = !packages.is_empty() && missing.is_empty();
        let keep = |run: &Run| {
            run.reference.as_deref() == Some(tag.as_str())
                && !(held && publish.as_deref() == Some(run.workflow.as_str()))
        };
        let mut expect: Vec<String> = match &publish {
            Some(workflow) if !held => vec![workflow.clone()],
            _ => Vec::new(),
        };
        if expect.is_empty() {
            // Nothing named to wait for: the runs the tag started, if any.
            for run in forge.runs(&tagged)? {
                if keep(&run) && !expect.contains(&run.workflow) {
                    expect.push(run.workflow);
                }
            }
        }
        if !expect.is_empty() {
            let expected: Vec<&str> = expect.iter().map(String::as_str).collect();
            let waited = Watch {
                forge,
                sha: &tagged,
                keep: &keep,
                expect: &expected,
                restarted: &[],
                sleep: runner.sleep,
                tell: &|line| runner.say("publish", line),
            }
            .wait()?;
            lines = run_lines(forge, waited.runs());
            let stop = match &waited {
                Waited::Green { .. } => None,
                Waited::Red { .. } => Some(format!("a workflow of {tag} failed")),
                Waited::Dropped { .. } => Some(format!(
                    "{} had no machine for a workflow of {tag}",
                    self.config.ci.provider.label()
                )),
                Waited::Missing { missing, .. } => Some(format!(
                    "{} did not start for {tag}: is its tag trigger on?",
                    missing.join(", ")
                )),
                Waited::Timeout { .. } => Some(format!("the workflows of {tag} are still running")),
            };
            // A red workflow stops the run once, so that it is seen. After
            // that what is out decides: a tag's workflow cannot be mended, and
            // the run a person starts by hand belongs to a branch.
            let ended = !matches!(waited, Waited::Timeout { .. });
            let forgiven =
                ended && state.told_red && missing.is_empty() && self.is_out_whole(state, forge)?;
            if stop.is_some() && forgiven {
                lines.push("and all the same everything release.toml asks for is out".to_owned());
            } else if let Some(summary) = stop {
                state.told_red = ended;
                save(&self.checkpoint_path(), state)?;
                let mut details = lines;
                details.push(format!(
                    "{tag} is out and stays: fix the workflow and run it again for {tag}, or put out by hand what is missing, then `furca release resume`"
                ));
                report.mark("publish", StepStatus::Stopped, summary, details);
                return Ok(false);
            }
        }

        // crates.io's index lags its API: ask until the version shows.
        let mut waited = Duration::ZERO;
        let pace = forge.pace();
        while !missing.is_empty() && waited < REGISTRY_LAG {
            (runner.sleep)(pace.every);
            waited += pace.every;
            missing = self.missing_from_registries(runner.registries, &version)?;
        }
        if !missing.is_empty() {
            let mut details = lines;
            details.extend(
                missing
                    .iter()
                    .map(|m| format!("{m} does not hold {version}")),
            );
            details.push("publish it, then `furca release resume`".to_owned());
            report.mark(
                "publish",
                StepStatus::Stopped,
                format!("{version} is not in every registry"),
                details,
            );
            return Ok(false);
        }

        lines.extend(self.put_channels_out(runner, forge));

        let mut registries: Vec<String> = Vec::new();
        for package in packages {
            let label = package.registry.label().to_owned();
            if !registries.contains(&label) {
                registries.push(label);
            }
        }
        let page = forge.page(&tag)?;
        state.published = Some(registries.clone());
        state.page.clone_from(&page);
        save(&self.checkpoint_path(), state)?;
        let summary = match (&page, registries.is_empty()) {
            (Some(p), _) if !p.draft => format!(
                "{version} is in {}; the release page has {} files",
                if registries.is_empty() {
                    "no registry".to_owned()
                } else {
                    registries.join(", ")
                },
                p.assets.len()
            ),
            (_, true) => "nothing is published to a registry".to_owned(),
            _ => format!("{version} is in {}", registries.join(", ")),
        };
        runner.say("publish", &summary);
        report.registries = registries;
        report.page = page;
        report.mark("publish", StepStatus::Done, summary, lines);
        Ok(true)
    }

    /// Puts the list of update channels right now that a release is out, where
    /// `release.toml` has it on the page. What went wrong is said here, and
    /// stops the run at `verify`, which reads the list as a product does.
    fn put_channels_out(&self, runner: &Runner, forge: &dyn Forge) -> Vec<String> {
        if !self
            .config
            .page
            .as_ref()
            .is_some_and(PageAssets::lists_channels)
        {
            return Vec::new();
        }
        let line = match self.publish_channels(forge) {
            Ok(PutOut { channels, on, same }) => match on {
                None => format!("{CHANNELS} waits for the first stable release"),
                Some(_) if same => format!("{CHANNELS} says it already: {}", channels.line()),
                Some(on) => format!("{CHANNELS} on the page of {on}: {}", channels.line()),
            },
            Err(error) => format!("{CHANNELS} is as it was: {error}"),
        };
        runner.say("publish", &line);
        vec![line]
    }

    /// The packages whose registry does not hold `version` yet.
    fn missing_from_registries(
        &self,
        registries: &dyn Registries,
        version: &Version,
    ) -> Result<Vec<String>, Error> {
        let mut missing = Vec::new();
        for package in self.packages_of(version) {
            let held = registries
                .versions(package.registry, &package.name)?
                .unwrap_or_default();
            if !held.contains(version) {
                missing.push(format!("{} `{}`", package.registry.label(), package.name));
            }
        }
        Ok(missing)
    }

    /// The shop windows of the tag, as `furca release verify` reads them.
    fn verify_step(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
        forge: &dyn Forge,
    ) -> Flow {
        if state.verified {
            report.mark(
                "verify",
                StepStatus::Skipped,
                "every shop window passed already".to_owned(),
                Vec::new(),
            );
            return Ok(true);
        }
        let verified = self.verify(
            &state.tag,
            &Shops {
                registries: runner.registries,
                web: runner.web,
                forge,
            },
        )?;
        let lines: Vec<String> = verified
            .checks
            .iter()
            .flat_map(|c| {
                std::iter::once(format!(
                    "{} {}: {}",
                    status_word(c.status),
                    c.name,
                    c.summary
                ))
                .chain(c.details.iter().map(|d| format!("  {d}")))
            })
            .collect();
        if !verified.ok {
            let failing: Vec<&str> = verified
                .checks
                .iter()
                .filter(|c| c.status == Status::Fail)
                .map(|c| c.name)
                .collect();
            let mut details = lines;
            details.push(format!(
                "{} is out and stays: mend the shop window, then `furca release resume`",
                state.tag
            ));
            report.mark(
                "verify",
                StepStatus::Stopped,
                format!("{} fails", failing.join(", ")),
                details,
            );
            return Ok(false);
        }
        state.verified = true;
        save(&self.checkpoint_path(), state)?;
        let summary = verified
            .checks
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>()
            .join(", ")
            + " pass";
        runner.say("verify", &summary);
        report.mark("verify", StepStatus::Done, summary, lines);
        Ok(true)
    }

    /// Installs the release for the owner with the repository's installer
    /// and proves it is the release's own build.
    fn install_step(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
        forge: &dyn Forge,
    ) -> Flow {
        let Some(post) = &self.config.post.install else {
            report.mark(
                "install",
                StepStatus::Skipped,
                "release.toml asks for no install".to_owned(),
                Vec::new(),
            );
            return Ok(true);
        };
        if version::is_early(&state.version) {
            report.mark(
                "install",
                StepStatus::Skipped,
                "an early build is not installed: the stable release stays".to_owned(),
                Vec::new(),
            );
            return Ok(true);
        }
        if state.installed {
            report.mark(
                "install",
                StepStatus::Skipped,
                "installed and proven already".to_owned(),
                Vec::new(),
            );
            return Ok(true);
        }
        let bin = self.config.bin(post);
        let checks = install::install(
            &Order {
                root: &self.root,
                bin,
                aliases: &post.aliases,
                files: &post.files,
                tag: &state.tag,
                version: &state.version,
                into: InstallTo::Owner,
            },
            forge,
            runner.machine,
            &mut |line| runner.say("install", line),
        );
        let lines: Vec<String> = checks
            .iter()
            .flat_map(|c| {
                std::iter::once(format!(
                    "{} {}: {}",
                    status_word(c.status),
                    c.name,
                    c.summary
                ))
                .chain(c.details.iter().map(|d| format!("  {d}")))
            })
            .collect();
        if let Some(failed) = checks.iter().find(|c| c.status == Status::Fail) {
            let mut details = lines;
            details.push("fix it, then `furca release resume`".to_owned());
            report.mark(
                "install",
                StepStatus::Stopped,
                failed.summary.clone(),
                details,
            );
            return Ok(false);
        }
        state.installed = true;
        save(&self.checkpoint_path(), state)?;
        let summary = format!(
            "{bin} {} is installed, the release's own build",
            state.version
        );
        runner.say("install", &summary);
        // The release is in place; what else runs under its name is the
        // owner's to know now, and not in a report read some day.
        for check in checks.iter().filter(|c| c.status == Status::Warn) {
            runner.say("install", &check.summary);
            for detail in &check.details {
                runner.say("install", detail);
            }
        }
        report.mark("install", StepStatus::Done, summary, lines);
        Ok(true)
    }

    /// Deploys with turnout, which checks the stand's health and rolls a
    /// failed deploy back.
    fn deploy_step(&self, runner: &Runner, report: &mut Report, state: &mut Checkpoint) -> Flow {
        if self.config.post.deploy.is_none() {
            report.mark(
                "deploy",
                StepStatus::Skipped,
                "release.toml asks for no deploy".to_owned(),
                Vec::new(),
            );
            return Ok(true);
        }
        if version::is_early(&state.version) {
            report.mark(
                "deploy",
                StepStatus::Skipped,
                "an early build is not deployed: the stable release stays".to_owned(),
                Vec::new(),
            );
            return Ok(true);
        }
        if state.deployed {
            report.mark(
                "deploy",
                StepStatus::Skipped,
                "deployed already".to_owned(),
                Vec::new(),
            );
            return Ok(true);
        }
        runner.say("deploy", "turnout deploy");
        let ran = runner.machine.run("turnout", &DEPLOY, &self.root, &[]);
        let stop = match ran {
            Ok(Some(0)) => None,
            Ok(Some(code)) => Some(format!("`turnout {}` exited {code}", DEPLOY.join(" "))),
            Ok(None) => Some(format!("`turnout {}` was stopped", DEPLOY.join(" "))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Some("turnout is not installed here".to_owned())
            }
            Err(error) => Some(format!("turnout did not start: {error}")),
        };
        if let Some(summary) = stop {
            report.mark(
                "deploy",
                StepStatus::Stopped,
                summary,
                vec![
                    "turnout's output above says why; a stand that fails its check is rolled back"
                        .to_owned(),
                    "fix it, then `furca release resume`".to_owned(),
                ],
            );
            return Ok(false);
        }
        state.deployed = true;
        save(&self.checkpoint_path(), state)?;
        let summary = format!("{} is on its stand, deployed by turnout", state.tag);
        runner.say("deploy", &summary);
        report.mark("deploy", StepStatus::Done, summary, Vec::new());
        Ok(true)
    }

    /// Ticks on the release page what the run has just proved: the first box
    /// of the `Checked live` list the line's release notes end with, that the
    /// release reached a machine the way a user gets it. The boxes after it
    /// are a person's. A list it cannot tick stops nothing - the release is
    /// out and proven, and the box is still there to tick by hand.
    fn notes_step(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &Checkpoint,
        forge: &dyn Forge,
    ) {
        if !state.installed && !state.deployed {
            report.mark(
                "notes",
                StepStatus::Skipped,
                "the run neither installed nor deployed: it proved nothing to tick".to_owned(),
                Vec::new(),
            );
            return;
        }
        let ticked = forge.notes(&state.tag).and_then(|notes| {
            match notes.as_deref().and_then(tick_first_live_box) {
                Some(notes) => forge.set_notes(&state.tag, &notes).map(|()| true),
                None => Ok(false),
            }
        });
        match ticked {
            Ok(true) => {
                let summary = format!("ticked what the run proved on the page of {}", state.tag);
                runner.say("notes", &summary);
                report.mark("notes", StepStatus::Done, summary, Vec::new());
            }
            Ok(false) => report.mark(
                "notes",
                StepStatus::Skipped,
                format!("the notes of {} have no box to tick", state.tag),
                Vec::new(),
            ),
            Err(why) => report.mark(
                "notes",
                StepStatus::Skipped,
                format!("could not tick the notes of {}: {why}", state.tag),
                vec!["tick the first box of `Checked live` by hand".to_owned()],
            ),
        }
    }

    fn record(
        &self,
        runner: &Runner,
        report: &mut Report,
        state: &mut Checkpoint,
        forge: &dyn Forge,
    ) -> Result<(), Error> {
        // A page may have been put out by hand between a stop and this resume,
        // and what the publish step saw says nothing of it. Not to be read is
        // no reason to hold back a release that is out and proven: the page
        // the run last saw then stands.
        if let Ok(Some(page)) = forge.page(&state.tag) {
            state.page = Some(page);
        }
        report.page.clone_from(&state.page);
        let Some(record) = runner.record else {
            report.mark(
                "record",
                StepStatus::Skipped,
                "no record was asked".to_owned(),
                Vec::new(),
            );
            return Ok(());
        };
        let shipped = Shipped {
            tag: state.tag.clone(),
            release: state
                .page
                .as_ref()
                .is_some_and(|p| !p.draft && !p.assets.is_empty()),
            registries: state.published.clone().unwrap_or_default(),
            installed: state.installed,
            deployed: state.deployed,
            stages: state.stages.clone(),
            text: format!(
                "released by `furca release run` from {}; every shop window checked",
                state.commit.as_deref().map(short).unwrap_or_default()
            ),
        };
        match record.shipped(&self.config.project.name, &self.root, &shipped) {
            Ok(lines) => {
                runner.say("record", &format!("{} shipped", state.tag));
                report.mark(
                    "record",
                    StepStatus::Done,
                    format!("the record has {} as shipped", state.tag),
                    lines,
                );
            }
            Err(why) => report.mark("record", StepStatus::Skipped, why, Vec::new()),
        }
        Ok(())
    }
}

/// How the deploy step calls turnout: in this terminal even when
/// `TURNOUT_DETACH` would send it to the background, since the run waits
/// for its outcome.
const DEPLOY: [&str; 2] = ["deploy", "--foreground"];

fn status_word(status: Status) -> &'static str {
    match status {
        Status::Pass => "pass",
        Status::Warn => "warn",
        Status::Fail => "fail",
        Status::Skip => "skip",
    }
}

/// The runs, a line each, and under one that ended badly the jobs that did and
/// what their logs say: the reason is read where the release stopped. Runs
/// whose jobs the forge does not tell are named all the same.
fn run_lines(forge: &dyn Forge, runs: &[Run]) -> Vec<String> {
    let mut lines = Vec::new();
    for run in runs {
        lines.push(format!("{} {}: {}", run.workflow, run.stands(), run.url));
        if !run.state.done() || run.state.green() {
            continue;
        }
        for job in failures(forge, run).unwrap_or_default() {
            lines.push(format!("  {}", job.said()));
            lines.extend(job.log.iter().map(|line| format!("    {line}")));
        }
    }
    lines
}

fn short(id: &str) -> &str {
    &id[..id.len().min(7)]
}

/// How many times a lock that is held is asked for again, and how long apart.
/// A run holds its lock for as long as it goes - seconds at the least - so a
/// lock still held after this is a run. One that is let go within it was held
/// by nobody: on Unix the lock belongs to the open file, and a process this
/// one starts - a `git`, from any thread - carries a copy of every open file
/// from the moment it is forked until it becomes git. A lock file closed in
/// that moment stays locked until the child lets go of its copy.
const HELD_TRIES: u32 = 12;
const HELD_PAUSE: std::time::Duration = std::time::Duration::from_millis(25);

/// The lock on `path` while the file stays open; `None` when a run holds it. A
/// file system with no locks is no reason to refuse a release: the lock is there
/// to stop a mistake, and the checkpoint still says where things stand.
fn hold(path: &Path) -> Result<Option<std::fs::File>, Error> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(|source| Error::Write {
            path: path.to_path_buf(),
            source,
        })?;
    let mut tries = 1;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(std::fs::TryLockError::WouldBlock) if tries < HELD_TRIES => {
                tries += 1;
                std::thread::sleep(HELD_PAUSE);
            }
            Err(std::fs::TryLockError::WouldBlock) => return Ok(None),
            Err(std::fs::TryLockError::Error(source))
                if source.kind() == std::io::ErrorKind::Unsupported =>
            {
                return Ok(Some(file));
            }
            Err(std::fs::TryLockError::Error(source)) => {
                return Err(Error::Write {
                    path: path.to_path_buf(),
                    source,
                });
            }
        }
    }
}

/// Whether a run of a release is going in `repo` now, from any door: the window
/// holds off changing the index until it ends, since whatever is staged goes
/// into the release's commit.
pub fn running(repo: &furca_core::Repository) -> bool {
    let path = repo.git_dir().join(LOCK);
    // No file, no run has ever held it; asking must not make one.
    path.exists() && matches!(hold(&path), Ok(None))
}

fn load(path: &Path) -> Result<Option<Checkpoint>, Error> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(Error::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let state: Checkpoint = serde_json::from_str(&text).map_err(|e| Error::Checkpoint {
        path: path.to_path_buf(),
        why: e.to_string(),
    })?;
    if state.format != FORMAT {
        return Err(Error::Checkpoint {
            path: path.to_path_buf(),
            why: format!("it is format {}, this furca reads {FORMAT}", state.format),
        });
    }
    Ok(Some(state))
}

fn save(path: &Path, state: &Checkpoint) -> Result<(), Error> {
    let text = serde_json::to_string_pretty(state).map_err(|e| Error::Checkpoint {
        path: path.to_path_buf(),
        why: e.to_string(),
    })?;
    // Written aside and moved into place: a run killed mid-write leaves the
    // last checkpoint, never half of one.
    let aside = path.with_extension("json.new");
    std::fs::write(&aside, text).map_err(|source| Error::Write {
        path: aside.clone(),
        source,
    })?;
    std::fs::rename(&aside, path).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn remove(path: &Path) -> Result<(), Error> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::Write {
            path: path.to_path_buf(),
            source,
        }),
    }
}

#[cfg(test)]
mod notes_tests {
    use super::tick_first_live_box;

    #[test]
    fn only_the_first_box_of_the_list_is_ticked() {
        let notes = "### Fixes\n- [ ] Not this list\n\n### Checked live\n\n- [ ] Installed\n- [ ] By hand\n";
        assert_eq!(
            tick_first_live_box(notes).as_deref(),
            Some(
                "### Fixes\n- [ ] Not this list\n\n### Checked live\n\n- [x] Installed\n- [ ] By hand\n"
            )
        );
    }

    #[test]
    fn line_endings_and_indents_stay_as_they_were_written() {
        let notes = "### Checked live\r\n\r\n  - [ ] Installed\r\n";
        assert_eq!(
            tick_first_live_box(notes).as_deref(),
            Some("### Checked live\r\n\r\n  - [x] Installed\r\n")
        );
    }

    #[test]
    fn nothing_is_ticked_where_there_is_nothing_to_tick() {
        // Run again: the box is ticked already, and the one after is a person's.
        assert_eq!(
            tick_first_live_box("### Checked live\n- [x] Installed\n- [ ] By hand\n"),
            None
        );
        assert_eq!(
            tick_first_live_box("### Checked live\n- [X] Installed\n"),
            None
        );
        assert_eq!(tick_first_live_box("## Notes\n- [ ] Another list\n"), None);
        assert_eq!(tick_first_live_box("### Checked live\n\n"), None);
        // A list ends where the next heading starts.
        assert_eq!(
            tick_first_live_box("### Checked live\n\n### Next\n- [ ] Its own\n"),
            None
        );
    }
}
