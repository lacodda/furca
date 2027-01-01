//! The plan: what the next release is, what stands in its way, and what a
//! run will do. Nothing here changes the repository; the run (`run.rs`)
//! makes a plan first and then does exactly what it says.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use furca_core::{Commit, Repository};
use semver::Version;
use serde::Serialize;

use crate::commits::{self, Change, Tally};
use crate::config::{Config, Post, Provider, Registry, filled};
use crate::error::Error;
use crate::hosting::Place;
use crate::install::{self, INSTALLERS};
use crate::locks;
use crate::manifest::{self, Field};
use crate::record::{Reading, Record, Stage};
use crate::registry::Registries;
use crate::texts::{self, Mention};
use crate::version::{self, Bump};
use crate::workflow::{self, Starts};

/// How long a dependency update stays fresh. The line updates its whole
/// stack before a new version, at most once a week: an update older than
/// this is due before the release.
const FRESH_FOR_DAYS: i64 = 7;

/// How many changes of one lockfile are looked at for an update that does not
/// call itself one: a few versions' worth.
const LOCK_CHANGES: usize = 100;

/// What a plan may ask besides the repository itself. Each source is
/// optional: a plan without one says what it did not ask.
pub struct Sources<'a> {
    pub registries: Option<&'a dyn Registries>,
    pub record: Option<&'a dyn Record>,
    /// The moment the plan is made, for the age of the last dependency
    /// update.
    pub now: SystemTime,
}

/// A repository with a `release.toml`, ready to be planned and run.
pub struct Release {
    pub(crate) root: PathBuf,
    pub(crate) config: Config,
    pub(crate) repo: Repository,
}

/// What the bump rewrites, as the plan found it: a run applies exactly
/// this, never a second reading of its own.
pub(crate) struct Bumps {
    pub fields: Vec<Field>,
    pub mentions: Vec<Mention>,
    /// The publish workflow whose held tag trigger the bump puts back.
    pub trigger: Option<String>,
    /// The tags whose releases have told their commits already, the previous
    /// release of the line first: the changelog's section starts after them.
    pub told: Vec<String>,
}

/// What the next release is, what stands in its way and what a run does.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Plan {
    pub project: String,
    /// The last version released, by tags and registries; `None` before the
    /// first release.
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub released: Option<Version>,
    pub proposed: Option<Proposal>,
    /// The stage the record says goes out next. An early build closes none.
    pub stage: Option<Stage>,
    /// The other stages that are assembled: they go out in this release too,
    /// under its number.
    pub together: Vec<Stage>,
    /// Commits since the last release, newest first.
    pub changes: Vec<Change>,
    pub tally: Tally,
    pub checks: Vec<Check>,
    pub steps: Steps,
    /// What a run would do, in words, step by step.
    pub would: Vec<Would>,
    /// No check fails.
    pub ready: bool,
}

/// One thing a run would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Would {
    /// The step of the run it belongs to.
    pub step: &'static str,
    pub what: String,
}

/// The number the plan proposes, and where it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Proposal {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub version: Version,
    pub tag: String,
    pub source: Origin,
    /// The step from the last release; `None` for the first one.
    pub bump: Option<Bump>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// The stage the record aims at.
    Record,
    /// The commits since the last release.
    Commits,
    /// The manifests: for a first release, and for a milestone whose early
    /// builds they carry.
    Manifests,
    /// The early build after the last one, on the branch `next`.
    Next,
}

/// One thing that has to hold before a release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Check {
    /// A stable identifier: `number`, `commits`, `stack`, `manifests`,
    /// `readme`, `descriptions`, `texts`, `changelog`, `registries`,
    /// `remote`, `trigger`, `installers`, `record`.
    pub name: &'static str,
    pub status: Status,
    pub summary: String,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "CheckStatus"))]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    /// Worth reading, does not stop the release.
    Warn,
    /// Stops the release.
    Fail,
    /// Not asked: the source was not given.
    Skip,
}

/// What a run does, in order, as far as the plan can tell.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Steps {
    /// Every edit the bump makes, empty when the files already say the new
    /// number.
    pub bump: Vec<Edit>,
    /// The commands run once the new number is written, whose changes go into
    /// the release commit.
    pub after_bump: Vec<String>,
    /// The files those commands make for this release, added to its commit.
    pub new_files: Vec<String>,
    pub changelog: String,
    pub gate: Vec<String>,
    pub commit: Option<String>,
    pub ci: CiStep,
    pub tag: Option<String>,
    /// The remotes the branch and the tag also go to, once the tag is out.
    pub mirrors: Vec<String>,
    pub publish: Vec<Publish>,
    /// The shop windows the run checks after the publish.
    pub verify: Vec<String>,
    pub post: Post,
}

/// One version the bump rewrites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Edit {
    pub path: String,
    /// The key in a manifest, or `line N` in a text.
    pub at: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CiStep {
    pub provider: Provider,
    pub workflow: String,
    /// The workflow sets the tag and puts the release page out itself, once
    /// everything in it is green.
    pub one_pass: bool,
    pub publish: Option<String>,
}

/// A package the tag publishes, and what its registry holds now.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Publish {
    pub registry: Registry,
    pub name: String,
    /// The newest version the registry holds; `None` when it does not hold
    /// the package or was not asked.
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub latest: Option<Version>,
    /// The registry has never seen the package: the first publish is by
    /// hand, and only then can a tag publish it.
    pub first: bool,
}

