//! The workflows that say nothing of a commit though a push to its branch
//! starts them: their `paths` leave it out, its message skips CI, or it went
//! in with others above it. What they said last of a commit under it still
//! holds, and a commit is no greener than that.

use super::{Forge, Run};
use crate::patience::Unanswered;
use crate::workflow::starts_on_branch;

/// Where GitHub reads a repository's workflows.
pub const WORKFLOWS: &str = ".github/workflows";

/// A workflow with no run on the commit asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Silent {
    /// The workflow's file name.
    pub workflow: String,
    /// The branch a push to which starts it.
    pub reference: String,
    /// Its last run on a commit the one asked about holds, and that commit;
    /// `None` when it never ran on one, or too long ago to be told of.
    pub last: Option<(String, Run)>,
}

/// Whether the file `name` is a workflow that a push to `branch` starts, as
/// its `text` has it.
pub fn starts_on_push(name: &str, text: &str, branch: &str) -> bool {
    (name.ends_with(".yml") || name.ends_with(".yaml")) && starts_on_branch(text, branch)
}

/// Of the `started` workflows, those that a push to `branch` starts, the ones
/// with no run among `runs`, and what each said last. `holds` says whether the
/// commit asked about has another one under it: a run on a later commit tells
/// nothing of this one.
///
/// A forge that cannot be asked names none, and so does one that no longer
/// starts them.
pub fn silent(
    forge: &dyn Forge,
    started: &[String],
    branch: &str,
    runs: &[Run],
    holds: &dyn Fn(&str) -> bool,
) -> Result<Vec<Silent>, Unanswered> {
    let quiet: Vec<&String> = started
        .iter()
        .filter(|name| !runs.iter().any(|run| run.workflow == **name))
        .collect();
    if quiet.is_empty() {
        return Ok(Vec::new());
    }
    let Some(active) = forge.workflows()? else {
        return Ok(Vec::new());
    };
    quiet
        .into_iter()
        .filter(|name| active.contains(name))
        .map(|name| {
            Ok(Silent {
                workflow: name.clone(),
                reference: branch.to_owned(),
                last: forge
                    .last_runs(name, branch)?
                    .into_iter()
                    .find(|(commit, _)| holds(commit)),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::State;
    use super::super::wait::tests::{Scripted, run};
    use super::*;

    fn forge(last: &[(&str, Run)]) -> Scripted {
        let mut forge = Scripted::new(vec![Vec::new()], Vec::new());
        forge.workflows = Some(vec!["ci.yml".to_owned(), "docs.yml".to_owned()]);
        forge.last = last
            .iter()
            .map(|(commit, run)| ((*commit).to_owned(), run.clone()))
            .collect();
        forge
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn a_workflow_without_a_run_is_named_with_what_it_said_last() {
        let forge = forge(&[
            ("later", run("ci.yml", State::Success)),
            ("under", run("ci.yml", State::Failure)),
            ("deeper", run("ci.yml", State::Success)),
        ]);
        let runs = [run("docs.yml", State::Success)];
        let holds = |commit: &str| commit != "later";
        let quiet = silent(
            &forge,
            &names(&["ci.yml", "docs.yml"]),
            "main",
            &runs,
            &holds,
        );
        assert_eq!(
            quiet.expect("the forge answers"),
            [Silent {
                workflow: "ci.yml".to_owned(),
                reference: "main".to_owned(),
                last: Some(("under".to_owned(), run("ci.yml", State::Failure))),
            }]
        );
    }

    #[test]
    fn a_workflow_that_never_ran_is_named_and_one_switched_off_is_not() {
        let started = names(&["ci.yml", "off.yml"]);
        let quiet = silent(&forge(&[]), &started, "main", &[], &|_| true);
        let quiet = quiet.expect("the forge answers");
        assert_eq!(quiet.len(), 1, "{quiet:?}");
        assert_eq!(
            (quiet[0].workflow.as_str(), &quiet[0].last),
            ("ci.yml", &None)
        );
    }

    #[test]
    fn a_forge_that_cannot_be_asked_names_none() {
        let mut forge = forge(&[("under", run("ci.yml", State::Failure))]);
        forge.workflows = None;
        let quiet = silent(&forge, &names(&["ci.yml"]), "main", &[], &|_| true);
        assert_eq!(quiet.expect("the forge answers"), []);
    }

    #[test]
    fn only_a_workflow_file_is_read_for_what_starts_it() {
        assert!(starts_on_push("ci.yml", "on: push\n", "main"));
        assert!(starts_on_push("ci.yaml", "on: push\n", "main"));
        assert!(!starts_on_push("README.md", "on: push\n", "main"));
        assert!(!starts_on_push("nightly.yml", "on: schedule\n", "main"));
    }
}
