//! Waiting for the runs on a commit on a forge that may be short of machines.
//! A run that had none says nothing of the commit, so it does not end the
//! wait: it is waited for until it has been started again and has had one. Nor
//! does a run that a newer push cancelled to start its own: that one is waited
//! for in its place.

use std::collections::BTreeSet;
use std::time::Duration;

use serde::Serialize;

use super::job::lacked_machines;
use super::{Forge, Run, State};
use crate::patience::Unanswered;

/// How many times a run is started before a lack of machines is taken for an
/// answer. GitHub gives a job up after a quarter of an hour, so this is some
/// two hours of there being none.
const ATTEMPTS: u64 = 6;

/// How long and how often a wait asks.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// Between two questions.
    pub every: Duration,
    /// How long the runs may take to appear after a push.
    pub appear: Duration,
    /// How long they may take to finish, from the time they are last started.
    pub limit: Duration,
    /// How long a run that had no machine is left for its repository to start
    /// again, as a workflow of its own may, before the wait asks for it.
    pub again: Duration,
}

impl Pace {
    /// The pace for a forge: every 15 seconds with a token, every minute
    /// without one (GitHub's anonymous limit is sixty an hour); five minutes
    /// for the runs to appear, two hours for them to finish.
    pub fn for_forge(has_token: bool) -> Pace {
        Pace {
            every: Duration::from_secs(if has_token { 15 } else { 60 }),
            appear: Duration::from_secs(5 * 60),
            limit: Duration::from_secs(2 * 60 * 60),
            again: Duration::from_secs(10 * 60),
        }
    }
}

/// How a wait ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase", tag = "outcome")]
pub enum Waited {
    /// Every expected workflow ran, and none failed.
    Green { runs: Vec<Run> },
    /// A run failed or was cancelled; the others may still be running.
    Red { runs: Vec<Run> },
    /// The runs that did not pass had no machine, and still have none.
    Dropped { runs: Vec<Run> },
    /// An expected workflow never appeared on the commit.
    Missing {
        runs: Vec<Run>,
        missing: Vec<String>,
    },
    /// The time ran out with runs still going.
    Timeout { runs: Vec<Run> },
}

impl Waited {
    pub fn runs(&self) -> &[Run] {
        match self {
            Waited::Green { runs }
            | Waited::Red { runs }
            | Waited::Dropped { runs }
            | Waited::Missing { runs, .. }
            | Waited::Timeout { runs } => runs,
        }
    }
}

