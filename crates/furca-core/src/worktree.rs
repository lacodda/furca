//! Working trees: what differs in this one, and the others the repository
//! has - where they are, what is checked out in each, and what removing one
//! would lose. Making and removing one is a run of the system `git`
//! ([`Git::worktree_add`](crate::Git::worktree_add), ADR 0027).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::branch::Checkout;
use crate::error::{Error, wrap};
use crate::{Remotes, Repository};

impl Repository {
    /// Every tracked path whose content differs from `HEAD`, staged or not,
    /// relative to the root with `/` separators and sorted. Untracked files
    /// are left out: they are not part of any commit until someone adds
    /// them.
    ///
    /// A file whose timestamps changed while its content did not is not a
    /// change: the content is compared, as `git status` does.
    pub fn changed_paths(&self) -> Result<Vec<String>, Error> {
        let iter = self
            .inner
            .status(gix::progress::Discard)
            .map_err(wrap(Error::Status))?
            .untracked_files(gix::status::UntrackedFiles::None)
            .index_worktree_rewrites(None)
            .index_worktree_submodules(gix::status::Submodule::AsConfigured { check_dirty: true })
            .into_iter(Vec::new())
            .map_err(wrap(Error::Status))?;
        let mut paths = BTreeSet::new();
        for item in iter {
            let item = item.map_err(wrap(Error::Status))?;
            paths.insert(item.location().to_string());
        }
        Ok(paths.into_iter().collect())
    }
}

/// A working tree of a repository: the main one, or one linked to it with
/// `git worktree add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Worktree {
    /// Its root, as this system writes a path.
    pub path: String,
    /// The branch checked out in it; `None` when its `HEAD` is detached.
    pub branch: Option<String>,
    /// The commit its `HEAD` is on; `None` before the first one.
    pub commit: Option<String>,
    /// The repository's own working tree, which the linked ones hang on: it
    /// cannot be removed.
    pub main: bool,
    /// The one this repository was opened in.
    pub current: bool,
    /// Why it is locked - not to be removed or forgotten, as one on a drive
    /// that is not always there - and an empty string when no reason was
    /// given; `None` when it is not.
    pub locked: Option<String>,
    /// Its directory is gone, and git still has it on its list.
    pub missing: bool,
}

/// What removing a worktree would take with it that is nowhere else.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WorktreeLosses {
    /// Paths in it that are not committed: changed, staged or untracked. What
    /// git ignores there is not counted, and goes as well.
    pub changes: usize,
    /// Commits made on no branch in it, which nothing else names.
    pub commits: usize,
    /// Submodules checked out in it: a linked worktree has their whole
    /// repositories to itself, and a commit not pushed from one goes with it.
    pub submodules: usize,
}

impl WorktreeLosses {
    /// Whether removing it loses nothing.
    pub fn none(&self) -> bool {
        *self == Self::default()
    }

    /// Whether it loses anything `said` did not say: an answer given to
    /// `said` is then an answer to another question.
    pub fn more_than(&self, said: &Self) -> bool {
        self.changes > said.changes
            || self.commits > said.commits
            || self.submodules > said.submodules
    }
}

/// Work begun with [`Git::start`](crate::Git::start): a branch checked out in
/// a worktree of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Started {
    pub branch: String,
    /// Where it is checked out: the worktree made for it, or the one that had
    /// it already.
    pub worktree: Worktree,
    /// What the branch was made from; `None` when it was there before.
    pub from: Option<String>,
    /// The worktree was made now.
    pub made: bool,
}

impl Repository {
    /// The working trees, the main one first and the linked ones by path;
    /// the same list whichever of them this repository was opened in. A bare
    /// repository has no main one.
    pub fn worktrees(&self) -> Result<Vec<Worktree>, Error> {
        let own = real(self.git_dir());
        let common = real(self.inner.common_dir());
        let mut list = Vec::new();
        let main = if own == common {
            self.workdir().map(Path::to_path_buf)
        } else {
            self.inner
                .main_repo()
                .map_err(wrap(Error::Worktrees))?
                .workdir()
                .map(Path::to_path_buf)
        };
        if let Some(root) = main {
            let (branch, commit) = self.head_in(self.inner.common_dir())?;
            list.push(Worktree {
                path: shown(&real(&root)),
                branch,
                commit,
                main: true,
                current: own == common,
                locked: None,
                missing: false,
            });
        }
        let mut linked = Vec::new();
        for proxy in self.inner.worktrees().map_err(wrap(Error::Worktrees))? {
            // One whose record cannot be read names no place to show or to
            // remove: `git worktree prune` is what clears it.
            let Ok(root) = proxy.base() else {
                continue;
            };
            let (branch, commit) = self.head_in(proxy.git_dir())?;
            linked.push(Worktree {
                missing: !root.is_dir(),
                path: shown(&real(&root)),
                branch,
                commit,
                main: false,
                current: real(proxy.git_dir()) == own,
                locked: proxy.lock_reason().map(|reason| reason.to_string()),
            });
        }
        linked.sort_by(|a, b| a.path.cmp(&b.path));
        list.append(&mut linked);
        Ok(list)
    }

