//! Worktrees and submodules from the window: work begun on a branch or a task
//! card in a worktree of its own, a worktree removed, and submodules brought
//! to the commits recorded for them.
//!
//! What each means is the core's (ADR 0027). A worktree that is made is opened
//! by the window, which asks for a tab as for any repository; one that goes
//! takes its tab with it here, so the window never draws a repository whose
//! directory is gone.

use std::path::Path;

use furca_core::{Checkout, Error, Repository, Started, SubmoduleMoved, Worktree, WorktreeLosses};
use furca_release::{Rigger, Task};
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use crate::commands::{Store, off_thread};
use crate::refs::naming;
use crate::remote::{Reaching, reaching};
use crate::state::WindowState;
use crate::working::Watched;

/// What beginning work on a name would do, said while it is typed.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Beginning {
    /// The branch is checked out in a worktree already.
    Begun { path: String },
    /// The branch is here, and is checked out as it is.
    Here { path: String },
    /// A remote has it: it is checked out as a local branch that follows
    /// `from`.
    There { path: String, from: String },
    /// A new branch at `from`.
    New { path: String, from: String },
    /// It cannot be begun, and why.
    Refused { reason: String },
}

/// Work begun, and what did not go with it.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct Begun {
    pub started: Started,
    /// Why the task card does not name the branch, when it was to.
    pub unrecorded: Option<String>,
}

/// The open task cards a repository's work can begin from, or why there are
/// none to show: the record is the owner's, and optional.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Tasks {
    Kept { tasks: Vec<Task> },
    Unavailable { reason: String },
}

/// What an update of submodules did - or, when it would leave commits made on
/// no branch behind that the window did not say, where those are: then it did
/// nothing, and the window asks.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct SubmodulesUpdated {
    pub moved: Vec<SubmoduleMoved>,
    pub adrift: Vec<Adrift>,
}

/// A submodule with commits made in it on no branch, which an update leaves
/// with nothing naming them.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
pub struct Adrift {
    pub path: String,
    pub commits: usize,
}

impl Adrift {
    /// Whether `said` has it, with no fewer commits.
    fn said(&self, said: &[Adrift]) -> bool {
        said.iter()
            .any(|said| said.path == self.path && said.commits >= self.commits)
    }
}

/// The main working tree of `repo`, which is where the record knows a
/// project by.
fn main_root(repo: &Repository) -> Option<std::path::PathBuf> {
    repo.linked_to()
        .or_else(|| repo.workdir().map(Path::to_path_buf))
}

/// The open task cards to begin work on in the repository at `path`.
#[tauri::command]
pub async fn tasks(path: String) -> Result<Tasks, String> {
    off_thread(move || {
        let repo = Repository::at(&path).map_err(|e| e.to_string())?;
        let root = main_root(&repo).ok_or("a bare repository has no task cards")?;
        Ok(match Rigger.tasks(&root) {
            Ok(tasks) => Tasks::Kept { tasks },
            Err(reason) => Tasks::Unavailable { reason },
        })
    })
    .await
}

/// What [`start`] would do with the branch `name`, and where.
#[tauri::command]
pub async fn start_look(
    path: String,
    name: String,
    from: Option<String>,
) -> Result<Beginning, String> {
    off_thread(move || {
        let repo = Repository::at(&path).map_err(|e| e.to_string())?;
        Ok(
            look(&repo, name.trim(), from.as_deref()).unwrap_or_else(|error| Beginning::Refused {
                reason: error.to_string(),
            }),
        )
    })
    .await
}

fn look(repo: &Repository, name: &str, from: Option<&str>) -> Result<Beginning, Error> {
    let begun = repo
        .worktrees()?
        .into_iter()
        .find(|tree| tree.branch.as_deref() == Some(name) && !tree.missing);
    if let Some(tree) = begun {
        return Ok(Beginning::Begun { path: tree.path });
    }
    let path = repo.worktree_place(name)?.to_string_lossy().into_owned();
    Ok(match repo.checkout_to_start(name, None)? {
        Checkout::Branch { .. } | Checkout::Detached { .. } => Beginning::Here { path },
        Checkout::New {
            from, follow: true, ..
        } => Beginning::There { path, from },
        Checkout::New { from: trunk, .. } => {
            let from = match from {
                // Asked again with it, so a start that names no commit is
                // refused now as it would be then.
                Some(from) => {
                    repo.checkout_new(name, from)?;
                    from.to_owned()
                }
                None => trunk,
            };
            Beginning::New { path, from }
        }
    })
}

