//! The commands over working trees: `worktree`, `start`, which begins work on
//! a branch or a task card in a worktree of its own, and `submodule`. What a
//! start checks out, where a worktree goes and what removing one loses are the
//! core's to say (ADR 0027).

use std::path::{Path, PathBuf};

use furca_core::{Checkout, Repository, Started, SubmoduleMoved, SubmoduleState, Worktree};
use furca_release::{Rigger, Task};
use serde::Serialize;

use crate::reach::Ticker;
use crate::{Answer, Common, SubmoduleCommand, WorktreeCommand, emit, open, say, short};

pub(crate) fn worktree(
    command: Option<WorktreeCommand>,
    common: &Common,
) -> Result<Answer, String> {
    let Some(command) = command else {
        let list = open(&common.repo)?.worktrees().map_err(|e| e.to_string())?;
        return emit(common.json, list.as_slice(), worktrees_text);
    };
    match command {
        WorktreeCommand::Add {
            common,
            branch,
            path,
            from,
            detach,
        } => {
            let repo = open(&common.repo)?;
            // `--detach` takes a revision where a branch is named otherwise,
            // and either may be followed by a path.
            let (what, named) = match &detach {
                Some(revision) => (
                    repo.checkout_detached(revision)
                        .map_err(|e| e.to_string())?,
                    revision.as_str(),
                ),
                None => {
                    let name = branch
                        .as_deref()
                        .ok_or("name the branch to check out, or --detach a commit")?;
                    (branch_for(&repo, name, from.as_deref())?, name)
                }
            };
            let path = match path.or(detach.as_ref().and(branch.as_ref()).map(PathBuf::from)) {
                Some(path) => path,
                None => repo.worktree_place(named).map_err(|e| e.to_string())?,
            };
            let made = repo
                .git()
                .worktree_add(path, &what)
                .map_err(|e| e.to_string())?;
            emit(common.json, &made, |tree| {
                format!("Checked out {} in {}.", holds(tree), tree.path)
            })
        }
        WorktreeCommand::Remove {
            common,
            name,
            force,
        } => {
            let repo = open(&common.repo)?;
            let tree = repo.worktree_named(&name).map_err(|e| e.to_string())?;
            repo.git()
                .worktree_remove(&tree, force)
                .map_err(|e| e.to_string())?;
            emit(common.json, &tree, |tree| match &tree.branch {
                Some(branch) => format!("Removed {}. The branch {branch} stays.", tree.path),
                None => format!("Removed {}.", tree.path),
            })
        }
    }
}

/// What `worktree add` checks out for `name`. A branch that is neither here
/// nor on a remote is made only when it is said from what: a name mistyped is
/// not a new branch.
fn branch_for(repo: &Repository, name: &str, from: Option<&str>) -> Result<Checkout, String> {
    let what = repo
        .checkout_to_start(name, from)
        .map_err(|e| e.to_string())?;
    match &what {
        Checkout::New {
            from: start,
            follow: false,
            ..
        } if from.is_none() => Err(format!(
            "there is no branch {name} here or on a remote: --from {start} makes it"
        )),
        _ => Ok(what),
    }
}

/// What `start` did, for `--json`.
#[derive(Serialize)]
struct Begun {
    #[serde(flatten)]
    started: Started,
    /// The task card it was begun for; `null` when a branch was named.
    task: Option<Task>,
}

pub(crate) fn start(
    common: &Common,
    name: Option<&str>,
    from: Option<&str>,
    path: Option<&Path>,
) -> Result<Answer, String> {
    let repo = open(&common.repo)?;
    let root = repo
        .linked_to()
        .or_else(|| repo.workdir().map(Path::to_path_buf));
    let Some(name) = name else {
        let root = root.ok_or("a bare repository has no task cards: name a branch to start on")?;
        let tasks = Rigger
            .tasks(&root)
            .map_err(|why| format!("{why}: name a branch to start on"))?;
        return emit(common.json, tasks.as_slice(), tasks_text);
    };
    // A branch that is here is that branch, whatever a card is called.
    let is_branch = repo
        .refs()
        .map_err(|e| e.to_string())?
        .branches
        .iter()
        .any(|branch| branch.name == name);
    let task = match &root {
        Some(root) if !is_branch => Rigger.task(name, root),
        _ => None,
    };
    let branch = match &task {
        Some(task) => task.branch.as_ref().unwrap_or(&task.proposed),
        None => name,
    };
    let started = repo
        .git()
        .start(branch, from, path)
        .map_err(|e| e.to_string())?;
    if let (Some(task), Some(root)) = (&task, &root)
        && task.branch.is_none()
        && let Err(why) = Rigger.task_on(&task.key, root, &started.branch)
    {
        say(
            "task",
            &format!("{} does not name the branch: {why}", task.key),
        );
    }
    emit(common.json, &Begun { started, task }, begun_text)
}