/// What a run of `steps` would do, in words.
fn would(project: &str, proposed: Option<&Proposal>, steps: &Steps) -> Vec<Would> {
    let mut run: Vec<(&'static str, String)> = Vec::new();
    for edit in &steps.bump {
        run.push((
            "bump",
            format!("{} {}: {} -> {}", edit.path, edit.at, edit.from, edit.to),
        ));
    }
    for command in &steps.after_bump {
        run.push(("bump", format!("then `{command}`")));
    }
    for path in &steps.new_files {
        run.push(("bump", format!("{path}, a new file")));
    }
    if let Some(proposed) = proposed {
        run.push((
            "changelog",
            format!("a section for {} in {}", proposed.version, steps.changelog),
        ));
    }
    for command in &steps.gate {
        run.push(("gate", command.clone()));
    }
    if let Some(commit) = &steps.commit {
        run.push(("commit", commit.clone()));
    }
    let one_pass = steps.ci.one_pass;
    run.push((
        "ci",
        format!(
            "wait for {} on {}{}",
            steps.ci.workflow,
            steps.ci.provider.label(),
            match &steps.tag {
                Some(tag) if one_pass => format!(", which sets {tag} and puts its page out"),
                _ => String::new(),
            }
        ),
    ));
    if let Some(tag) = &steps.tag {
        let publish = steps
            .ci
            .publish
            .as_deref()
            .map(|w| format!(", which starts {w}"))
            .unwrap_or_default();
        run.push((
            "tag",
            if one_pass {
                format!("{tag}, as {} set it", steps.ci.workflow)
            } else {
                format!("{tag}{publish}")
            },
        ));
        for mirror in &steps.mirrors {
            run.push(("mirrors", format!("the branch and {tag} to {mirror}")));
        }
    }
    for package in &steps.publish {
        let now = if package.first {
            " (not there yet: the first publish is by hand)".to_owned()
        } else {
            package
                .latest
                .as_ref()
                .map(|v| format!(" ({v} now)"))
                .unwrap_or_default()
        };
        run.push((
            "publish",
            format!("{} {}{now}", package.registry.label(), package.name),
        ));
    }
    for line in &steps.verify {
        run.push(("verify", line.clone()));
    }
    if let Some(install) = &steps.post.install {
        let bin = install.bin.as_deref().unwrap_or(project);
        run.push((
            "install",
            format!("{bin} from the release, proven by its hash"),
        ));
        for alias in &install.aliases {
            run.push(("install", format!("{alias}, the same build")));
        }
    }
    if steps.post.deploy.is_some() {
        run.push(("deploy", "turnout deploy".to_owned()));
    }
    run.into_iter()
        .map(|(step, what)| Would { step, what })
        .collect()
}

impl Release {
    /// Opens the repository containing `path` and reads its `release.toml`.
    pub fn open(path: impl AsRef<Path>) -> Result<Release, Error> {
        let repo = Repository::open(path)?;
        let root = repo
            .workdir()
            .ok_or_else(|| Error::Bare(repo.git_dir().to_path_buf()))?
            .to_path_buf();
        let config = Config::load(&root)?;
        Ok(Release { root, config, repo })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Makes the plan. Asks the registries and the record when `sources`
    /// gives them; changes nothing.
    pub fn plan(&self, sources: &Sources) -> Result<Plan, Error> {
        self.survey(sources).map(|(plan, _)| plan)
    }

    /// The repository underneath, for reading what the plan does not say.
    pub fn repository(&self) -> &Repository {
        &self.repo
    }

    /// The plan, and the exact places its bump rewrites.
    pub(crate) fn survey(&self, sources: &Sources) -> Result<(Plan, Bumps), Error> {
        let config = &self.config;

        let tags: Vec<(Version, String)> = self
            .repo
            .refs()?
            .tags
            .into_iter()
            .filter_map(|tag| Some((version::from_tag(&tag.name)?, tag.name)))
            .collect();
        let released_tag = tags
            .iter()
            .filter(|(v, _)| v.pre.is_empty())
            .max_by(|a, b| a.0.cmp(&b.0))
            .cloned();

        let asked = self.ask_registries(sources.registries);
        let mut taken: BTreeSet<Version> = tags.iter().map(|(v, _)| version::plain(v)).collect();
        for state in &asked {
            if let Ok(Some(versions)) = &state.versions {
                taken.extend(versions.iter().map(version::plain));
            }
        }
        let released = taken.iter().filter(|v| v.pre.is_empty()).max().cloned();

        let tracked: BTreeSet<String> = self.repo.tracked_paths()?.into_iter().collect();
        let versions = self.versions(&|p| tracked.contains(p))?;
        let written: BTreeSet<&str> = versions.fields.iter().map(|f| f.version.as_str()).collect();
        let written_one = (written.len() == 1)
            .then(|| written.iter().next().and_then(|v| Version::parse(v).ok()))
            .flatten();

        let reading = sources
            .record
            .map(|record| record.read(&self.config.project.name, &self.root));

        // On the branch `next` a release is an early build, whatever the
        // record and the commits say of the stable line - of the version the
        // builds before it led to, the files say or the record has in mind,
        // and of the next major one when nobody has named it yet.
        let milestone = (self.repo.head()?.branch.as_deref() == Some(version::NEXT)).then(|| {
            let ahead = |to: &Version| released.as_ref().is_none_or(|r| to > r);
            let by_tags = tags
                .iter()
                .map(|(v, _)| v)
                .filter(|v| version::is_early(v))
                .max()
                .map(version::leads_to);
            let by_files = written_one
                .as_ref()
                .filter(|v| version::is_early(v))
                .map(version::leads_to);
            let by_record = match &reading {
                Some(Reading::Read { milestone, .. }) => milestone.clone(),
                _ => None,
            };
            [by_tags, by_files, by_record]
                .into_iter()
                .flatten()
                .find(ahead)
                .unwrap_or_else(|| Version::new(released.as_ref().map_or(0, |v| v.major) + 1, 0, 0))
        });
        let early_tag = milestone.as_ref().and_then(|milestone| {
            let last = version::last_early(milestone, tags.iter().map(|(v, _)| v))?;
            tags.iter().find(|(v, _)| v == last).cloned()
        });
        let previous = early_tag.as_ref().or(released_tag.as_ref());
        let mut told: Vec<String> = Vec::new();
        for (_, tag) in early_tag.iter().chain(&released_tag) {
            told.push(tag.clone());
        }

        let changes = self.changes(&told)?;
        let tally = Tally::of(&changes);
        let needed = commits::needed(&changes);

        let (stage, together) = match &reading {
            Some(Reading::Read {
                stage, together, ..
            }) if milestone.is_none() => (Some(stage.clone()), together.clone()),
            _ => (None, Vec::new()),
        };

        let proposed = match &milestone {
            Some(milestone) => (!changes.is_empty()).then(|| {
                let version =
                    version::next_early(milestone, version::last_early(milestone, &taken));
                Proposal {
                    tag: version::tag(&version),
                    bump: None,
                    version,
                    source: Origin::Next,
                }
            }),
            None => propose(
                released.as_ref(),
                needed,
                stage.as_ref(),
                written_one.as_ref(),
            ),
        };
        // What the files may say before the bump: the last release, whether a
        // tag or only a registry knows it, and the last early build where it
        // leads to the number proposed.
        let mut from: Vec<Version> = released.iter().cloned().collect();
        from.extend(released_tag.iter().map(|(v, _)| v.clone()));
        let mut written_from = from.clone();
        written_from.extend(early_tag.iter().map(|(v, _)| v.clone()));
        if let (Some(one), Some(next)) = (&written_one, &proposed)
            && version::is_early(one)
            && version::leads_to(one) == next.version
        {
            written_from.push(one.clone());
        }

        let mut checks = vec![
            match (&milestone, &proposed) {
                (Some(milestone), Some(proposed)) => {
                    let summary =
                        format!("{} is the next early build of {milestone}", proposed.tag);
                    // An early build older than the stable release takes back
                    // what that one mended.
                    match released_tag.as_ref().filter(|(_, tag)| !self.has(tag)) {
                        Some((_, tag)) => check(
                            "number",
                            Status::Warn,
                            summary,
                            vec![format!(
                                "{tag} is not merged into {}: what it brought is not in this build",
                                version::NEXT
                            )],
                        ),
                        None => check("number", Status::Pass, summary, Vec::new()),
                    }
                }
                _ => number_check(
                    released.as_ref(),
                    needed,
                    proposed.as_ref(),
                    &taken,
                    stage.as_ref(),
                ),
            },
            commits_check(previous.map(|(_, t)| t.as_str()), &changes, &tally),
            self.stack_check(sources.now)?,
        ];
        let (manifests, bump_fields) =
            self.manifests_check(&versions, &written_from, proposed.as_ref())?;
        checks.push(manifests);
        checks.push(self.readme_check()?);
        checks.push(self.descriptions_check()?);
        let (texts, bump_texts) = if milestone.is_some() {
            // Whoever reads the documentation is on the stable release.
            let check = check(
                "texts",
                Status::Pass,
                "an early build leaves the texts at the stable release".to_owned(),
                Vec::new(),
            );
            (check, Vec::new())
        } else {
            self.texts_check(&from, proposed.as_ref())?
        };
        checks.push(texts);
        let bumped = proposed
            .as_ref()
            .is_some_and(|p| written_one.as_ref() == Some(&p.version));
        let last = previous.map(|(v, _)| v).or(released.as_ref());
        checks.push(self.changelog_check(last, proposed.as_ref(), bumped)?);
        checks.push(if milestone.is_some() {
            check(
                "registries",
                Status::Pass,
                "an early build goes to no registry".to_owned(),
                Vec::new(),
            )
        } else {
            registries_check(&asked, sources.registries.is_some(), released_tag.as_ref())
        });
        checks.push(self.remote_check()?);
        let (trigger, put_back) = self.trigger_check(proposed.as_ref())?;
        checks.push(trigger);
        checks.push(self.installers_check()?);
        checks.push(record_check(reading.as_ref(), milestone.is_some()));

        let ready = checks.iter().all(|c| c.status != Status::Fail);
        let to = proposed.as_ref().map(|p| p.version.to_string());
        let mut bump = Vec::new();
        if let Some(to) = &to {
            for field in &bump_fields {
                bump.push(Edit {
                    at: field.key.clone(),
                    path: field.path.clone(),
                    from: field.version.clone(),
                    to: to.clone(),
                });
            }
            for mention in &bump_texts {
                let prefix = &mention.text[..mention.text.len() - mention.version.len()];
                bump.push(Edit {
                    at: format!("line {}", mention.line),
                    to: format!("{prefix}{to}"),
                    from: mention.text.clone(),
                    path: mention.path.clone(),
                });
            }
        }
        if let Some((path, held)) = &put_back {
            bump.push(Edit {
                path: path.clone(),
                at: "on".to_owned(),
                from: held.join(", "),
                to: format!("push ({}), {}", workflow::PUT_BACK, held.join(", ")),
            });
        }

        let steps = Steps {
            bump,
            after_bump: config.bump.after.clone(),
            new_files: proposed
                .as_ref()
                .map(|p| {
                    let named = config.bump.new.iter();
                    named.map(|name| filled(name, &p.tag, &p.version)).collect()
                })
                .unwrap_or_default(),
            changelog: config.project.changelog.clone(),
            gate: config.gate.commands.clone(),
            commit: proposed
                .as_ref()
                .map(|p| crate::due::release_subject(&p.tag)),
            ci: CiStep {
                provider: config.ci.provider,
                workflow: config.ci.workflow.clone(),
                one_pass: self.releases_in_one_pass(),
                // The workflow that publishes packages has nothing to do
                // with an early build; one that makes the page does.
                publish: config
                    .ci
                    .publish
                    .clone()
                    .filter(|_| milestone.is_none() || config.package.is_empty()),
            },
            tag: proposed.as_ref().map(|p| p.tag.clone()),
            mirrors: self.mirrors()?,
            publish: asked
                .iter()
                .filter(|_| milestone.is_none())
                .map(|state| Publish {
                    registry: state.registry,
                    name: state.name.clone(),
                    latest: match &state.versions {
                        Ok(Some(versions)) => versions.iter().max().cloned(),
                        _ => None,
                    },
                    first: matches!(state.versions, Ok(None)),
                })
                .collect(),
            verify: self.verify_plan(proposed.as_ref()),
            // The owner's own install and stand stay on the stable line.
            post: if milestone.is_some() {
                Post::default()
            } else {
                config.post.clone()
            },
        };

        let would = would(&config.project.name, proposed.as_ref(), &steps);
        let plan = Plan {
            project: config.project.name.clone(),
            released,
            proposed,
            stage,
            together,
            changes,
            tally,
            checks,
            steps,
            would,
            ready,
        };
        let bumps = Bumps {
            fields: bump_fields,
            mentions: bump_texts,
            trigger: put_back.map(|(path, _)| path),
            told,
        };
        Ok((plan, bumps))
    }

    /// Every version the manifests carry, and the members that keep their
    /// own: what the plan compares and the bump rewrites, read one way.
    pub(crate) fn versions(
        &self,
        tracked: &dyn Fn(&str) -> bool,
    ) -> Result<manifest::Versions, Error> {
        let published = |path: &str| self.config.package.iter().any(|p| p.manifest == path);
        manifest::versions(
            &self.root,
            &self.config.project.manifests,
            &published,
            tracked,
        )
    }

    /// The mirrors `release.toml` names that this clone has. The remote the
    /// branch follows gets the release anyway.
    pub(crate) fn mirrors(&self) -> Result<Vec<String>, Error> {
        let follows = self.repo.upstream()?.map(|u| u.remote);
        let here = self.repo.remote_names();
        Ok(self
            .config
            .project
            .mirrors
            .iter()
            .filter(|name| here.contains(name) && follows.as_ref() != Some(name))
            .cloned()
            .collect())
    }

    /// Whether `HEAD` holds what the tag `tag` names.
    fn has(&self, tag: &str) -> bool {
        let of = |name: &str| self.repo.commit(name).ok().map(|commit| commit.id);
        match (of(tag), of("HEAD")) {
            (Some(tag), Some(head)) => self.repo.is_ancestor(&tag, &head).unwrap_or(false),
            _ => false,
        }
    }

    fn changes(&self, told: &[String]) -> Result<Vec<Change>, Error> {
        let told: Vec<&str> = told.iter().map(String::as_str).collect();
        let mut changes = Vec::new();
        for commit in self.repo.history_beyond(&told)? {
            let commit = commit?;
            // A merge brings in what is told by itself.
            if commit.parents.len() > 1 {
                continue;
            }
            let message = self.repo.message(&commit.id)?;
            changes.push(Change::read(commit.id, commit.subject, &message));
        }
        Ok(changes)
    }

    fn ask_registries(&self, registries: Option<&dyn Registries>) -> Vec<Asked> {
        self.config
            .package
            .iter()
            .map(|package| Asked {
                registry: package.registry,
                name: package.name.clone(),
                versions: match registries {
                    Some(registries) => registries
                        .versions(package.registry, &package.name)
                        .map_err(String::from),
                    None => Err(String::new()),
                },
            })
            .collect()
    }

    fn stack_check(&self, now: SystemTime) -> Result<Check, Error> {
        let now = now
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let mut oldest = None;
        let mut said = None;
        for commit in self.repo.history(None)? {
            let commit = commit?;
            let change = Change::read(commit.id.clone(), commit.subject.clone(), &commit.subject);
            if change.updates_dependencies() {
                said = Some(commit);
                break;
            }
            oldest = Some(commit);
        }
        let since = said.as_ref().map_or(i64::MIN, |c| c.committer.seconds);
        let locked = self.locked_update(since)?;
        let update = match locked {
            Some((commit, moved)) => Some((commit, format!(", {moved} packages moved"))),
            None => said.map(|commit| (commit, String::new())),
        };
        if let Some((commit, moved)) = update {
            let days = (now - commit.committer.seconds).max(0) / 86_400;
            let date = commit.committer.time.get(..10).unwrap_or_default();
            let at = format!("{} {} on {date}{moved}", short(&commit.id), commit.subject);
            return Ok(if days >= FRESH_FOR_DAYS {
                check(
                    "stack",
                    Status::Fail,
                    format!(
                        "the dependencies were last updated {days} days ago; update them first with one `chore(deps)` commit"
                    ),
                    vec![at],
                )
            } else {
                check(
                    "stack",
                    Status::Pass,
                    format!("updated {}", days_ago(days)),
                    vec![at],
                )
            });
        }
        // A project is born on the stack of its day, whoever wrote its first
        // commit: until that is a week old there is nothing to update, and an
        // empty `chore(deps)` would only say what did not happen.
        if let Some(first) = oldest {
            let days = (now - first.committer.seconds).max(0) / 86_400;
            if days < FRESH_FOR_DAYS {
                return Ok(check(
                    "stack",
                    Status::Pass,
                    format!(
                        "no update yet, and the project began {}: its stack is that day's",
                        days_ago(days)
                    ),
                    vec![format!("{} {}", short(&first.id), first.subject)],
                ));
            }
        }
        Ok(check(
            "stack",
            Status::Fail,
            "no `chore(deps)` commit in the history: the stack has never been updated".to_owned(),
            Vec::new(),
        ))
    }

    /// The newest commit after the moment `since` that moved enough packages
    /// in the lockfiles to be an update of the stack, whatever it calls
    /// itself, and how many it moved.
    fn locked_update(&self, since: i64) -> Result<Option<(Commit, usize)>, Error> {
        let mut commits: BTreeMap<String, (Commit, usize)> = BTreeMap::new();
        for path in self.repo.tracked_paths()? {
            if !locks::readable(&path) {
                continue;
            }
            let log = self.repo.file_log("HEAD", &path, LOCK_CHANGES)?;
            for revision in log.commits {
                let commit = revision.commit;
                if commit.committer.seconds <= since {
                    break;
                }
                // One with nothing before it began the file, or the clone: it
                // moved nothing.
                let (Some(parent), Some(_)) = (commit.parents.first(), &revision.change.before)
                else {
                    continue;
                };
                // The path it had there: a lockfile moves with its directory.
                let here = &revision.change.path;
                let was = revision.change.from.as_deref().unwrap_or(here);
                let (Some(before), Some(after)) = (
                    self.repo.file_at(parent, was)?,
                    self.repo.file_at(&commit.id, here)?,
                ) else {
                    continue;
                };
                let moved = locks::moved(here, &before, &after);
                let id = commit.id.clone();
                commits.entry(id).or_insert((commit, 0)).1 += moved;
            }
        }
        Ok(commits
            .into_values()
            .filter(|(_, moved)| *moved >= locks::AN_UPDATE)
            .max_by_key(|(commit, _)| commit.committer.seconds))
    }

    /// The manifests agree on one number and it is the last release or the
    /// next one; every package's manifest is among the files the bump
    /// rewrites. Returns the fields the bump rewrites.
    fn manifests_check(
        &self,
        versions: &manifest::Versions,
        from: &[Version],
        proposed: Option<&Proposal>,
    ) -> Result<(Check, Vec<Field>), Error> {
        let mut details = versions.problems.clone();
        let mut bump = Vec::new();
        let written: BTreeSet<&str> = versions.fields.iter().map(|f| f.version.as_str()).collect();
        let summary;

        if written.len() > 1 {
            for field in &versions.fields {
                details.push(format!(
                    "{} `{}` = {}",
                    field.path, field.key, field.version
                ));
            }
            summary = format!("the manifests disagree: {}", join_set(&written));
        } else if let Some(one) = written.iter().next() {
            let one = Version::parse(one).ok();
            let next = proposed.map(|p| &p.version);
            if one.is_some() && one.as_ref() == next {
                summary = format!(
                    "{} fields already say {}",
                    versions.fields.len(),
                    next.map(ToString::to_string).unwrap_or_default()
                );
            } else if let Some(one) = one.filter(|one| from.contains(one)) {
                bump = versions.fields.clone();
                summary = format!(
                    "{} fields say {one}, the bump rewrites them",
                    versions.fields.len(),
                );
            } else {
                summary = format!(
                    "the manifests say {}, which is neither the last release ({}) nor the next ({})",
                    written.iter().next().copied().unwrap_or_default(),
                    from.first().map_or("none".to_owned(), ToString::to_string),
                    next.map_or("none".to_owned(), ToString::to_string),
                );
                details.push(summary.clone());
            }
        } else {
            summary = "no manifest carries a version".to_owned();
            details.push(summary.clone());
        }

        for package in &self.config.package {
            let meta = manifest::meta(&self.root, package)?;
            if meta.name.as_deref() != Some(package.name.as_str()) {
                details.push(format!(
                    "`{}` names the package {}, release.toml calls it `{}`",
                    package.manifest,
                    meta.name.map_or("nothing".to_owned(), |n| format!("`{n}`")),
                    package.name
                ));
            }
            if !meta.publishable {
                details.push(format!(
                    "`{}` forbids publishing `{}`",
                    package.manifest, package.name
                ));
            }
            let covered = versions.fields.iter().any(|f| {
                (f.path == package.manifest && (f.key == "package.version" || f.key == "version"))
                    || (meta.inherits_version && f.key == "workspace.package.version")
            });
            if !covered {
                details.push(format!(
                    "`{}` publishes `{}` but its version is not among the manifests the bump rewrites",
                    package.manifest, package.name
                ));
            }
        }

        let status = if details.is_empty() {
            Status::Pass
        } else {
            Status::Fail
        };
        details.extend(versions.own.iter().map(|member| {
            format!(
                "{} keeps a version of its own, {}: the release leaves it",
                member.path, member.version
            )
        }));
        Ok((check("manifests", status, summary, details), bump))
    }

    /// The branch goes to the forge whose CI the run waits for. One that
    /// follows a mirror would have the run commit, push to the mirror and then
    /// ask the forge about a repository it does not have.
    fn remote_check(&self) -> Result<Check, Error> {
        let provider = self.config.ci.provider;
        let warn = |summary: String| Ok(check("remote", Status::Warn, summary, Vec::new()));
        let Some(upstream) = self.repo.upstream()? else {
            return warn(
                "HEAD is on no branch that follows a remote, so a run has nowhere to push"
                    .to_owned(),
            );
        };
        let follows = format!("{} follows {}", upstream.branch, upstream.remote);
        let Some(place) = Place::from_url(&upstream.url, Some(provider)) else {
            return warn(format!(
                "{follows} ({}), which is no address of a forge: a run cannot wait for its CI",
                upstream.url
            ));
        };
        let fits = |place: &Place| place.on_github_com() == (provider == Provider::Github);
        if fits(&place) {
            let mut details = Vec::new();
            let mirrors = self.mirrors()?;
            for name in &self.config.project.mirrors {
                details.push(if mirrors.contains(name) {
                    format!("{name} gets the branch and the tag once the tag is out")
                } else if *name == upstream.remote {
                    format!("{name} is the remote the branch follows, not a mirror of it")
                } else {
                    format!("there is no remote {name} in this clone: nothing goes there")
                });
            }
            return Ok(check(
                "remote",
                Status::Pass,
                format!("{follows} on {}", provider.label()),
                details,
            ));
        }
        let other = self
            .repo
            .remotes()?
            .into_iter()
            .filter(|remote| remote.name != upstream.remote)
            .find(|remote| {
                let url = remote.push_url.as_ref().or(remote.url.as_ref());
                url.and_then(|url| Place::from_url(url, Some(provider)))
                    .is_some_and(|place| fits(&place))
            });
        // github.com is GitHub and nothing else. Another host may be a GitHub
        // of a company's own, so it is a mirror only beside a github.com.
        Ok(match other {
            Some(other) => check(
                "remote",
                Status::Fail,
                format!(
                    "{follows} ({}), and the CI is {}'s, where {} is",
                    upstream.url,
                    provider.label(),
                    other.name
                ),
                vec![
                    format!(
                        "have it follow the forge: `git branch -u {}/{}`",
                        other.name, upstream.branch
                    ),
                    format!(
                        "a mirror gets the release too once release.toml says `mirrors = [\"{}\"]` under [project]",
                        upstream.remote
                    ),
                ],
            ),
            None if place.on_github_com() => check(
                "remote",
                Status::Fail,
                format!(
                    "{follows} ({}), which is GitHub, and release.toml says the CI is {}'s",
                    upstream.url,
                    provider.label()
                ),
                Vec::new(),
            ),
            None => check(
                "remote",
                Status::Pass,
                format!("{follows} on {}", provider.label()),
                Vec::new(),
            ),
        })
    }

    /// One README for every shop window: the root one. No published
    /// package's directory keeps its own (an example app may), every crate
    /// points at the root one, and its links work off GitHub.
    fn readme_check(&self) -> Result<Check, Error> {
        let mut details = Vec::new();
        let readme = self.root.join("README.md");
        let text = match std::fs::read_to_string(&readme) {
            Ok(text) => text,
            Err(_) => {
                return Ok(check(
                    "readme",
                    Status::Fail,
                    "there is no README.md at the root".to_owned(),
                    Vec::new(),
                ));
            }
        };

        let tracked = self.repo.tracked_paths()?;
        let package_dirs: BTreeSet<&str> = self
            .config
            .package
            .iter()
            .filter_map(|p| p.manifest.rsplit_once('/').map(|(dir, _)| dir))
            .collect();
        for path in &tracked {
            let Some((dir, name)) = path.rsplit_once('/') else {
                continue;
            };
            if name.to_ascii_lowercase().starts_with("readme") && package_dirs.contains(dir) {
                details.push(format!(
                    "`{path}` is a second README; the root one is the only source"
                ));
            }
        }

        for package in &self.config.package {
            if package.registry != Registry::Crates {
                continue;
            }
            let meta = manifest::meta(&self.root, package)?;
            match meta.readme.as_deref() {
                Some("README.md") => {}
                Some(other) => details.push(format!(
                    "`{}` shows `{other}` on crates.io, not the root README",
                    package.name
                )),
                None => details.push(format!(
                    "`{}` names no readme, so its crates.io page has none",
                    package.name
                )),
            }
        }

        for (number, line) in text.lines().enumerate() {
            for target in link_targets(line) {
                let absolute = target.starts_with("http") || target.starts_with('#');
                if !absolute && !target.is_empty() {
                    details.push(format!(
                        "README.md:{}: `{target}` is relative and breaks on crates.io and npm",
                        number + 1
                    ));
                }
            }
        }

        Ok(if details.is_empty() {
            check(
                "readme",
                Status::Pass,
                "one README, its links absolute".to_owned(),
                Vec::new(),
            )
        } else {
            check(
                "readme",
                Status::Fail,
                format!("{} problems with the README", details.len()),
                details,
            )
        })
    }

    /// Every package says what it is, and a wrapper says it in the words of
    /// the package it wraps.
    fn descriptions_check(&self) -> Result<Check, Error> {
        let mut details = Vec::new();
        let mut pairs = 0;
        for package in &self.config.package {
            let meta = manifest::meta(&self.root, package)?;
            let Some(description) = meta.description.filter(|d| !d.trim().is_empty()) else {
                details.push(format!("`{}` has no description", package.name));
                continue;
            };
            let Some(other) = self.config.wrapped(package) else {
                continue;
            };
            let wrapped = &other.name;
            pairs += 1;
            let theirs = manifest::meta(&self.root, other)?
                .description
                .unwrap_or_default();
            if theirs != description {
                details.push(format!(
                    "`{}` and `{wrapped}` describe the product differently: \"{description}\" and \"{theirs}\"",
                    package.name
                ));
            }
        }
        Ok(if details.is_empty() {
            let summary = match pairs {
                0 => format!(
                    "{} describe themselves",
                    plural(self.config.package.len(), "package")
                ),
                1 => "the wrapper says what it wraps says".to_owned(),
                n => format!("{n} wrappers say what they wrap says"),
            };
            check("descriptions", Status::Pass, summary, Vec::new())
        } else {
            check(
                "descriptions",
                Status::Fail,
                format!("{} description problems", details.len()),
                details,
            )
        })
    }

    /// Versions written into texts: each one is the last release (the bump
    /// rewrites it), the next one, a planned later one, or history. Anything
    /// else is stale. Returns the mentions the bump rewrites.
    fn texts_check(
        &self,
        from: &[Version],
        proposed: Option<&Proposal>,
    ) -> Result<(Check, Vec<Mention>), Error> {
        let mut names = vec![self.config.project.name.clone()];
        names.extend(self.config.package.iter().map(|p| p.name.clone()));
        names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        names.dedup();

        let next = proposed.map(|p| &p.version);
        let (mut bump, mut stale, mut current, mut ahead, mut history) =
            (Vec::new(), Vec::new(), 0, Vec::new(), 0);
        let mut unclosed = Vec::new();
        for path in self.repo.tracked_paths()? {
            if self.config.is_as_written(&path) || !texts::scanned(&path) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(self.root.join(&path)) else {
                continue;
            };
            let scan = texts::scan(&path, &text, &names);
            if let Some(line) = scan.unclosed {
                unclosed.push(format!(
                    "{path}:{line}: a historical-versions block opens here and never closes"
                ));
            }
            for mention in scan.mentions {
                let Ok(version) = Version::parse(&mention.version) else {
                    continue;
                };
                if mention.history {
                    history += 1;
                } else if Some(&version) == next {
                    current += 1;
                } else if from.contains(&version) {
                    bump.push(mention);
                } else if next.or(from.first()).is_some_and(|edge| &version > edge) {
                    ahead.push(mention);
                } else {
                    stale.push(mention);
                }
            }
        }

        let place = |m: &Mention| format!("{}:{}: {}", m.path, m.line, m.text);
        // A number in a table row is as likely a record ("since v1.4.0") as
        // a sample, and the bump would rewrite a record into a lie. It does
        // not stop the release - an install table is a sample - but it is
        // said before the run makes the edit.
        let tabled: Vec<String> = bump
            .iter()
            .filter(|m| m.in_table)
            .map(|m| {
                format!(
                    "in a table, the bump rewrites it: {}; if it records when something happened, put it in a historical-versions block",
                    place(m)
                )
            })
            .collect();
        let mut parts = Vec::new();
        for (count, one, many) in [
            (bump.len(), "follows the bump", "follow the bump"),
            (
                current,
                "already says the next version",
                "already say the next version",
            ),
            (ahead.len(), "names a later version", "name a later version"),
            (history, "is history", "are history"),
        ] {
            match count {
                0 => {}
                1 => parts.push(format!("1 {one}")),
                n => parts.push(format!("{n} {many}")),
            }
        }
        let check = if stale.is_empty() && unclosed.is_empty() {
            let summary = if parts.is_empty() {
                "no version written in the texts".to_owned()
            } else {
                parts.join(", ")
            };
            let status = if tabled.is_empty() {
                Status::Pass
            } else {
                Status::Warn
            };
            let mut details = tabled;
            details.extend(ahead.iter().map(|m| format!("later: {}", place(m))));
            check("texts", status, summary, details)
        } else {
            let mut details = unclosed;
            details.extend(stale.iter().map(place));
            check(
                "texts",
                Status::Fail,
                if stale.is_empty() {
                    "a historical-versions block never closes".to_owned()
                } else {
                    format!(
                        "{} stale versions in the texts: write the shape vX.Y.Z, or mark history with <!-- historical versions -->",
                        stale.len()
                    )
                },
                details,
            )
        };
        Ok((check, bump))
    }

    /// The changelog gets one section per release. A section for the new
    /// number is the release's own once the manifests carry that number too
    /// (the release edits are made and wait for their commit); before that
    /// it is a duplicate the run would write twice.
    fn changelog_check(
        &self,
        released: Option<&Version>,
        proposed: Option<&Proposal>,
        bumped: bool,
    ) -> Result<Check, Error> {
        let path = self.root.join(&self.config.project.changelog);
        let text = std::fs::read_to_string(&path).map_err(|source| Error::Read {
            path: path.clone(),
            source,
        })?;
        let sections: BTreeSet<String> = text
            .lines()
            .filter_map(crate::changelog::section_number)
            .filter_map(|number| Version::parse(number).ok().map(|v| v.to_string()))
            .collect();
        let changelog = &self.config.project.changelog;
        if let Some(next) = proposed.map(|p| p.version.to_string())
            && sections.contains(&next)
        {
            return Ok(if bumped {
                check(
                    "changelog",
                    Status::Pass,
                    format!(
                        "{changelog} has its section for {next}, as the manifests have the number"
                    ),
                    Vec::new(),
                )
            } else {
                check(
                    "changelog",
                    Status::Fail,
                    format!(
                        "{changelog} already has a section for {next}, while the manifests do not carry it yet"
                    ),
                    Vec::new(),
                )
            });
        }
        if let Some(last) = released.map(ToString::to_string)
            && !sections.contains(&last)
        {
            return Ok(check(
                "changelog",
                Status::Warn,
                format!("{changelog} has no section for {last}, the last release"),
                Vec::new(),
            ));
        }
        Ok(check(
            "changelog",
            Status::Pass,
            format!("the new section goes under the header of {changelog}"),
            Vec::new(),
        ))
    }

    /// Pushing the release's tag starts the publish workflow. A held
    /// trigger is put back by the bump: a run never tags before every
    /// package is in its registry, so holding it protects nothing. Returns
    /// the workflow to put back and the events it starts on now.
    fn trigger_check(&self, proposed: Option<&Proposal>) -> Result<(Check, PutBack), Error> {
        let Some(publish) = &self.config.ci.publish else {
            return Ok((
                check(
                    "trigger",
                    Status::Pass,
                    "release.toml names no publish workflow".to_owned(),
                    Vec::new(),
                ),
                None,
            ));
        };
        let path = format!("{}/{publish}", self.config.ci.provider.workflow_dir());
        let full = self.root.join(&path);
        let text = std::fs::read_to_string(&full).map_err(|source| Error::Read {
            path: full.clone(),
            source,
        })?;
        let tag = proposed.map_or_else(|| "v0.0.0".to_owned(), |p| p.tag.clone());
        // Packages wait for the stable release: a registry's `latest` would
        // move to an early build, and a number there cannot be taken back.
        if proposed.is_some_and(|p| p.source == Origin::Next) && !self.config.package.is_empty() {
            let starts = !self.releases_in_one_pass()
                && matches!(workflow::starts(&text, &tag), Ok(Starts::Yes));
            let check = if starts {
                check(
                    "trigger",
                    Status::Fail,
                    format!(
                        "pushing {tag} starts {publish}, and an early build goes to no registry"
                    ),
                    vec!["leave such tags out of it: `tags: ['v*', '!v*-*']`".to_owned()],
                )
            } else {
                check(
                    "trigger",
                    Status::Pass,
                    format!("{publish} stays out of an early build"),
                    Vec::new(),
                )
            };
            return Ok((check, None));
        }
        // A tag a workflow pushes with the token it is given starts no other
        // workflow: GitHub's guard against runs that start each other. What is
        // to follow such a tag has to be started by name.
        if self.releases_in_one_pass() {
            let ci = &self.config.ci.workflow;
            let ci_path = self
                .root
                .join(self.config.ci.provider.workflow_dir())
                .join(ci);
            let started = std::fs::read_to_string(ci_path)
                .is_ok_and(|ci| workflow::starts_by_name(&ci, publish));
            let check = if started || workflow::follows_a_run(&text) {
                check(
                    "trigger",
                    Status::Pass,
                    format!("{ci} sets {tag} and starts {publish}"),
                    Vec::new(),
                )
            } else {
                check(
                    "trigger",
                    Status::Fail,
                    format!("{ci} sets {tag} itself, and a tag set by a workflow starts no other"),
                    vec![format!(
                        "have it start {publish} once the release is out: `gh workflow run {publish} --ref {tag}`"
                    )],
                )
            };
            return Ok((check, None));
        }
        let by_hand = format!("put `push: {}` under its `on:` by hand", workflow::PUT_BACK);
        let fail = |summary: String, details: Vec<String>| {
            Ok((check("trigger", Status::Fail, summary, details), None))
        };
        match workflow::starts(&text, &tag) {
            Err(why) => fail(format!("{path} cannot be read: {why}"), Vec::new()),
            Ok(Starts::Yes) => Ok((
                check(
                    "trigger",
                    Status::Pass,
                    format!("pushing {tag} starts {publish}"),
                    Vec::new(),
                ),
                None,
            )),
            Ok(Starts::Filtered(patterns)) => fail(
                format!("{publish} starts on tags, but its filter leaves {tag} out"),
                vec![format!("filter: {}", patterns.join(", "))],
            ),
            Ok(Starts::BranchesOnly) => fail(
                format!("{publish} starts on pushed branches and never on a tag"),
                vec![by_hand],
            ),
            Ok(Starts::Held(events)) => {
                let restored = workflow::put_back(&text)
                    .and_then(|after| workflow::starts(&after, &tag).map_err(|e| e.to_string()));
                match restored {
                    Ok(Starts::Yes) => Ok((
                        check(
                            "trigger",
                            Status::Warn,
                            format!(
                                "{publish} has no tag trigger: the bump puts `push: {}` back",
                                workflow::PUT_BACK
                            ),
                            vec![
                                "a run tags only once every package is in its registry, so the hold protects nothing"
                                    .to_owned(),
                            ],
                        ),
                        Some((path, events)),
                    )),
                    Ok(_) | Err(_) => fail(
                        format!("{publish} has no tag trigger, and its `on:` is not a shape the bump can rewrite"),
                        vec![by_hand],
                    ),
                }
            }
        }
    }

    /// Every target an installer asks for is among the files the release
    /// page carries: an installer cannot ask for an archive the release
    /// never builds.
    fn installers_check(&self) -> Result<Check, Error> {
        let tracked: BTreeSet<String> = self.repo.tracked_paths()?.into_iter().collect();
        let present: Vec<&str> = INSTALLERS
            .into_iter()
            .filter(|p| tracked.contains(*p))
            .collect();
        if present.is_empty() {
            return Ok(check(
                "installers",
                Status::Pass,
                "no installers".to_owned(),
                Vec::new(),
            ));
        }
        let Some(page) = &self.config.page else {
            return Ok(check(
                "installers",
                Status::Warn,
                "release.toml lists no `[page] assets`, so the installers' targets are not checked"
                    .to_owned(),
                Vec::new(),
            ));
        };
        // What the table names is held to `[page] assets` when the file is read;
        // an installer need not name it again.
        let named = self
            .config
            .post
            .install
            .as_ref()
            .map(|install| &install.files)
            .filter(|files| !files.is_empty());
        let needed = self.config.installers();
        let mut asked = BTreeSet::new();
        let (mut read, mut blind, mut wrong) = (0, Vec::new(), Vec::new());
        for path in &present {
            let full = self.root.join(path);
            let text = std::fs::read_to_string(&full).map_err(|source| Error::Read {
                path: full.clone(),
                source,
            })?;
            let targets = install::targets(&text);
            // One for a system the release page has nothing for, and that asks
            // for nothing: a script that only says so, if it is there at all.
            if targets.is_empty() && !needed.contains(path) {
                continue;
            }
            read += 1;
            if targets.is_empty() {
                match named {
                    Some(files) => asked.extend(files.keys().cloned()),
                    None => blind.push(format!("{path} names no target furca can read")),
                }
            }
            for target in targets {
                let in_table = named.is_some_and(|files| files.keys().any(|k| k.contains(&target)));
                if !in_table && !page.assets.iter().any(|a| a.contains(&target)) {
                    wrong.push(format!(
                        "{path} asks for {target}, and no file of `[page] assets` is built for it"
                    ));
                }
                asked.insert(target);
            }
        }
        Ok(if !wrong.is_empty() {
            let mut details = wrong;
            details.extend(blind);
            check(
                "installers",
                Status::Fail,
                "an installer asks for a target the release does not carry".to_owned(),
                details,
            )
        } else if !blind.is_empty() {
            check(
                "installers",
                Status::Warn,
                "an installer's targets could not be read".to_owned(),
                blind,
            )
        } else {
            check(
                "installers",
                Status::Pass,
                format!(
                    "{} {} for {} the release page carries",
                    plural(read, "installer"),
                    if read == 1 { "asks" } else { "ask" },
                    plural(asked.len(), "target")
                ),
                Vec::new(),
            )
        })
    }

    /// What the run's `verify` step looks at, as lines.
    fn verify_plan(&self, proposed: Option<&Proposal>) -> Vec<String> {
        let mut lines = Vec::new();
        if let (Some(page), Some(proposed)) = (&self.config.page, proposed) {
            for name in page.names(&proposed.tag, &proposed.version) {
                lines.push(format!("release page: {name}"));
            }
        } else {
            lines.push("release page: out, not a draft".to_owned());
        }
        if proposed.is_some_and(|p| version::is_early(&p.version)) {
            lines.push("release page: marked as a pre-release".to_owned());
        } else {
            for package in &self.config.package {
                lines.push(format!("{}: {}", package.registry.label(), package.name));
            }
        }
        if self
            .config
            .page
            .as_ref()
            .is_some_and(|p| p.lists_channels())
        {
            lines.push("the list of channels names it".to_owned());
        }
        if self.config.updates.is_some() {
            lines.push("an installed product is led to it".to_owned());
        }
        lines.push("the links the manifests show".to_owned());
        lines
    }
}

/// The publish workflow whose held trigger the bump puts back, and the
/// events it starts on until then.
type PutBack = Option<(String, Vec<String>)>;

/// What one registry said about one package.
struct Asked {
    registry: Registry,
    name: String,
    /// `Err("")` when no registry was asked at all.
    versions: Result<Option<Vec<Version>>, String>,
}

/// The number: the next free one, always. The record's stage says which when
/// its number is one step after the last release and allows what was
/// committed; otherwise the stage still says how big the step is, and the
/// number is counted - a stage whose number is taken, or that would leave a
/// hole because the stage before it never went out, is no reason to stop
/// (ADR 0030). Without a record the commits say, and for a first release the
/// manifests.
fn propose(
    released: Option<&Version>,
    needed: Option<Bump>,
    stage: Option<&Stage>,
    written: Option<&Version>,
) -> Option<Proposal> {
    let (version, source) = match (released, stage) {
        (None, Some(stage)) => (stage.version.clone(), Origin::Record),
        (None, None) => (version::leads_to(written?), Origin::Manifests),
        (Some(released), stage) => {
            // A milestone merged into the stable line says so in its files.
            let milestone = written
                .filter(|w| version::is_early(w))
                .map(version::leads_to)
                .filter(|to| Bump::between(released, to).is_some());
            let ahead = stage.filter(|stage| stage.version > *released);
            let fits = ahead.filter(|stage| {
                Bump::between(released, &stage.version)
                    .is_some_and(|step| needed.is_none_or(|n| step.covers(n, released)))
            });
            if let Some(stage) = fits {
                (stage.version.clone(), Origin::Record)
            } else if let Some(milestone) = milestone {
                (milestone, Origin::Manifests)
            } else {
                let by_stage =
                    ahead.map(|stage| exact_step(size_of(&stage.version, released), released));
                let by_commits = needed.map(|needed| needed.apply(released));
                let source = if by_stage > by_commits {
                    Origin::Record
                } else {
                    Origin::Commits
                };
                (by_stage.max(by_commits)?, source)
            }
        }
    };
    Some(Proposal {
        tag: version::tag(&version),
        bump: released.and_then(|r| Bump::between(r, &version)),
        version,
        source,
    })
}

/// How big a step a stage numbered `version` stands for, whatever numbers lie
/// between it and `released`.
fn size_of(version: &Version, released: &Version) -> Bump {
    if version.major > released.major {
        Bump::Major
    } else if version.minor > released.minor {
        Bump::Minor
    } else {
        Bump::Patch
    }
}

fn number_check(
    released: Option<&Version>,
    needed: Option<Bump>,
    proposed: Option<&Proposal>,
    taken: &BTreeSet<Version>,
    stage: Option<&Stage>,
) -> Check {
    let Some(proposed) = proposed else {
        return check(
            "number",
            Status::Fail,
            match stage {
                Some(stage) => format!(
                    "nothing to propose: v{} is out, and nothing has been committed since",
                    stage.version
                ),
                None => {
                    "nothing to propose: no commits since the last release and no stage in the record"
                        .to_owned()
                }
            },
            Vec::new(),
        );
    };
    let next = &proposed.version;
    let Some(released) = released else {
        return check(
            "number",
            Status::Pass,
            format!("{} is the first release", proposed.tag),
            Vec::new(),
        );
    };
    let step = proposed.bump.map(bump_word).unwrap_or_default();
    let summary = format!("{} is free: a {step} step after v{released}", proposed.tag);
    let mut details = Vec::new();
    // The number the record had in mind is not the one that is free. The
    // release takes the free one and the record is told, so this is worth
    // reading and stops nothing.
    if let Some(stage) = stage.filter(|stage| stage.version != *next) {
        let named = version::tag(&stage.version);
        let title = &stage.title;
        details.push(if stage.version <= *released || taken.contains(&stage.version) {
            format!("the record's {named} \"{title}\" is out already")
        } else if Bump::between(released, &stage.version).is_none() {
            format!(
                "the record's {named} \"{title}\" would skip a number: it goes out as {}, and the record is told",
                proposed.tag
            )
        } else {
            format!(
                "the commits carry a {} change, more than the record's {named} \"{title}\" allows: it goes out as {}, and the record is told",
                needed.map(bump_word).unwrap_or_default(),
                proposed.tag
            )
        });
        return check("number", Status::Warn, summary, details);
    }
    if proposed.source == Origin::Record
        && let Some(needed) = needed
    {
        let from_commits = needed.apply(released);
        if &from_commits != next {
            details.push(format!(
                "the commits alone would give {}",
                version::tag(&from_commits)
            ));
        }
    }
    check("number", Status::Pass, summary, details)
}

fn commits_check(since: Option<&str>, changes: &[Change], tally: &Tally) -> Check {
    let since = since.map_or("the start".to_owned(), ToOwned::to_owned);
    if changes.is_empty() {
        return check(
            "commits",
            Status::Fail,
            format!("nothing has been committed since {since}"),
            Vec::new(),
        );
    }
    let mut parts = Vec::new();
    for (count, one, many) in [
        (tally.breaking, "breaking", "breaking"),
        (tally.features, "feature", "features"),
        (tally.fixes, "fix", "fixes"),
        (tally.other, "other", "other"),
        (
            tally.unconventional,
            "outside the convention",
            "outside the convention",
        ),
    ] {
        match count {
            0 => {}
            1 => parts.push(format!("1 {one}")),
            n => parts.push(format!("{n} {many}")),
        }
    }
    let summary = format!(
        "{} since {since}: {}",
        plural(tally.total, "commit"),
        parts.join(", ")
    );
    let odd: Vec<String> = changes
        .iter()
        .filter(|c| !c.conventional())
        .map(|c| format!("{} {}", short(&c.id), c.subject))
        .collect();
    if odd.is_empty() {
        check("commits", Status::Pass, summary, Vec::new())
    } else {
        check("commits", Status::Warn, summary, odd)
    }
}

fn registries_check(
    asked: &[Asked],
    consulted: bool,
    released_tag: Option<&(Version, String)>,
) -> Check {
    if asked.is_empty() {
        return check(
            "registries",
            Status::Pass,
            "nothing is published to a registry".to_owned(),
            Vec::new(),
        );
    }
    if !consulted {
        return check(
            "registries",
            Status::Skip,
            "the registries were not asked".to_owned(),
            Vec::new(),
        );
    }
    let mut status = Status::Pass;
    let mut details = Vec::new();
    let (mut unasked, mut new, mut untagged) = (Vec::new(), Vec::new(), Vec::new());
    for state in asked {
        let label = format!("{} `{}`", state.registry.label(), state.name);
        match &state.versions {
            Err(why) => {
                status = Status::Fail;
                unasked.push(state.name.as_str());
                details.push(format!("{label}: {why}"));
            }
            Ok(None) => {
                if status == Status::Pass {
                    status = Status::Warn;
                }
                new.push(state.name.as_str());
                details.push(format!(
                    "{label} is not published yet: the first publish is by hand, and only then can a tag publish it"
                ));
            }
            Ok(Some(versions)) => {
                let latest = versions.iter().filter(|v| v.pre.is_empty()).max();
                match (latest, released_tag) {
                    (Some(latest), Some((tagged, _))) if latest > tagged => {
                        if status == Status::Pass {
                            status = Status::Warn;
                        }
                        untagged.push(state.name.as_str());
                        details.push(format!(
                            "{label} holds {latest}, which has no tag; the newest tag is v{tagged}"
                        ));
                    }
                    (Some(latest), _) => details.push(format!("{label}: {latest}")),
                    (None, _) => details.push(format!("{label}: no release yet")),
                }
            }
        }
    }
    let summary = if !unasked.is_empty() {
        format!(
            "could not ask about {}, so the number is not proven free",
            unasked.join(", ")
        )
    } else if !new.is_empty() {
        let verb = if new.len() == 1 { "is" } else { "are" };
        format!(
            "{} {verb} not published yet: the first publish is by hand",
            new.join(", ")
        )
    } else if !untagged.is_empty() {
        let verb = if untagged.len() == 1 { "holds" } else { "hold" };
        format!("{} {verb} a release with no tag", untagged.join(", "))
    } else {
        format!("{} asked", plural(asked.len(), "package"))
    };
    check("registries", status, summary, details)
}

fn record_check(reading: Option<&Reading>, early: bool) -> Check {
    match reading {
        None => check(
            "record",
            Status::Skip,
            "the record was not asked; the number comes from the commits".to_owned(),
            Vec::new(),
        ),
        Some(Reading::Absent(why)) => check(
            "record",
            Status::Warn,
            if early {
                format!("the record will not hear of it: {why}")
            } else {
                format!("no stage from the record ({why}); the number comes from the commits")
            },
            Vec::new(),
        ),
        Some(Reading::Read { .. }) if early => check(
            "record",
            Status::Pass,
            "an early build closes no stage of the record".to_owned(),
            Vec::new(),
        ),
        Some(Reading::Read {
            stage, together, ..
        }) => {
            let named = |stage: &Stage| format!("v{} \"{}\"", stage.version, stage.title);
            check(
                "record",
                Status::Pass,
                match together.len() {
                    0 => format!("stage {}", named(stage)),
                    n => format!("{} stages are assembled and go out together", n + 1),
                },
                match together.len() {
                    0 => Vec::new(),
                    _ => std::iter::once(stage).chain(together).map(named).collect(),
                },
            )
        }
    }
}

fn check(name: &'static str, status: Status, summary: String, details: Vec<String>) -> Check {
    Check {
        name,
        status,
        summary,
        details,
    }
}

/// The version one step of `bump` after `from`, as the numbers go - unlike
/// [`Bump::apply`], a major step before 1.0 is 1.0.0.
fn exact_step(bump: Bump, from: &Version) -> Version {
    match bump {
        Bump::Major => Version::new(from.major + 1, 0, 0),
        Bump::Minor => Version::new(from.major, from.minor + 1, 0),
        Bump::Patch => Version::new(from.major, from.minor, from.patch + 1),
    }
}

fn bump_word(bump: Bump) -> &'static str {
    match bump {
        Bump::Major => "major",
        Bump::Minor => "minor",
        Bump::Patch => "patch",
    }
}

/// How long ago, in whole days gone by: not "today" and "yesterday", which
/// change at midnight and would argue with the date beside them.
fn days_ago(days: i64) -> String {
    match days {
        0 => "less than a day ago".to_owned(),
        1 => "a day ago".to_owned(),
        n => format!("{n} days ago"),
    }
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("1 {word}")
    } else {
        format!("{count} {word}s")
    }
}

