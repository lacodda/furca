//! `checks`: the CI runs on a commit, why one failed, and starting one again -
//! and the waiting for them that `push --wait-ci` shares.

use furca_release::hosting::{
    Forge, Job, Run, State, Waited, Watch, failures, lacked_machines, replaced,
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

/// What `checks` read, for `--json`.
#[derive(Serialize)]
struct Checks {
    commit: String,
    runs: Vec<Checked>,
    /// Every run has ended and none of them failed.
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
}

impl Ended {
    pub(crate) fn green(&self) -> bool {
        self.outcome == "green"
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
    let repo = open(&common.repo)?;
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

    let green = !runs.is_empty() && runs.iter().all(|c| c.run.state.green());
    let checks = Checks {
        commit,
        runs,
        green,
    };
    emit(common.json, &checks, checks_text)?;
    // Asked only to start them again, it did.
    Ok(if green || (!waiting && !restarted.is_empty()) {
        Answer::Yes
    } else {
        Answer::No
    })
}

/// The runs in columns, and under them why each that failed did.
fn run_lines(runs: &[Checked]) -> Vec<String> {
    let started = |r: &Run| {
        let on = r.reference.as_deref().unwrap_or("-");
        match &r.newer_commit {
            Some(commit) => format!("{} ({on}, newer {})", r.event, short(commit)),
            None => format!("{} ({on})", r.event),
        }
    };
    let wide = |width: &dyn Fn(&Run) -> usize| runs.iter().map(|c| width(&c.run)).max();
    let word = wide(&|r| r.state.word().len()).unwrap_or(0).max(9);
    let workflow = wide(&|r| r.workflow.len()).unwrap_or(0);
    let by = wide(&|r| started(r).len()).unwrap_or(0);
    let mut out: Vec<String> = runs
        .iter()
        .map(|Checked { run, .. }| {
            format!(
                "  {:<word$}  {:<workflow$}  {:<by$}  {}",
                run.state.word(),
                run.workflow,
                started(run),
                run.url
            )
        })
        .collect();
    for Checked { run, jobs } in runs.iter().filter(|c| !c.jobs.is_empty()) {
        out.push(String::new());
        out.push(run.workflow.clone());
        for job in jobs {
            out.push(format!("  {}", job.said()));
            out.extend(job.log.iter().map(|line| format!("    {line}")));
        }
    }
    if out.len() > runs.len() {
        out.push(String::new());
    }
    out
}

/// How the CI runs a push started ended, a line each and a word for all.
pub(crate) fn ended_lines(ci: &Ended) -> Vec<String> {
    let mut out = run_lines(&ci.runs);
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
        return format!("No CI runs on {}", short(&checks.commit));
    }
    let any = |wanted: &dyn Fn(State) -> bool| checks.runs.iter().any(|c| wanted(c.run.state));
    let mut out = vec![format!("CI on {}", short(&checks.commit))];
    out.extend(run_lines(&checks.runs));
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