pub(crate) fn submodule(
    command: Option<SubmoduleCommand>,
    common: &Common,
) -> Result<Answer, String> {
    let Some(SubmoduleCommand::Update {
        common,
        paths,
        force,
    }) = command
    else {
        let states = open(&common.repo)?
            .submodule_states()
            .map_err(|e| e.to_string())?;
        return emit(common.json, states.as_slice(), submodules_text);
    };
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let mut ticker = Ticker::new("submodule");
    let moved = open(&common.repo)?
        .git()
        .submodule_update(&paths, force, &mut |progress| ticker.hear("", progress));
    ticker.clear();
    emit(
        common.json,
        moved.map_err(|e| e.to_string())?.as_slice(),
        moved_text,
    )
}

/// What a worktree has checked out: its branch, or the commit it is on.
fn holds(tree: &Worktree) -> String {
    match (&tree.branch, &tree.commit) {
        (Some(branch), _) => branch.clone(),
        (None, Some(commit)) => format!("{}, on no branch", short(commit)),
        (None, None) => "nothing".to_owned(),
    }
}

fn worktrees_text(list: &[Worktree]) -> String {
    list.iter()
        .map(|tree| {
            let mark = if tree.current { '*' } else { ' ' };
            let at = tree.commit.as_deref().map_or("no commit", short);
            let branch = tree.branch.as_deref().unwrap_or("(no branch)");
            let mut line = format!("{mark} {at:<7} {branch}  {}", tree.path);
            if tree.main {
                line.push_str("  main worktree");
            }
            if tree.missing {
                line.push_str("  its directory is gone");
            }
            match tree.locked.as_deref() {
                None => {}
                Some("") => line.push_str("  locked"),
                Some(reason) => line.push_str(&format!("  locked: {reason}")),
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn begun_text(begun: &Begun) -> String {
    let Started {
        branch,
        worktree,
        from,
        made,
    } = &begun.started;
    let what = match &begun.task {
        Some(task) => format!("{} on {branch}", task.key),
        None => branch.clone(),
    };
    match (made, from) {
        (false, _) => format!("{what} is begun already, in {}.", worktree.path),
        (true, Some(from)) => format!("Started {what} from {from}, in {}.", worktree.path),
        (true, None) => format!("Started {what} in {}.", worktree.path),
    }
}

fn tasks_text(tasks: &[Task]) -> String {
    if tasks.is_empty() {
        return "No open task cards: name a branch to start on".to_owned();
    }
    tasks
        .iter()
        .map(|task| {
            let branch = match &task.branch {
                Some(branch) => format!("on {branch}"),
                None => format!("would be {}", task.proposed),
            };
            format!("{}  {}  {}  {branch}", task.key, task.status, task.title)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn submodules_text(states: &[SubmoduleState]) -> String {
    if states.is_empty() {
        return "No submodules".to_owned();
    }
    states
        .iter()
        .map(|state| format!("{}  {}", state.submodule.path, standing(state)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Where a submodule is against the commit recorded for it, in words.
fn standing(state: &SubmoduleState) -> String {
    let recorded = state.submodule.recorded.as_deref().map_or("nothing", short);
    let Some(at) = state.submodule.checked_out.as_deref().map(short) else {
        return format!("not checked out, {recorded} recorded");
    };
    let mut out = match &state.branch {
        Some(branch) => format!("{branch} at {at}"),
        None => at.to_owned(),
    };
    if state.submodule.checked_out != state.submodule.recorded {
        out.push_str(&format!(", {recorded} recorded"));
        out.push_str(&match (state.ahead, state.behind) {
            (Some(ahead), Some(0)) => format!(" (ahead {ahead})"),
            (Some(0), Some(behind)) => format!(" (behind {behind})"),
            (Some(ahead), Some(behind)) => format!(" (ahead {ahead}, behind {behind})"),
            _ => " (not fetched yet)".to_owned(),
        });
    }
    match state.changes {
        0 => {}
        1 => out.push_str(", 1 change"),
        changes => out.push_str(&format!(", {changes} changes")),
    }
    out
}

fn moved_text(moved: &[SubmoduleMoved]) -> String {
    if moved.is_empty() {
        return "Every submodule is at the commit recorded for it".to_owned();
    }
    moved
        .iter()
        .map(|moved| match &moved.from {
            Some(from) => format!("{}  {} -> {}", moved.path, short(from), short(&moved.to)),
            None => format!("{}  checked out at {}", moved.path, short(&moved.to)),
        })
        .collect::<Vec<_>>()
        .join("\n")
}