fn short(id: &str) -> &str {
    &id[..id.len().min(7)]
}

fn join_set(set: &BTreeSet<&str>) -> String {
    set.iter().copied().collect::<Vec<_>>().join(", ")
}

/// Link and image targets on one Markdown or HTML line.
fn link_targets(line: &str) -> Vec<&str> {
    let mut targets = Vec::new();
    for (marker, end) in [("](", ')'), ("src=\"", '"'), ("href=\"", '"')] {
        let mut rest = line;
        while let Some(at) = rest.find(marker) {
            let target = &rest[at + marker.len()..];
            let target = &target[..target.find(end).unwrap_or(target.len())];
            // `[text](url "title")`: the title is not part of the target.
            targets.push(target.split_whitespace().next().unwrap_or_default());
            rest = &rest[at + marker.len()..];
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn stage(version: &str) -> Stage {
        Stage {
            version: v(version),
            title: "A stage".to_owned(),
        }
    }

    #[test]
    fn the_record_names_the_number_when_it_has_a_stage() {
        let p = propose(
            Some(&v("0.2.0")),
            Some(Bump::Patch),
            Some(&stage("0.3.0")),
            None,
        )
        .expect("a proposal");
        assert_eq!(
            (p.version, p.source, p.bump),
            (v("0.3.0"), Origin::Record, Some(Bump::Minor))
        );
        let p = propose(Some(&v("0.2.0")), Some(Bump::Patch), None, None).expect("a proposal");
        assert_eq!((p.version, p.source), (v("0.2.1"), Origin::Commits));
        let p = propose(None, Some(Bump::Minor), None, Some(&v("0.1.0"))).expect("a proposal");
        assert_eq!(
            (p.version, p.source, p.bump),
            (v("0.1.0"), Origin::Manifests, None)
        );
        assert!(propose(Some(&v("0.2.0")), None, None, None).is_none());
    }

    fn number(released: &str, needed: Option<Bump>, stage_version: Option<&str>) -> Check {
        let stage = stage_version.map(stage);
        let proposed = propose(Some(&v(released)), needed, stage.as_ref(), None);
        let taken: BTreeSet<Version> = [v(released)].into();
        number_check(
            Some(&v(released)),
            needed,
            proposed.as_ref(),
            &taken,
            stage.as_ref(),
        )
    }

    #[test]
    fn a_stage_that_skips_a_number_goes_out_under_the_free_one() {
        let check = number("0.5.0", Some(Bump::Minor), Some("0.7.0"));
        assert_eq!(check.status, Status::Warn, "{check:?}");
        assert!(check.summary.starts_with("v0.6.0 is free"), "{check:?}");
        assert!(check.details[0].contains("v0.7.0"), "{check:?}");
        // The stage stands for a minor step even when all it holds is fixes.
        let check = number("0.5.0", Some(Bump::Patch), Some("0.7.0"));
        assert!(check.summary.starts_with("v0.6.0 is free"), "{check:?}");
        let check = number("0.5.0", None, Some("0.5.4"));
        assert!(check.summary.starts_with("v0.5.1 is free"), "{check:?}");
    }

    #[test]
    fn a_stage_that_is_out_leaves_the_number_to_the_commits() {
        let check = number("0.5.0", Some(Bump::Minor), Some("0.5.0"));
        assert_eq!(check.status, Status::Warn);
        assert!(check.summary.starts_with("v0.6.0 is free"), "{check:?}");
        assert!(check.details[0].contains("is out already"), "{check:?}");
        // Out, and nothing new: there is no release to make.
        let check = number("0.5.0", None, Some("0.5.0"));
        assert_eq!(check.status, Status::Fail);
        assert!(check.summary.contains("nothing to propose"), "{check:?}");
    }

    #[test]
    fn a_stage_too_small_for_its_commits_goes_out_as_the_bigger_step() {
        let check = number("1.4.0", Some(Bump::Minor), Some("1.4.1"));
        assert_eq!(check.status, Status::Warn, "{check:?}");
        assert!(check.summary.starts_with("v1.5.0 is free"), "{check:?}");
        // Before 1.0 a minor step carries a breaking change.
        assert_eq!(
            number("0.4.0", Some(Bump::Major), Some("0.5.0")).status,
            Status::Pass
        );
    }

    #[test]
    fn a_milestone_merged_into_the_stable_line_gives_the_number() {
        let p = propose(
            Some(&v("1.9.0")),
            Some(Bump::Minor),
            None,
            Some(&v("2.0.0-alpha.7")),
        )
        .expect("a proposal");
        assert_eq!((p.version, p.source), (v("2.0.0"), Origin::Manifests));
    }

    #[test]
    fn a_stage_may_step_further_than_its_commits_need() {
        let check = number("0.2.0", Some(Bump::Patch), Some("0.3.0"));
        assert_eq!(check.status, Status::Pass, "{check:?}");
        assert_eq!(check.details, ["the commits alone would give v0.2.1"]);
    }

    #[test]
    fn link_targets_include_images_and_drop_titles() {
        let line = r#"<img src="assets/a.svg"> [x](https://a.b "t") [y](#z) <a href="b.md">"#;
        let mut found = link_targets(line);
        found.sort_unstable();
        assert_eq!(found, ["#z", "assets/a.svg", "b.md", "https://a.b"]);
    }
}