    /// The root of the main working tree when this repository was opened in a
    /// linked one; `None` in the main one, and in one linked to a bare
    /// repository.
    pub fn linked_to(&self) -> Option<PathBuf> {
        if real(self.git_dir()) == real(self.inner.common_dir()) {
            return None;
        }
        let main = self.inner.main_repo().ok()?;
        main.workdir().map(|root| PathBuf::from(shown(&real(root))))
    }

    /// The worktree `name` means: by its path, by the branch checked out in
    /// it, or by its directory's name when only one has it.
    pub fn worktree_named(&self, name: &str) -> Result<Worktree, Error> {
        let list = self.worktrees()?;
        let asked = std::path::absolute(name)
            .map(|path| shown(&real(&path)))
            .ok();
        let by_path = list.iter().find(|tree| asked.as_ref() == Some(&tree.path));
        let by_branch = || {
            list.iter()
                .find(|tree| tree.branch.as_deref() == Some(name))
        };
        if let Some(found) = by_path.or_else(by_branch) {
            return Ok(found.clone());
        }
        let mut called = list.iter().filter(|tree| {
            Path::new(&tree.path)
                .file_name()
                .is_some_and(|last| last.to_string_lossy() == name)
        });
        match (called.next(), called.next()) {
            (Some(found), None) => Ok(found.clone()),
            (Some(_), Some(_)) => Err(Error::Worktree(format!(
                "more than one worktree is in a directory called {name}: name it by its path or its branch"
            ))),
            (None, _) => Err(Error::Worktree(format!(
                "there is no worktree {name} here: one is named by its path, its branch or its directory"
            ))),
        }
    }

    /// Where furca puts a worktree for `branch` unless told otherwise: in one
    /// directory beside the main working tree that holds them all -
    /// `app.worktrees/feature-login` for `feature/login` of `app`.
    pub fn worktree_place(&self, branch: &str) -> Result<PathBuf, Error> {
        let name: String = branch
            .chars()
            .map(|c| match c {
                '/' | '\\' | '<' | '>' | '"' | '|' | ':' | '?' | '*' => '-',
                c => c,
            })
            .collect();
        Ok(self.worktrees_home()?.join(name))
    }

    /// The directory [`Repository::worktree_place`] puts worktrees in.
    pub(crate) fn worktrees_home(&self) -> Result<PathBuf, Error> {
        let main = if real(self.git_dir()) == real(self.inner.common_dir()) {
            self.workdir().map(real)
        } else {
            self.linked_to()
        }
        // A bare repository has no working tree to be beside, and is a
        // directory itself: `app.git`.
        .unwrap_or_else(|| real(self.inner.common_dir()));
        let main = PathBuf::from(shown(&main));
        match (main.parent(), main.file_name()) {
            (Some(beside), Some(name)) => {
                let name = name.to_string_lossy();
                let name = name.strip_suffix(".git").unwrap_or(&name);
                Ok(beside.join(format!("{name}.worktrees")))
            }
            _ => Err(Error::Worktree(format!(
                "{} has no directory beside it: say where the worktree goes",
                main.display()
            ))),
        }
    }

    /// What removing `worktree` would lose.
    pub fn worktree_losses(&self, worktree: &Worktree) -> Result<WorktreeLosses, Error> {
        let mut losses = WorktreeLosses::default();
        if worktree.branch.is_none()
            && let Some(commit) = &worktree.commit
        {
            losses.commits = self.only_at(commit, None)?;
        }
        if !worktree.missing {
            let there = Repository::at(&worktree.path)?;
            let (changed, untracked) = there.uncommitted()?;
            losses.changes = changed + untracked;
            losses.submodules = there
                .submodules()?
                .iter()
                .filter(|module| module.checked_out.is_some())
                .count();
        }
        Ok(losses)
    }

