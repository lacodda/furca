//! Worktrees and submodules: making one, taking one away, beginning work on a
//! branch in a worktree of its own, and bringing submodules to the commits the
//! repository records (ADR 0027).
//!
//! git keeps the list of worktrees, and furca has it make and forget them. The
//! directory of one that goes furca takes away itself. Git for Windows walks
//! through a junction while it deletes a worktree, and empties whatever
//! directory the junction points at - which a `node_modules` is full of; and a
//! file some program holds open stops it half done. So the directory is moved
//! aside first, which fails at once and changes nothing while something is
//! using it; git forgets a worktree that is not there; and the directory is
//! deleted by the standard library, which takes a link away and never follows
//! one.

use std::path::{Path, PathBuf};

use super::{Git, Hear};
use crate::Repository;
use crate::branch::Checkout;
use crate::error::Error;
use crate::submodule::SubmoduleMoved;
use crate::worktree::{Started, Worktree, shown};

impl Git<'_> {
    /// Makes a worktree at `path` - relative to where the process runs - with
    /// `what` checked out in it. A branch checked out in another worktree is
    /// refused by git, as is a directory that holds anything.
    pub fn worktree_add(&self, path: impl AsRef<Path>, what: &Checkout) -> Result<Worktree, Error> {
        let path = std::path::absolute(path.as_ref()).map_err(|source| Error::Write {
            path: path.as_ref().display().to_string(),
            source,
        })?;
        let at = shown(&path);
        match what {
            Checkout::Branch { branch } => self.run(&["worktree", "add", "--", &at, branch])?,
            Checkout::New {
                branch,
                from,
                follow,
            } => {
                let start = super::refs::start_point(from, *follow);
                let track = if *follow { "--track" } else { "--no-track" };
                self.run(&["worktree", "add", "-b", branch, track, "--", &at, &start])?
            }
            Checkout::Detached { commit } => {
                self.run(&["worktree", "add", "--detach", "--", &at, commit])?
            }
        };
        self.repo.worktree_named(&at)
    }

    /// Removes `worktree`: its directory, with everything in it, and git's
    /// record of it. The branch checked out in it stays. Unless `force`, one
    /// that holds what is nowhere else - changes, commits on no branch,
    /// submodules - is refused with [`Error::Unkept`], saying what. The main
    /// worktree, the one this repository was opened in, and a locked one are
    /// refused either way.
    ///
    /// All of it goes or none: a directory something is working in is left
    /// whole, with [`Error::InUse`].
    pub fn worktree_remove(&self, worktree: &Worktree, force: bool) -> Result<(), Error> {
        let path = Path::new(&worktree.path);
        if worktree.main {
            return Err(Error::Worktree(format!(
                "{} is the repository itself, not a worktree linked to it",
                worktree.path
            )));
        }
        if worktree.current {
            return Err(Error::Worktree(format!(
                "{} is the worktree this was asked in: remove it from another one",
                worktree.path
            )));
        }
        if let Some(reason) = &worktree.locked {
            return Err(Error::Worktree(format!(
                "{} is locked{}: `git worktree unlock` first",
                worktree.path,
                if reason.is_empty() {
                    String::new()
                } else {
                    format!(", {reason}")
                }
            )));
        }
        if !force {
            let losses = self.repo.worktree_losses(worktree)?;
            if !losses.none() {
                return Err(Error::Unkept {
                    path: worktree.path.clone(),
                    losses,
                });
            }
        }

        let forget = ["worktree", "remove", "--force", "--", &worktree.path];
        if worktree.missing {
            return self.run(&forget).map(drop);
        }
        let aside = aside(path);
        std::fs::rename(path, &aside).map_err(|source| Error::InUse {
            path: worktree.path.clone(),
            source,
        })?;
        if let Err(error) = self.run(&forget) {
            // git would not forget it: it is put back as it was.
            let _ = std::fs::rename(&aside, path);
            return Err(error);
        }
        std::fs::remove_dir_all(&aside).map_err(|source| Error::Write {
            path: shown(&aside),
            source,
        })?;
        // The directory furca made to hold worktrees goes with the last one;
        // one that holds anything stays, which is what `remove_dir` does.
        if let (Some(home), Ok(furcas)) = (path.parent(), self.repo.worktrees_home())
            && home == furcas
        {
            let _ = std::fs::remove_dir(home);
        }
        Ok(())
    }

    /// Begins work on the branch `name` in a worktree of its own: the branch
    /// as [`Repository::checkout_to_start`] finds or makes it, checked out at
    /// `path` or else at [`Repository::worktree_place`]. A branch checked out
    /// in a worktree already is begun: that worktree is the answer, and
    /// nothing changes.
    pub fn start(
        &self,
        name: &str,
        from: Option<&str>,
        path: Option<&Path>,
    ) -> Result<Started, Error> {
        let already = self
            .repo
            .worktrees()?
            .into_iter()
            .find(|tree| tree.branch.as_deref() == Some(name) && !tree.missing);
        if let Some(worktree) = already {
            return Ok(Started {
                branch: name.to_owned(),
                worktree,
                from: None,
                made: false,
            });
        }
        let what = self.repo.checkout_to_start(name, from)?;
        let place = match path {
            Some(path) => path.to_path_buf(),
            None => self.repo.worktree_place(name)?,
        };
        let worktree = self.worktree_add(place, &what)?;
        Ok(Started {
            branch: name.to_owned(),
            worktree,
            from: match what {
                Checkout::New { from, .. } => Some(from),
                Checkout::Branch { .. } | Checkout::Detached { .. } => None,
            },
            made: true,
        })
    }

    /// Checks out in each submodule at `paths` - every one for none - the
    /// commit the repository records for it, cloning the ones that are not
    /// here yet, and the submodules inside them too; and tells `hear` how far
    /// it has got. `submodule.<name>.update` applies, as in a terminal.
    ///
    /// Changes in a submodule stay where they do not meet what is checked
    /// out, and stop git where they do. Commits made in one on no branch
    /// would be left with nothing naming them: unless `force`, that is
    /// refused with [`Error::Adrift`].
    pub fn submodule_update(
        &self,
        paths: &[&str],
        force: bool,
        hear: Hear<'_>,
    ) -> Result<Vec<SubmoduleMoved>, Error> {
        let before = self.repo.submodules()?;
        if let Some(unknown) = paths
            .iter()
            .find(|path| !before.iter().any(|module| module.path == **path))
        {
            return Err(Error::Worktree(format!(
                "there is no submodule at {unknown} here"
            )));
        }
        if before.is_empty() {
            return Ok(Vec::new());
        }
        if !force {
            let adrift = self.repo.submodule_states()?.into_iter().find(|state| {
                state.adrift > 0
                    && (paths.is_empty() || paths.contains(&state.submodule.path.as_str()))
            });
            if let Some(state) = adrift {
                return Err(Error::Adrift {
                    path: state.submodule.path,
                    commits: state.adrift,
                });
            }
        }
        let mut args = vec![
            "submodule",
            "update",
            "--init",
            "--recursive",
            "--progress",
            "--",
        ];
        args.extend_from_slice(paths);
        self.reach(&args, Some(hear))?;
        // Read through a handle of its own: where a submodule is cloned from
        // is configuration, which this update may have written.
        let after = Repository::at(self.dir())?.submodules()?;
        Ok(after
            .into_iter()
            .filter_map(|module| {
                let from = before
                    .iter()
                    .find(|was| was.path == module.path)
                    .and_then(|was| was.checked_out.clone());
                let to = module.checked_out?;
                (from.as_deref() != Some(to.as_str())).then_some(SubmoduleMoved {
                    path: module.path,
                    from,
                    to,
                })
            })
            .collect())
    }
}

/// Where a directory being removed waits: beside where it was, so the move is
/// one rename, under a name nothing else has.
fn aside(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let called =
        |n: u32| path.with_file_name(format!(".{name}.removing-{}-{n}", std::process::id()));
    (0..)
        .map(called)
        .find(|aside| !aside.exists())
        .unwrap_or_else(|| called(0))
}
