//! `checks`: the CI runs on a commit, why one failed, and starting one again -
//! and the waiting for them that `push --wait-ci` shares.

use std::path::Path;

use furca_core::Repository;
use furca_release::hosting::{
    Forge, Job, Run, State, WORKFLOWS, Waited, Watch, failures, lacked_machines, replaced, silent,
    starts_on_push,
};
use furca_release::{Patience, Patient};
use serde::Serialize;

use crate::{Answer, Common, emit, forge, not_a_forge, open, provider_of, remote_of, say, short};

/// A run, and of one that did not end well the jobs that did not.
#[derive(Serialize)]
pub(crate) struct Checked {
    #[serde(flatten)]
    run: Run,
    jobs: Vec<Job>,
}

/// A workflow that a push to the branch starts and that has no run on the
/// commit, with its last run on a commit under it.
#[derive(Serialize)]
pub(crate) struct Quiet {
    workflow: String,
    reference: String,
    /// The commit its last run is on; `None` when it has none.
    commit: Option<String>,
    last: Option<Checked>,
}

impl Quiet {
    /// How its last run stands; `None` when it never ran.
    fn state(&self) -> Option<State> {
        self.last.as_ref().map(|c| c.run.state)
    }

    /// The commit its last run is on, or the one of the newer push that took
    /// the run's place.
    fn on(&self) -> Option<&str> {
        let newer = self
            .last
            .as_ref()
            .and_then(|c| c.run.newer_commit.as_deref());
        newer.or(self.commit.as_deref()).map(short)
    }

    /// What it has against the commit.
    fn against(&self) -> Option<String> {
        let (state, on) = (self.state()?, self.on()?);
        let what = match state {
            State::Success | State::Skipped => return None,
            State::Pending => format!("is still running on {on}"),
            State::Cancelled => format!("was cancelled on {on}"),
            State::Failure => format!("failed on {on}"),
            State::Dropped => {
                format!("had no machine on {on}; `furca checks {on} --rerun --wait` asks again")
            }
        };
        Some(format!("{} has no run here and {what}", self.workflow))
    }
}

/// Whether nothing the `quiet` workflows said last is against the commit.
fn well(quiet: &[Quiet]) -> bool {
    quiet.iter().all(|q| q.state().is_none_or(State::green))
}

/// What `checks` read, for `--json`.
#[derive(Serialize)]
pub(crate) struct Checks {
    commit: String,
    runs: Vec<Checked>,
    /// The workflows with no run on the commit.
    silent: Vec<Quiet>,
    /// Every run has ended and none of them failed, and neither did the last
    /// run of a workflow that is silent here.
    green: bool,
}

/// How a wait for the runs ended, for `--json`.
#[derive(Serialize)]
pub(crate) struct Ended {
    /// `green`, `red`, `dropped`, `missing` or `timeout`.
    outcome: &'static str,
    pub(crate) runs: Vec<Checked>,
    /// The workflows that never started.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    missing: Vec<String>,
    /// The workflows that the push does not start, though it is to a branch
    /// of theirs.
    silent: Vec<Quiet>,
}

impl Ended {
    pub(crate) fn green(&self) -> bool {
        self.outcome == "green"
    }

    /// Takes in what the workflows with no run on the commit said last: a
    /// push is no greener than that.
    pub(crate) fn heed(&mut self, silent: Vec<Quiet>) {
        if self.green() {
            let any =
                |wanted: &dyn Fn(State) -> bool| silent.iter().filter_map(Quiet::state).any(wanted);
            if any(&State::red) {
                self.outcome = "red";
            } else if any(&|state| state == State::Dropped) {
                self.outcome = "dropped";
            } else if any(&|state| !state.done()) {
                self.outcome = "timeout";
            }
        }
        self.silent = silent;
    }
}

/// Asks `forge` through a network that breaks, saying when it does.
pub(crate) fn patient<'a>(forge: &'a dyn Forge) -> Patient<'a, dyn Forge + 'a> {
    Patient::new(
        forge,
        Patience {
            every: forge.pace().every,
            sleep: &std::thread::sleep,
            tell: &|line| say("ci", line),
        },
    )
}