/// The runs and how each stands, on one line.
pub fn states(runs: &[Run]) -> String {
    if runs.is_empty() {
        return "waiting for the runs to start".to_owned();
    }
    runs.iter()
        .map(|r| format!("{} {}", r.workflow, r.stands()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The run that answers for the cancelled `run`: the one a newer push started
/// in its place. A workflow whose `concurrency` cancels what it overtakes
/// leaves every commit but the last with a run that says nothing of it; the
/// newest run is of a tree that has this commit in it. `None` when nobody has
/// pushed since, and somebody's hand it was.
pub fn replaced(forge: &dyn Forge, run: &Run) -> Result<Option<Run>, Unanswered> {
    if run.state != State::Cancelled || run.newer_commit.is_some() {
        return Ok(None);
    }
    Ok(forge.newest_of(run)?.filter(|newest| newest.id != run.id))
}

/// The runs a wait is for, and how it goes about it.
pub struct Watch<'a> {
    pub forge: &'a dyn Forge,
    /// The commit.
    pub sha: &'a str,
    /// Which of its runs count.
    pub keep: &'a dyn Fn(&Run) -> bool,
    /// The workflows (file names) that must be among them; with none named, at
    /// least one run must appear. These have to pass on the commit itself: a
    /// newer push does not answer for them.
    pub expect: &'a [&'a str],
    /// Runs asked to start again just now. A forge goes on showing the attempt
    /// before for a moment, and that one is over.
    pub restarted: &'a [Run],
    /// Called between questions.
    pub sleep: &'a dyn Fn(Duration),
    /// Told each change in a line, and what holds the wait up.
    pub tell: &'a dyn Fn(&str),
}

impl Watch<'_> {
    /// Waits until every run has finished or one has failed. A run that only
    /// lacked a machine is started again once nobody else has done it.
    pub fn wait(&self) -> Result<Waited, Unanswered> {
        let pace = self.forge.pace();
        let mut waited = Duration::ZERO;
        let mut last: Option<Vec<(String, u64, State)>> = None;
        let mut told = None;
        // The attempts found to have had no machine: `(run, attempt)`.
        let mut dropped: BTreeSet<(u64, u64)> = BTreeSet::new();
        // Since when nobody has started them again.
        let mut idle: Option<Duration> = None;
        loop {
            let mut runs: Vec<Run> = self
                .forge
                .runs(self.sha)?
                .into_iter()
                .filter(|r| (self.keep)(r))
                .collect();
            for run in &mut runs {
                self.look_again(run, &mut dropped)?;
            }

            let states: Vec<(String, u64, State)> = runs
                .iter()
                .map(|r| (r.workflow.clone(), r.attempt, r.state))
                .collect();
            if last.as_ref() != Some(&states) {
                // A run started again has its whole time before it.
                let began_again = last.iter().flatten().any(|(workflow, attempt, _)| {
                    states.iter().any(|(w, a, _)| w == workflow && a > attempt)
                });
                if began_again {
                    waited = Duration::ZERO;
                    idle = None;
                }
                last = Some(states);
            }
            let line = self::states(&runs);
            if told.as_ref() != Some(&line) {
                (self.tell)(&line);
                told = Some(line);
            }

            let missing: Vec<String> = if !self.expect.is_empty() {
                self.expect
                    .iter()
                    .filter(|w| !runs.iter().any(|r| r.workflow == **w))
                    .map(|w| (*w).to_owned())
                    .collect()
            } else if runs.is_empty() {
                vec!["any workflow".to_owned()]
            } else {
                Vec::new()
            };
            if runs.iter().any(|r| r.state.red()) {
                return Ok(Waited::Red { runs });
            }
            if missing.is_empty() && runs.iter().all(|r| r.state.green()) {
                return Ok(Waited::Green { runs });
            }
            if !missing.is_empty() && waited >= pace.appear {
                return Ok(Waited::Missing { runs, missing });
            }
            let without: Vec<&Run> = runs.iter().filter(|r| r.state == State::Dropped).collect();
            if !without.is_empty() {
                let since = *idle.get_or_insert(waited);
                if waited - since >= pace.again {
                    if !self.start_again(&without) {
                        return Ok(Waited::Dropped { runs });
                    }
                    idle = Some(waited);
                }
            }
            if waited >= pace.limit {
                return Ok(Waited::Timeout { runs });
            }
            (self.sleep)(pace.every);
            waited += pace.every;
        }
    }

    /// Puts right what the forge says of `run`: one just started again still
    /// reads as it ended before, one that a newer push replaced as cancelled,
    /// and one that had no machine as cancelled or failed.
    fn look_again(
        &self,
        run: &mut Run,
        dropped: &mut BTreeSet<(u64, u64)>,
    ) -> Result<(), Unanswered> {
        if self
            .restarted
            .iter()
            .any(|r| r.id == run.id && r.attempt >= run.attempt)
        {
            run.state = State::Pending;
        }
        if !self.expect.contains(&run.workflow.as_str())
            && let Some(newer) = replaced(self.forge, run)?
        {
            *run = newer;
        }
        if !run.state.red() {
            return Ok(());
        }
        if dropped.insert((run.id, run.attempt)) {
            let bad = self.forge.bad_jobs(run)?;
            if !lacked_machines(&bad) {
                dropped.remove(&(run.id, run.attempt));
                return Ok(());
            }
            let jobs: Vec<&str> = bad
                .iter()
                .filter(|job| job.state == State::Dropped)
                .map(|job| job.name.as_str())
                .collect();
            (self.tell)(&format!(
                "{}: no machine for {}; waiting for it to be started again",
                run.workflow,
                jobs.join(", ")
            ));
        }
        run.state = State::Dropped;
        Ok(())
    }

    /// Asks for `runs` to be started again; whether every one was.
    fn start_again(&self, runs: &[&Run]) -> bool {
        runs.iter().all(|run| run.attempt < ATTEMPTS)
            && runs.iter().all(|run| match self.forge.rerun(run) {
                Ok(()) => {
                    (self.tell)(&format!("{} is started again", run.workflow));
                    true
                }
                Err(error) => {
                    (self.tell)(&format!("{} stays as it is: {error}", run.workflow));
                    false
                }
            })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::{Cell, RefCell};

    use super::super::{Job, Listed, Page};
    use super::*;

    /// A forge that answers from a script, one answer per question about the
    /// runs; the last one stands for good.
    pub(in crate::hosting) struct Scripted {
        answers: RefCell<Vec<Vec<Run>>>,
        jobs: Vec<Job>,
        reruns: Cell<usize>,
        takes_reruns: bool,
        /// What the newest run of a workflow is, by question; none stands for
        /// a commit nothing was pushed after.
        newest: RefCell<Vec<Run>>,
        /// The workflows it starts; `None` for a forge that cannot be asked.
        pub(in crate::hosting) workflows: Option<Vec<String>>,
        /// The last runs of every workflow, each with its commit.
        pub(in crate::hosting) last: Vec<(String, Run)>,
    }

    impl Forge for Scripted {
        fn runs(&self, _sha: &str) -> Result<Vec<Run>, Unanswered> {
            let mut answers = self.answers.borrow_mut();
            Ok(if answers.len() > 1 {
                answers.remove(0)
            } else {
                answers[0].clone()
            })
        }
        fn bad_jobs(&self, _run: &Run) -> Result<Vec<Job>, Unanswered> {
            Ok(self.jobs.clone())
        }
        fn newest_of(&self, run: &Run) -> Result<Option<Run>, Unanswered> {
            let mut newest = self.newest.borrow_mut();
            Ok(match newest.len() {
                0 => Some(run.clone()),
                1 => Some(newest[0].clone()),
                _ => Some(newest.remove(0)),
            })
        }
        fn workflows(&self) -> Result<Option<Vec<String>>, Unanswered> {
            Ok(self.workflows.clone())
        }
        fn last_runs(
            &self,
            workflow: &str,
            _branch: &str,
        ) -> Result<Vec<(String, Run)>, Unanswered> {
            let of_it = |(_, run): &&(String, Run)| run.workflow == workflow;
            Ok(self.last.iter().filter(of_it).cloned().collect())
        }
        fn log(&self, _job: &Job) -> Result<String, Unanswered> {
            Ok(String::new())
        }
        fn rerun(&self, _run: &Run) -> Result<(), Unanswered> {
            self.reruns.set(self.reruns.get() + 1);
            if self.takes_reruns {
                Ok(())
            } else {
                Err(Unanswered::refusal("the token cannot start a run"))
            }
        }
        fn page(&self, _tag: &str) -> Result<Option<Page>, Unanswered> {
            Ok(None)
        }
        fn download(&self, _tag: &str, asset: &str) -> Result<Vec<u8>, Unanswered> {
            Err(Unanswered::refusal(format!("no {asset} here")))
        }
        fn notes(&self, _tag: &str) -> Result<Option<String>, Unanswered> {
            Ok(None)
        }
        fn set_notes(&self, _tag: &str, _notes: &str) -> Result<(), Unanswered> {
            Ok(())
        }
        fn drop_drafts(&self, _tag: &str) -> Result<usize, Unanswered> {
            Ok(0)
        }
        fn releases(&self) -> Result<Vec<Listed>, Unanswered> {
            Ok(Vec::new())
        }
        fn attach(&self, _tag: &str, _name: &str, _bytes: &[u8]) -> Result<(), Unanswered> {
            Ok(())
        }
        fn actions_url(&self) -> String {
            String::new()
        }
        fn page_url(&self, _tag: &str) -> String {
            String::new()
        }
        fn asset_url(&self, _tag: &str, _name: &str) -> String {
            String::new()
        }
        fn pace(&self) -> Pace {
            Pace {
                every: Duration::from_secs(10),
                appear: Duration::from_secs(30),
                limit: Duration::from_secs(100),
                again: Duration::from_secs(40),
            }
        }
    }

    fn attempt(workflow: &str, state: State, attempt: u64) -> Run {
        Run {
            id: 1,
            attempt,
            workflow: workflow.to_owned(),
            name: workflow.to_owned(),
            event: "push".to_owned(),
            reference: Some("main".to_owned()),
            state,
            url: String::new(),
            newer_commit: None,
        }
    }

    pub(in crate::hosting) fn run(workflow: &str, state: State) -> Run {
        attempt(workflow, state, 1)
    }

    fn job(name: &str, state: State) -> Job {
        Job {
            id: 7,
            name: name.to_owned(),
            state,
            step: None,
            url: String::new(),
            log: Vec::new(),
            queued: "10:00".to_owned(),
            ended: "10:15".to_owned(),
        }
    }

    #[derive(Debug)]
    struct Went {
        end: Waited,
        sleeps: usize,
        said: Vec<String>,
        reruns: usize,
    }

    impl Scripted {
        pub(in crate::hosting) fn new(answers: Vec<Vec<Run>>, jobs: Vec<Job>) -> Scripted {
            Scripted {
                answers: RefCell::new(answers),
                jobs,
                reruns: Cell::new(0),
                takes_reruns: true,
                newest: RefCell::default(),
                workflows: None,
                last: Vec::new(),
            }
        }

        fn wait(&self, restarted: &[Run]) -> Went {
            let sleeps = Cell::new(0);
            let said = RefCell::new(Vec::new());
            let end = Watch {
                forge: self,
                sha: "abc",
                keep: &|_| true,
                expect: &["ci.yml"],
                restarted,
                sleep: &|_| sleeps.set(sleeps.get() + 1),
                tell: &|line| said.borrow_mut().push(line.to_owned()),
            }
            .wait()
            .expect("the forge answers");
            Went {
                end,
                sleeps: sleeps.get(),
                said: said.into_inner(),
                reruns: self.reruns.get(),
            }
        }
    }

    fn waited(answers: Vec<Vec<Run>>) -> Went {
        Scripted::new(answers, Vec::new()).wait(&[])
    }

    #[test]
    fn a_wait_ends_green_when_every_expected_run_has_passed() {
        let went = waited(vec![
            vec![],
            vec![run("ci.yml", State::Pending)],
            vec![
                run("ci.yml", State::Success),
                run("lint.yml", State::Skipped),
            ],
        ]);
        assert!(matches!(went.end, Waited::Green { .. }), "{went:?}");
        assert_eq!(went.sleeps, 2);
        assert_eq!(
            went.said,
            [
                "waiting for the runs to start",
                "ci.yml running",
                "ci.yml passed, lint.yml skipped"
            ]
        );
    }

    #[test]
    fn a_wait_stops_at_the_first_failure() {
        let went = waited(vec![vec![
            run("ci.yml", State::Pending),
            run("docs.yml", State::Failure),
        ]]);
        assert!(matches!(went.end, Waited::Red { .. }), "{went:?}");
        assert_eq!(went.sleeps, 0);
    }

    #[test]
    fn a_workflow_that_never_appears_is_missing_and_a_slow_one_times_out() {
        let went = waited(vec![vec![run("docs.yml", State::Success)]]);
        assert_eq!(
            went.end,
            Waited::Missing {
                runs: vec![run("docs.yml", State::Success)],
                missing: vec!["ci.yml".to_owned()]
            }
        );
        assert_eq!(went.sleeps, 3, "appear is 30 seconds at 10 a question");

        let went = waited(vec![vec![run("ci.yml", State::Pending)]]);
        assert!(matches!(went.end, Waited::Timeout { .. }), "{went:?}");
        assert_eq!(went.sleeps, 10);
    }

    #[test]
    fn a_run_with_no_machine_is_waited_for_until_it_is_started_again() {
        let went = Scripted::new(
            vec![
                vec![attempt("ci.yml", State::Cancelled, 1)],
                vec![attempt("ci.yml", State::Cancelled, 1)],
                vec![attempt("ci.yml", State::Pending, 2)],
                vec![attempt("ci.yml", State::Success, 2)],
            ],
            vec![job("macos-latest", State::Dropped)],
        )
        .wait(&[]);
        assert!(matches!(went.end, Waited::Green { .. }), "{went:?}");
        assert_eq!(went.reruns, 0, "its repository did it");
        assert_eq!(
            went.said,
            [
                "ci.yml: no machine for macos-latest; waiting for it to be started again",
                "ci.yml no machine",
                "ci.yml running",
                "ci.yml passed"
            ]
        );
    }

    #[test]
    fn a_run_nobody_starts_again_is_started_by_the_wait() {
        let bad = vec![job("macos-latest", State::Dropped)];
        let mut answers = vec![vec![attempt("ci.yml", State::Cancelled, 1)]; 6];
        answers.push(vec![attempt("ci.yml", State::Success, 2)]);
        let went = Scripted::new(answers.clone(), bad.clone()).wait(&[]);
        assert!(matches!(went.end, Waited::Green { .. }), "{went:?}");
        assert_eq!(went.reruns, 1);
        assert!(went.said.contains(&"ci.yml is started again".to_owned()));

        let mut refusing = Scripted::new(answers, bad.clone());
        refusing.takes_reruns = false;
        let went = refusing.wait(&[]);
        assert!(matches!(went.end, Waited::Dropped { .. }), "{went:?}");
        assert!(
            went.said
                .contains(&"ci.yml stays as it is: the token cannot start a run".to_owned()),
            "{went:?}"
        );

        // Started as often as makes sense, and still no machine.
        let last = vec![vec![attempt("ci.yml", State::Cancelled, ATTEMPTS)]];
        let went = Scripted::new(last, bad).wait(&[]);
        assert!(matches!(went.end, Waited::Dropped { .. }), "{went:?}");
        assert_eq!(went.reruns, 0);
    }

    /// A run on the push after, of the same workflow.
    fn newer(workflow: &str, state: State) -> Run {
        Run {
            id: 2,
            newer_commit: Some("1a2b3c4d5e6f".to_owned()),
            ..run(workflow, state)
        }
    }

    #[test]
    fn the_run_of_a_newer_push_answers_for_the_one_it_cancelled() {
        let answers = vec![
            vec![
                run("audit.yml", State::Pending),
                run("ci.yml", State::Pending),
            ],
            vec![
                run("audit.yml", State::Cancelled),
                run("ci.yml", State::Pending),
            ],
            vec![
                run("audit.yml", State::Cancelled),
                run("ci.yml", State::Pending),
            ],
            vec![
                run("audit.yml", State::Cancelled),
                run("ci.yml", State::Success),
            ],
        ];
        let replaced_by = |states: [State; 2]| {
            let forge = Scripted::new(answers.clone(), Vec::new());
            *forge.newest.borrow_mut() = states.map(|s| newer("audit.yml", s)).to_vec();
            forge.wait(&[])
        };
        let went = replaced_by([State::Pending, State::Success]);
        assert!(matches!(went.end, Waited::Green { .. }), "{went:?}");
        assert_eq!(
            went.said,
            [
                "audit.yml running, ci.yml running",
                "audit.yml running on 1a2b3c4, ci.yml running",
                "audit.yml passed on 1a2b3c4, ci.yml running",
                "audit.yml passed on 1a2b3c4, ci.yml passed",
            ]
        );
        let went = replaced_by([State::Pending, State::Failure]);
        assert!(matches!(went.end, Waited::Red { .. }), "{went:?}");
    }

    #[test]
    fn a_run_cancelled_by_hand_or_wanted_on_this_commit_is_red() {
        let went = waited(vec![vec![
            run("audit.yml", State::Cancelled),
            run("ci.yml", State::Pending),
        ]]);
        assert!(matches!(went.end, Waited::Red { .. }), "{went:?}");

        // What a release is tagged on has passed there, and not in a newer
        // tree.
        let forge = Scripted::new(vec![vec![run("ci.yml", State::Cancelled)]], Vec::new());
        *forge.newest.borrow_mut() = vec![newer("ci.yml", State::Success)];
        let went = forge.wait(&[]);
        assert!(matches!(went.end, Waited::Red { .. }), "{went:?}");
    }

    #[test]
    fn a_job_that_failed_beside_one_with_no_machine_is_a_failure() {
        let went = Scripted::new(
            vec![vec![run("ci.yml", State::Failure)]],
            vec![
                job("macos-latest", State::Dropped),
                job("ubuntu-latest", State::Failure),
            ],
        )
        .wait(&[]);
        assert!(matches!(went.end, Waited::Red { .. }), "{went:?}");
    }

    #[test]
    fn a_run_started_again_has_its_whole_time_before_it() {
        let mut answers = vec![vec![attempt("ci.yml", State::Pending, 1)]; 8];
        answers.push(vec![attempt("ci.yml", State::Cancelled, 1)]);
        answers.extend(vec![vec![attempt("ci.yml", State::Pending, 2)]; 8]);
        answers.push(vec![attempt("ci.yml", State::Success, 2)]);
        let went = Scripted::new(answers, vec![job("macos-latest", State::Dropped)]).wait(&[]);
        assert!(matches!(went.end, Waited::Green { .. }), "{went:?}");
        assert!(went.sleeps > 10, "longer than one attempt may take");
    }

    #[test]
    fn a_run_started_again_by_hand_is_not_read_as_it_ended_before() {
        let went = Scripted::new(
            vec![
                vec![attempt("ci.yml", State::Failure, 2)],
                vec![attempt("ci.yml", State::Pending, 3)],
                vec![attempt("ci.yml", State::Success, 3)],
            ],
            Vec::new(),
        )
        .wait(&[attempt("ci.yml", State::Failure, 2)]);
        assert!(matches!(went.end, Waited::Green { .. }), "{went:?}");
        assert_eq!(went.said, ["ci.yml running", "ci.yml passed"]);
    }
}