/// Begins work on the branch `name` in a worktree of its own: a new branch
/// starts at `from`, or else at the main one. `task` is the card it is begun
/// for, which is told the branch.
#[tauri::command]
pub async fn start(
    app: AppHandle,
    path: String,
    name: String,
    from: Option<String>,
    task: Option<String>,
) -> Result<Begun, String> {
    naming(&app, path, move |repo| {
        // `from` is for a new branch alone: one that is there starts where it
        // is, whatever the dialog had chosen before the name was typed.
        let name = name.trim();
        let from = match look(repo, name, None)? {
            Beginning::New { .. } => from,
            _ => None,
        };
        let started = repo.git().start(name, from.as_deref(), None)?;
        let unrecorded = task.and_then(|key| {
            let root = main_root(repo)?;
            Rigger.task_on(&key, &root, &started.branch).err()
        });
        Ok(Begun {
            started,
            unrecorded,
        })
    })
    .await
}

/// What removing the worktree at `worktree` would lose: what the window says
/// before it is done.
#[tauri::command]
pub async fn worktree_losses(path: String, worktree: String) -> Result<WorktreeLosses, String> {
    off_thread(move || {
        let repo = Repository::at(&path).map_err(|e| e.to_string())?;
        repo.worktree_named(&worktree)
            .and_then(|tree| repo.worktree_losses(&tree))
            .map_err(|e| e.to_string())
    })
    .await
}

/// Removes the worktree at `worktree`, which the window said loses `losses`,
/// and takes its tab away. One that holds more by now is refused: the answer
/// was given to a smaller question.
#[tauri::command]
pub async fn worktree_remove(
    app: AppHandle,
    store: State<'_, Store>,
    path: String,
    worktree: String,
    losses: WorktreeLosses,
) -> Result<WindowState, String> {
    let gone: Worktree = naming(&app, path, move |repo| {
        let tree = repo.worktree_named(&worktree)?;
        if !tree.missing && furca_release::running(&Repository::at(&tree.path)?) {
            return Err(Error::Worktree(format!(
                "a release is running in {}",
                tree.path
            )));
        }
        let now = repo.worktree_losses(&tree)?;
        if now.more_than(&losses) {
            return Err(Error::Unkept {
                path: tree.path,
                losses: now,
            });
        }
        repo.git().worktree_remove(&tree, true)?;
        Ok(tree)
    })
    .await?;
    Ok(store.change(|state| state.forget(&gone.path))?.0)
}

/// Brings the submodules at `paths` - every one for none - to the commits the
/// repository records for them. `left` is what the window said would be left
/// behind on no branch; when there is more, or nothing was said, nothing moves
/// and the answer is what to ask.
#[tauri::command]
pub async fn submodule_update(
    app: AppHandle,
    path: String,
    paths: Vec<String>,
    left: Vec<Adrift>,
    heard: Channel<Reaching>,
) -> Result<SubmodulesUpdated, String> {
    let at = path.clone();
    let done = reaching(&app, path, false, move |repo| {
        let text = |error: Error| error.to_string();
        let adrift: Vec<Adrift> = repo
            .submodule_states()
            .map_err(text)?
            .into_iter()
            .filter(|state| state.adrift > 0)
            .map(|state| Adrift {
                path: state.submodule.path,
                commits: state.adrift,
            })
            .filter(|adrift| paths.is_empty() || paths.contains(&adrift.path))
            .collect();
        if adrift.iter().any(|now| !now.said(&left)) {
            return Ok(SubmodulesUpdated {
                moved: Vec::new(),
                adrift,
            });
        }
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let moved = repo
            .git()
            .submodule_update(&paths, true, &mut |progress| {
                let _ = heard.send(Reaching {
                    remote: None,
                    progress: progress.clone(),
                });
            })
            .map_err(text)?;
        Ok(SubmodulesUpdated {
            moved,
            adrift: Vec::new(),
        })
    })
    .await;
    // A submodule on another commit is a change of the working copy, and the
    // watcher does not look inside one.
    app.state::<Watched>().read_again(&at);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commits_left_behind_were_said_only_when_there_are_no_more_of_them() {
        let adrift = |path: &str, commits| Adrift {
            path: path.to_owned(),
            commits,
        };
        let said = [adrift("vendor/grid", 2)];
        assert!(adrift("vendor/grid", 2).said(&said));
        assert!(adrift("vendor/grid", 1).said(&said));
        assert!(!adrift("vendor/grid", 3).said(&said), "made since");
        assert!(!adrift("vendor/icons", 1).said(&said), "another one");
        assert!(!adrift("vendor/grid", 1).said(&[]));
    }
}