/// Waits for the runs on `commit` that `keep` selects, with a line on standard
/// error for each change.
pub(crate) fn wait(
    forge: &dyn Forge,
    commit: &str,
    keep: &dyn Fn(&Run) -> bool,
    restarted: &[Run],
) -> Result<Ended, String> {
    let waited = Watch {
        forge,
        sha: commit,
        keep,
        expect: &[],
        restarted,
        sleep: &std::thread::sleep,
        tell: &|line| say("ci", line),
    }
    .wait()?;
    let (outcome, runs, missing) = match waited {
        Waited::Green { runs } => ("green", runs, Vec::new()),
        Waited::Red { runs } => ("red", runs, Vec::new()),
        Waited::Dropped { runs } => ("dropped", runs, Vec::new()),
        Waited::Missing { runs, missing } => ("missing", runs, missing),
        Waited::Timeout { runs } => ("timeout", runs, Vec::new()),
    };
    Ok(Ended {
        outcome,
        runs: looked_into(forge, runs),
        missing,
        silent: Vec::new(),
    })
}

/// The workflows that a push to `branch` starts and that have no run on
/// `commit`, each with what it said last of a commit under it - once that run
/// has ended, when `waiting`. What the forge does not tell of them is said and
/// left out: the runs on the commit itself are the answer.
pub(crate) fn unheard(
    forge: &dyn Forge,
    repo: &Repository,
    commit: &str,
    branch: &str,
    runs: &[Checked],
    waiting: bool,
) -> Vec<Quiet> {
    let started = match starting(repo, commit, branch) {
        Ok(started) => started,
        Err(error) => {
            say("ci", &format!("{WORKFLOWS}: {error}"));
            return Vec::new();
        }
    };
    let runs: Vec<Run> = runs.iter().map(|c| c.run.clone()).collect();
    let holds = |under: &str| repo.is_ancestor(under, commit).unwrap_or(false);
    let found = match silent(forge, &started, branch, &runs, &holds) {
        Ok(found) => found,
        Err(error) => {
            say("ci", &format!("workflows with no run here: {error}"));
            return Vec::new();
        }
    };
    found
        .into_iter()
        .map(|quiet| {
            let (commit, run) = quiet.last.unzip();
            let last = run.map(|run| {
                let after = commit
                    .as_deref()
                    .filter(|_| waiting && !run.state.done())
                    .and_then(|under| heard_out(forge, under, &run));
                after.or_else(|| looked_into(forge, vec![run]).pop())
            });
            Quiet {
                workflow: quiet.workflow,
                reference: quiet.reference,
                commit,
                last: last.flatten(),
            }
        })
        .collect()
}

/// The names of the workflows in `commit` that a push to `branch` starts.
fn starting(
    repo: &Repository,
    commit: &str,
    branch: &str,
) -> Result<Vec<String>, furca_core::Error> {
    let mut out = Vec::new();
    for name in repo.files_in(commit, WORKFLOWS)? {
        let text = repo.file_at(commit, &format!("{WORKFLOWS}/{name}"))?;
        let text = text.unwrap_or_default();
        if starts_on_push(&name, &String::from_utf8_lossy(&text), branch) {
            out.push(name);
        }
    }
    Ok(out)
}

/// Waits for `run`, still going on the commit `under`, and says how it ended.
fn heard_out(forge: &dyn Forge, under: &str, run: &Run) -> Option<Checked> {
    say(
        "ci",
        &format!(
            "{} has no run here; waiting for the one on {}",
            run.workflow,
            short(under)
        ),
    );
    let same = |r: &Run| {
        r.workflow == run.workflow && r.event == run.event && r.reference == run.reference
    };
    match wait(forge, under, &same, &[]) {
        Ok(ended) => ended.runs.into_iter().next(),
        Err(error) => {
            say("ci", &format!("{}: {error}", run.workflow));
            None
        }
    }
}

