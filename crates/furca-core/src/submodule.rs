use serde::Serialize;

use crate::Repository;
use crate::error::{Error, wrap};
use crate::remote::shown;

/// A submodule as [`Repository::submodule_states`] reads it: what it is, and
/// what is in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SubmoduleState {
    #[serde(flatten)]
    #[cfg_attr(feature = "ts", ts(flatten))]
    pub submodule: Submodule,
    /// The branch checked out in it; `None` when its `HEAD` is on a commit,
    /// which is how an update leaves it, or when nothing is checked out.
    pub branch: Option<String>,
    /// Commits it has checked out that the recorded commit does not have;
    /// `None` when nothing is checked out, or the recorded commit has not
    /// been fetched into it yet.
    pub ahead: Option<usize>,
    /// Commits the recorded one has that what is checked out does not.
    pub behind: Option<usize>,
    /// Paths in it that are not committed there: changed, staged, untracked.
    pub changes: usize,
    /// Commits made in it on no branch, which nothing names once an update
    /// has checked out the recorded commit.
    pub adrift: usize,
}

/// A submodule an update moved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SubmoduleMoved {
    /// Where it lives in the working tree, with `/` separators.
    pub path: String,
    /// The commit it was on; `None` when it was not checked out.
    pub from: Option<String>,
    /// The commit it is on now.
    pub to: String,
}

/// A submodule the repository declares in `.gitmodules`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Submodule {
    /// Its name in `.gitmodules`, which is often but not always its path.
    pub name: String,
    /// Where it lives in the working tree, with `/` separators.
    pub path: String,
    /// Where it is cloned from, with any password left out.
    pub url: Option<String>,
    /// The commit the repository records for it in the index: what a
    /// `git submodule update` would check out.
    pub recorded: Option<String>,
    /// The commit checked out in it; `None` when it is not checked out.
    pub checked_out: Option<String>,
}

impl Repository {
    /// The submodules, in the order `.gitmodules` lists them; none when the
    /// repository has no `.gitmodules`.
    ///
    /// A submodule whose path or address cannot be read is listed with what
    /// can be: one damaged entry is not a reason to hide the others.
    pub fn submodules(&self) -> Result<Vec<Submodule>, Error> {
        let Some(modules) = self.inner.submodules().map_err(wrap(Error::Submodules))? else {
            return Ok(Vec::new());
        };
        let mut list = Vec::new();
        for module in modules {
            let path = module
                .path()
                .map(|path| path.to_string())
                .unwrap_or_default();
            // The submodule's repository outlives its checkout: after a
            // `deinit` it still sits in `.git/modules` with a HEAD of its
            // own, so HEAD alone would call an empty directory checked out.
            // And its own HEAD is asked, not `Submodule::head_id`, which is
            // what the commit checked out here records for it.
            let checked_out = match module.state() {
                Ok(state) if state.worktree_checkout => module
                    .open()
                    .ok()
                    .flatten()
                    .and_then(|inside| inside.head_id().ok().map(|id| id.to_string())),
                _ => None,
            };
            list.push(Submodule {
                name: module.name().to_string(),
                url: module.url().ok().map(|url| shown(&url)),
                recorded: module.index_id().ok().flatten().map(|id| id.to_string()),
                checked_out,
                path,
            });
        }
        Ok(list)
    }

    /// The submodules with what is in each of them: each one checked out is
    /// opened and its working tree read, which the bare list does not do.
    pub fn submodule_states(&self) -> Result<Vec<SubmoduleState>, Error> {
        let root = self.workdir().map(std::path::Path::to_path_buf);
        self.submodules()?
            .into_iter()
            .map(|submodule| {
                let mut state = SubmoduleState {
                    branch: None,
                    ahead: None,
                    behind: None,
                    changes: 0,
                    adrift: 0,
                    submodule,
                };
                let (Some(root), Some(at)) = (&root, &state.submodule.checked_out) else {
                    return Ok(state);
                };
                let inside = Repository::at(root.join(&state.submodule.path))?;
                let recorded = state.submodule.recorded.as_deref();
                state.branch = inside.head()?.branch;
                let (changed, untracked) = inside.uncommitted()?;
                state.changes = changed + untracked;
                if let Some(recorded) = recorded.and_then(|id| inside.resolve(id).ok()) {
                    let at = inside.resolve(at)?;
                    state.ahead = Some(inside.count(vec![at], vec![recorded])?);
                    state.behind = Some(inside.count(vec![recorded], vec![at])?);
                }
                if state.branch.is_none() {
                    state.adrift = inside.only_at(at, recorded)?;
                }
                Ok(state)
            })
            .collect()
    }
}