    /// The branch new work starts from: the one the remote calls its own
    /// default, or else `main` or `master` - as the local branch when that
    /// has everything the remote's has, and as the remote's otherwise, so
    /// work does not begin behind what the last fetch brought. `HEAD` when
    /// there is no such branch.
    pub fn trunk(&self) -> Result<String, Error> {
        let remote = match self.upstream()? {
            Some(upstream) => Some(upstream.remote),
            None => self
                .fetch_remotes(&Remotes::Default)
                .ok()
                .and_then(|remotes| remotes.into_iter().next()),
        };
        let default = remote.as_deref().and_then(|remote| self.default_on(remote));
        for name in default.as_deref().into_iter().chain(["main", "master"]) {
            let here = self.has_ref(&format!("refs/heads/{name}"))?;
            let there = match &remote {
                Some(remote) if self.has_ref(&format!("refs/remotes/{remote}/{name}"))? => {
                    Some(format!("{remote}/{name}"))
                }
                _ => None,
            };
            match there {
                Some(there)
                    if !here
                        || !self.is_ancestor(
                            &format!("refs/remotes/{there}"),
                            &format!("refs/heads/{name}"),
                        )? =>
                {
                    return Ok(there);
                }
                _ if here => return Ok(name.to_owned()),
                _ => {}
            }
        }
        Ok("HEAD".to_owned())
    }

    /// The branch `refs/remotes/<remote>/HEAD` names, without the remote's
    /// name; `None` when a clone did not set it.
    fn default_on(&self, remote: &str) -> Option<String> {
        let head = self
            .inner
            .try_find_reference(format!("refs/remotes/{remote}/HEAD").as_str())
            .ok()??;
        match head.target() {
            gix::refs::TargetRef::Symbolic(name) => name
                .as_bstr()
                .to_string()
                .strip_prefix(&format!("refs/remotes/{remote}/"))
                .map(ToOwned::to_owned),
            gix::refs::TargetRef::Object(_) => None,
        }
    }

    /// What beginning work on the branch `name` checks out: the local branch;
    /// or the one a remote has under that name, as a local branch that
    /// follows it; or a new branch, made at `from` or else at
    /// [`Repository::trunk`]. A `from` for a branch that is there already is
    /// refused: it would say nothing.
    pub fn checkout_to_start(&self, name: &str, from: Option<&str>) -> Result<Checkout, Error> {
        if gix::refs::FullName::try_from(format!("refs/heads/{name}")).is_err() {
            return Err(Error::Ref(format!("{name} cannot be the name of a branch")));
        }
        let here = self.has_ref(&format!("refs/heads/{name}"))?;
        let mut there = Vec::new();
        if !here {
            for remote in self.remote_names() {
                if self.has_ref(&format!("refs/remotes/{remote}/{name}"))? {
                    there.push(format!("{remote}/{name}"));
                }
            }
        }
        if let Some(from) = from
            && (here || !there.is_empty())
        {
            return Err(Error::Ref(format!(
                "there is a branch {name} already: it starts where it is, not from {from}"
            )));
        }
        if here {
            return Ok(Checkout::Branch {
                branch: name.to_owned(),
            });
        }
        match there.as_slice() {
            [] => {
                let from = match from {
                    Some(from) => from.to_owned(),
                    None => self.trunk()?,
                };
                self.checkout_new(name, &from)
            }
            [only] => Ok(Checkout::New {
                branch: name.to_owned(),
                from: only.clone(),
                follow: true,
            }),
            several => Err(Error::Ref(format!(
                "more than one remote has a branch {name} - {}: check out the one you mean first",
                several.join(", ")
            ))),
        }
    }

    /// The branch and the commit the `HEAD` in the git directory `dir` says,
    /// read from its file: opening a repository for each worktree would read
    /// its configuration again for two lines of text.
    fn head_in(&self, dir: &Path) -> Result<(Option<String>, Option<String>), Error> {
        let Ok(text) = std::fs::read_to_string(dir.join("HEAD")) else {
            return Ok((None, None));
        };
        let text = text.trim();
        match text.strip_prefix("ref:").map(str::trim) {
            Some(name) => Ok((
                name.strip_prefix("refs/heads/").map(ToOwned::to_owned),
                self.ref_target(name)?,
            )),
            None => Ok((None, (!text.is_empty()).then(|| text.to_owned()))),
        }
    }
}

/// A path as the file system knows it, to compare with another; as it was
/// given when there is nothing there.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// A path as this system writes one: git records `C:/work/app`, which names
/// the same place and looks like another. Without the `\\?\` a resolved path
/// starts with on Windows, where it is a plain drive path.
pub(crate) fn shown(path: &Path) -> String {
    let path: PathBuf = path.components().collect();
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(plain) if plain.as_bytes().get(1) == Some(&b':') => plain.to_owned(),
        _ => text.into_owned(),
    }
}