/// The branch whose pushes `commit` was among: the one the current branch
/// follows, or the one a run on the commit was started for. `None` when the
/// commit is on no branch of `remote` as it was last seen.
fn branch_of(repo: &Repository, remote: &str, commit: &str, runs: &[Checked]) -> Option<String> {
    let upstream = repo.upstream().ok().flatten();
    let followed = upstream.and_then(|u| u.merge.strip_prefix("refs/heads/").map(str::to_owned));
    let started = runs
        .iter()
        .filter(|c| c.run.event == "push")
        .filter_map(|c| c.run.reference.clone());
    followed.into_iter().chain(started).find(|branch| {
        repo.is_ancestor(commit, &format!("refs/remotes/{remote}/{branch}"))
            .unwrap_or(false)
    })
}

/// The runs, each that did not end well with the jobs that did not, and in
/// place of one that a newer push cancelled the run of that push. A forge that
/// will not tell them leaves the run as it read before.
fn looked_into(forge: &dyn Forge, runs: Vec<Run>) -> Vec<Checked> {
    runs.into_iter()
        .map(|mut run| {
            match replaced(forge, &run) {
                Ok(Some(newer)) => run = newer,
                Ok(None) => {}
                Err(error) => say("ci", &format!("{}: {error}", run.workflow)),
            }
            let mut jobs = Vec::new();
            if run.state.done() && !run.state.green() {
                match failures(forge, &run) {
                    Ok(bad) => jobs = bad,
                    Err(error) => say("ci", &format!("{}: {error}", run.workflow)),
                }
                if lacked_machines(&jobs) {
                    run.state = State::Dropped;
                }
            }
            Checked { run, jobs }
        })
        .collect()
}

pub(crate) fn checks(
    common: &Common,
    revision: &str,
    waiting: bool,
    rerun: bool,
) -> Result<Answer, String> {
    let (checks, restarted) = look(&common.repo, revision, waiting, rerun)?;
    emit(common.json, &checks, checks_text)?;
    // Asked only to start them again, it did.
    Ok(if checks.green || (!waiting && restarted) {
        Answer::Yes
    } else {
        Answer::No
    })
}

/// What CI says of `revision` in the repository at `path`, and whether a run was
/// started again.
pub(crate) fn look(
    path: &Path,
    revision: &str,
    waiting: bool,
    rerun: bool,
) -> Result<(Checks, bool), String> {
    let repo = open(path)?;
    let commit = repo.commit(revision).map_err(|e| e.to_string())?.id;
    let (remote, url) = remote_of(&repo)?;
    let forge = forge(&url, provider_of(&repo)).ok_or_else(|| not_a_forge(&remote, &url))?;
    let forge = patient(forge.as_ref());

    let mut restarted = Vec::new();
    if rerun {
        for run in forge.runs(&commit)? {
            if run.state.red() {
                forge.rerun(&run)?;
                say("ci", &format!("{} is started again", run.workflow));
                restarted.push(run);
            }
        }
        if restarted.is_empty() {
            say("ci", "no run has failed, so none is started again");
        }
    }
    let runs = if waiting {
        wait(&forge, &commit, &|_| true, &restarted)?.runs
    } else {
        let mut runs = forge.runs(&commit)?;
        // The forge goes on showing the attempt before for a moment.
        for run in &mut runs {
            if restarted
                .iter()
                .any(|r| r.id == run.id && r.attempt >= run.attempt)
            {
                run.state = State::Pending;
            }
        }
        looked_into(&forge, runs)
    };

    let own = !runs.is_empty() && runs.iter().all(|c| c.run.state.green());
    let silent = match branch_of(&repo, &remote, &commit, &runs) {
        // Nothing to wait for elsewhere once the commit's own runs are red.
        Some(branch) => unheard(&forge, &repo, &commit, &branch, &runs, waiting && own),
        None => Vec::new(),
    };
    let green = own && well(&silent);
    let checks = Checks {
        commit,
        runs,
        silent,
        green,
    };
    Ok((checks, !restarted.is_empty()))
}

