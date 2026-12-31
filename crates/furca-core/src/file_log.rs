use serde::Serialize;

use crate::Repository;
use crate::diff::{Content, FileChange, FileMode, FileStatus, Side};
use crate::error::{Error, Source, wrap};
use crate::log::Commit;

/// The commits that changed one file, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FileLog {
    pub commits: Vec<FileRevision>,
    /// Whether the walk stopped at the limit with more history behind it.
    pub truncated: bool,
}

/// A commit that changed the file, and what it did to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FileRevision {
    pub commit: Commit,
    /// The file's change in this commit, as [`Repository::changes`] lists
    /// one: its path there - for a deletion, the path it had - which is what
    /// [`Repository::file_at`] and [`Repository::blame`] read it by, how it
    /// changed, where a move took it from, what each side holds and the
    /// lines. [`Repository::diff`] reads its lines whole.
    pub change: FileChange,
}

/// An entry of a tree: the object and what kind of entry it is.
type Entry = Option<(gix::ObjectId, FileMode)>;

impl Repository {
    /// The commits that changed the file at `path`, from the commit
    /// `revision` names down its first parents, newest first, at most
    /// `limit` of them.
    ///
    /// `revision` is anything git understands - `HEAD`, a branch, a tag, an
    /// id, `abc123^` for the history before a change. A repository without
    /// commits has no history, and `HEAD` there is an empty log rather than
    /// an error; any other revision that names no commit is an error.
    ///
    /// A merge counts when it changed the file against the line it was
    /// merged into. A rename is followed, as `git log --follow` does: past
    /// the commit that moved the file, its history goes on under the old
    /// path. A path that is not there now still has a history if it was
    /// there once.
    pub fn file_log(&self, revision: &str, path: &str, limit: usize) -> Result<FileLog, Error> {
        let start = if revision == "HEAD" {
            let head = self.inner.head().map_err(wrap(Error::Head))?;
            match head.id() {
                Some(id) => id.detach(),
                None => {
                    return Ok(FileLog {
                        commits: Vec::new(),
                        truncated: false,
                    });
                }
            }
        } else {
            self.resolve(revision)?
        };
        let mut cache = self
            .inner
            .diff_resource_cache_for_tree_diff()
            .map_err(|e| Error::Diff {
                path: path.to_owned(),
                source: e.into(),
            })?;
        let mut id = start;
        let mut path = path.to_owned();
        let mut current = self.entry_at(id, &path)?;
        let mut commits = Vec::new();
        loop {
            let parent = self.first_parent(id)?;
            let mut previous = match parent {
                Some(parent) => self.entry_at(parent, &path)?,
                None => None,
            };
            if current != previous {
                if commits.len() == limit {
                    return Ok(FileLog {
                        commits,
                        truncated: true,
                    });
                }
                let moved_from = match (parent, &previous, &current) {
                    (Some(parent), None, Some(_)) => self.renamed_from(parent, id, &path)?,
                    _ => None,
                };
                let before = match (parent, &moved_from) {
                    (Some(parent), Some(from)) => self.entry_at(parent, from)?,
                    _ => previous,
                };
                let status = match (&before, &current, &moved_from) {
                    (_, _, Some(_)) => FileStatus::Renamed,
                    (None, _, None) => FileStatus::Added,
                    (_, None, None) => FileStatus::Deleted,
                    _ => FileStatus::Modified,
                };
                let mut change = FileChange {
                    path: path.clone(),
                    status,
                    from: moved_from.clone(),
                    similarity: None,
                    before: unread(before),
                    after: unread(current),
                    lines: None,
                };
                // What each side holds and the lines, read as a commit's
                // changes read them: the list says what a revision did
                // without a second read for each.
                self.compare(&mut cache, &change)?.fill(&mut change);
                commits.push(FileRevision {
                    commit: self.read_commit(id)?,
                    change,
                });
                if let Some(from) = moved_from {
                    previous = before;
                    path = from;
                }
            }
            match parent {
                Some(parent) => {
                    id = parent;
                    current = previous;
                }
                None => {
                    return Ok(FileLog {
                        commits,
                        truncated: false,
                    });
                }
            }
        }
    }

    /// The first parent of the commit `id`, which its change is held to. A
    /// parent that is not in the repository is the edge of a shallow clone:
    /// the history begins there, as it does for git.
    pub(crate) fn first_parent(&self, id: gix::ObjectId) -> Result<Option<gix::ObjectId>, Error> {
        let commit = self.inner.find_commit(id).map_err(|e| Error::Commit {
            id: id.to_string(),
            source: e.into(),
        })?;
        Ok(commit
            .parent_ids()
            .next()
            .map(|parent| parent.detach())
            .filter(|parent| self.inner.has_object(parent)))
    }

    /// The path the file at `path` in `commit` was moved from, when
    /// `commit` renamed it rather than adding it.
    pub(crate) fn renamed_from(
        &self,
        parent: gix::ObjectId,
        commit: gix::ObjectId,
        path: &str,
    ) -> Result<Option<String>, Error> {
        let failed = |source: Source| Error::Changes {
            commit: commit.to_string(),
            source,
        };
        let tree = |id: gix::ObjectId| {
            self.inner
                .find_commit(id)
                .and_then(|commit| commit.tree())
                .map_err(|e| failed(e.into()))
        };
        let (before, after) = (tree(parent)?, tree(commit)?);
        let mut cache = self
            .inner
            .diff_resource_cache_for_tree_diff()
            .map_err(|e| failed(e.into()))?;
        let changes = self
            .tree_changes(Some(&before), &after, &mut cache)
            .map_err(failed)?;
        Ok(changes.into_iter().find_map(|change| match change {
            gix::object::tree::diff::ChangeDetached::Rewrite {
                source_location,
                location,
                copy: false,
                ..
            } if location == path.as_bytes() => Some(source_location.to_string()),
            _ => None,
        }))
    }
}

/// A side of a change known by its entry alone, before its blob is read.
fn unread(entry: Entry) -> Option<Side> {
    entry.map(|(id, mode)| Side {
        id: Some(id.to_string()),
        mode,
        content: Content::Unread,
        size: None,
    })
}