/// The runs in columns, then the workflows with none on the commit, and under
/// them why each that failed did.
fn run_lines(runs: &[Checked], silent: &[Quiet]) -> Vec<String> {
    let on = |run: &Run| run.reference.clone().unwrap_or_else(|| "-".to_owned());
    let mut rows: Vec<[String; 4]> = Vec::new();
    for Checked { run, .. } in runs {
        let started = match &run.newer_commit {
            Some(commit) => format!("{} ({}, newer {})", run.event, on(run), short(commit)),
            None => format!("{} ({})", run.event, on(run)),
        };
        rows.push([
            run.state.word().to_owned(),
            run.workflow.clone(),
            started,
            run.url.clone(),
        ]);
    }
    for quiet in silent {
        let [word, started, url] = match (&quiet.last, quiet.on()) {
            (Some(Checked { run, .. }), Some(commit)) => [
                run.state.word().to_owned(),
                format!("{} ({}), not here but on {commit}", run.event, on(run)),
                run.url.clone(),
            ],
            _ => [
                "no run".to_owned(),
                format!("push ({}), not here nor before", quiet.reference),
                String::new(),
            ],
        };
        rows.push([word, quiet.workflow.clone(), started, url]);
    }
    let wide = |column: usize| rows.iter().map(|row| row[column].len()).max().unwrap_or(0);
    let (word, workflow, by) = (wide(0).max(9), wide(1), wide(2));
    let mut out: Vec<String> = rows
        .iter()
        .map(|[state, name, started, url]| {
            format!("  {state:<word$}  {name:<workflow$}  {started:<by$}  {url}")
                .trim_end()
                .to_owned()
        })
        .collect();
    let elsewhere = silent.iter().filter_map(|quiet| quiet.last.as_ref());
    for Checked { run, jobs } in runs.iter().chain(elsewhere).filter(|c| !c.jobs.is_empty()) {
        out.push(String::new());
        out.push(run.workflow.clone());
        for job in jobs {
            out.push(format!("  {}", job.said()));
            out.extend(job.log.iter().map(|line| format!("    {line}")));
        }
    }
    if out.len() > rows.len() {
        out.push(String::new());
    }
    out
}

/// Why a commit whose own runs are green is not.
fn held_back(runs: &[Checked], silent: &[Quiet]) -> Option<String> {
    if runs.is_empty() || !runs.iter().all(|c| c.run.state.green()) {
        return None;
    }
    silent.iter().find_map(Quiet::against)
}

/// How the CI runs a push started ended, a line each and a word for all.
pub(crate) fn ended_lines(ci: &Ended) -> Vec<String> {
    let mut out = run_lines(&ci.runs, &ci.silent);
    if let Some(against) = held_back(&ci.runs, &ci.silent) {
        out.push(format!("CI is not green: {against}."));
        return out;
    }
    out.push(
        match ci.outcome {
            "green" => "CI is green.",
            "red" => "CI failed.",
            "dropped" => {
                "The forge had no machine for CI; `furca checks --rerun --wait` asks again."
            }
            "missing" => "No CI run started for the push.",
            _ => "CI is still running; `furca checks --wait` waits on.",
        }
        .to_owned(),
    );
    out
}

fn checks_text(checks: &Checks) -> String {
    if checks.runs.is_empty() {
        let mut out = vec![format!("No CI runs on {}", short(&checks.commit))];
        out.extend(run_lines(&checks.runs, &checks.silent));
        return out.join("\n").trim_end().to_owned();
    }
    let any = |wanted: &dyn Fn(State) -> bool| checks.runs.iter().any(|c| wanted(c.run.state));
    let mut out = vec![format!("CI on {}", short(&checks.commit))];
    out.extend(run_lines(&checks.runs, &checks.silent));
    if let Some(against) = held_back(&checks.runs, &checks.silent) {
        out.push(format!("Not green: {against}."));
        return out.join("\n");
    }
    out.push(
        if checks.green {
            "Green."
        } else if any(&State::red) {
            "Red."
        } else if any(&|state| state == State::Dropped) {
            "The forge had no machine; `furca checks --rerun --wait` asks again."
        } else {
            "Running."
        }
        .to_owned(),
    );
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: &str = "4c3ea3f000000000000000000000000000000000";
    const UNDER: &str = "1a2b3c4000000000000000000000000000000000";

    fn checked(workflow: &str, state: State) -> Checked {
        Checked {
            run: Run {
                id: 1,
                attempt: 1,
                workflow: workflow.to_owned(),
                name: workflow.to_owned(),
                event: "push".to_owned(),
                reference: Some("main".to_owned()),
                state,
                url: format!("https://example.com/{workflow}"),
                newer_commit: None,
            },
            jobs: Vec::new(),
        }
    }

    fn quiet(workflow: &str, state: Option<State>) -> Quiet {
        Quiet {
            workflow: workflow.to_owned(),
            reference: "main".to_owned(),
            commit: state.map(|_| UNDER.to_owned()),
            last: state.map(|state| checked(workflow, state)),
        }
    }

    fn said(runs: Vec<Checked>, silent: Vec<Quiet>) -> Vec<String> {
        let green = runs.iter().all(|c| c.run.state.green()) && well(&silent);
        let text = checks_text(&Checks {
            commit: HERE.to_owned(),
            runs,
            silent,
            green,
        });
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn a_commit_is_no_greener_than_the_last_run_of_a_workflow_it_has_none_of() {
        let docs = || vec![checked("docs.yml", State::Success)];
        assert_eq!(
            said(docs(), vec![quiet("ci.yml", Some(State::Failure))]),
            [
                "CI on 4c3ea3f",
                "  passed     docs.yml  push (main)                           https://example.com/docs.yml",
                "  failed     ci.yml    push (main), not here but on 1a2b3c4  https://example.com/ci.yml",
                "Not green: ci.yml has no run here and failed on 1a2b3c4.",
            ]
        );
        let last = |runs, silent| said(runs, silent).pop().unwrap_or_default();
        assert_eq!(
            last(docs(), vec![quiet("ci.yml", Some(State::Pending))]),
            "Not green: ci.yml has no run here and is still running on 1a2b3c4."
        );
        assert_eq!(
            last(docs(), vec![quiet("ci.yml", Some(State::Dropped))]),
            "Not green: ci.yml has no run here and had no machine on 1a2b3c4; \
             `furca checks 1a2b3c4 --rerun --wait` asks again."
        );
        for well in [Some(State::Success), Some(State::Skipped), None] {
            assert_eq!(last(docs(), vec![quiet("ci.yml", well)]), "Green.");
        }
        // What failed on the commit itself is the first thing to say.
        let red = vec![checked("docs.yml", State::Failure)];
        assert_eq!(
            last(red, vec![quiet("ci.yml", Some(State::Failure))]),
            "Red."
        );
    }

    #[test]
    fn a_commit_with_no_run_at_all_says_where_its_workflows_ran() {
        assert_eq!(
            said(
                Vec::new(),
                vec![
                    quiet("ci.yml", Some(State::Success)),
                    quiet("new.yml", None)
                ]
            ),
            [
                "No CI runs on 4c3ea3f",
                "  passed     ci.yml   push (main), not here but on 1a2b3c4  https://example.com/ci.yml",
                "  no run     new.yml  push (main), not here nor before",
            ]
        );
    }

    #[test]
    fn a_push_ends_as_the_workflows_it_does_not_start_ended_last() {
        for (outcome, state, after) in [
            ("green", Some(State::Success), "green"),
            ("green", None, "green"),
            ("green", Some(State::Failure), "red"),
            ("green", Some(State::Cancelled), "red"),
            ("green", Some(State::Dropped), "dropped"),
            ("green", Some(State::Pending), "timeout"),
            ("red", Some(State::Success), "red"),
            ("missing", Some(State::Success), "missing"),
        ] {
            let mut ended = Ended {
                outcome,
                runs: vec![checked("docs.yml", State::Success)],
                missing: Vec::new(),
                silent: Vec::new(),
            };
            ended.heed(vec![quiet("ci.yml", state)]);
            assert_eq!(ended.outcome, after, "{outcome} then {state:?}");
            assert_eq!(ended.silent.len(), 1);
        }
    }
}
