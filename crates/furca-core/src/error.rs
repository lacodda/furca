/// Errors returned by furca-core.
///
/// Each variant names the read or the git run that failed, so a message is
/// useful on its own
/// in a terminal or a window. gix's errors carry a lot of context and differ
/// from call to call - some are `std::error::Error` types, some are `Exn`
/// trees that only convert into one; either way they are kept as boxed
/// sources so that a `Result<T, Error>` stays cheap to move whatever the
/// variant.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("could not open the repository: {0}")]
    Open(#[source] Source),
    #[error("could not read HEAD: {0}")]
    Head(#[source] Source),
    #[error("could not read the references: {0}")]
    References(#[source] Source),
    #[error("could not walk the history: {0}")]
    Walk(#[source] Source),
    #[error("could not read the index: {0}")]
    Index(#[source] Source),
    #[error("could not resolve `{revision}` to a commit: {source}")]
    Revision {
        revision: String,
        #[source]
        source: Source,
    },
    #[error("could not read commit {id}: {source}")]
    Commit {
        id: String,
        #[source]
        source: Source,
    },
    #[error("could not read what {commit} changed: {source}")]
    Changes {
        commit: String,
        #[source]
        source: Source,
    },
    #[error("could not compare {path}: {source}")]
    Diff {
        path: String,
        #[source]
        source: Source,
    },
    #[error("could not blame {path}: {source}")]
    Blame {
        path: String,
        #[source]
        source: Source,
    },
    #[error("could not read the working tree's changes: {0}")]
    Status(#[source] Source),
    #[error("could not read the submodules: {0}")]
    Submodules(#[source] Source),
    #[error("could not read the worktrees: {0}")]
    Worktrees(#[source] Source),
    #[error("could not watch the working tree: {0}")]
    Watch(#[source] Source),
    #[error("could not write {path}: {source}")]
    Write {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// A change to `path` is not what was asked for any more: it was shown, and
    /// has moved on since.
    #[error("{path} changed since it was read; look at it again")]
    Moved { path: String },
    /// `path` changes as a whole - added, deleted, moved, not text - and has no
    /// hunk to take apart from the rest.
    #[error("{path} changes as a whole file, not by hunks")]
    NotByHunks { path: String },
    #[error("could not run git: {source}; is it installed and on PATH?")]
    GitMissing {
        #[source]
        source: std::io::Error,
    },
    #[error("`{command}` failed{}{}", code.map(|c| format!(" (exit {c})")).unwrap_or_default(), if stderr.is_empty() { String::new() } else { format!(": {stderr}") })]
    Git {
        command: String,
        code: Option<i32>,
        /// What git printed on standard error.
        stderr: String,
    },
    /// git could not get into a remote: it had no credential for the address,
    /// the server took none of ssh's keys, or ssh does not know the server's
    /// key. furca never asks for a password, so `hint` says where git looks.
    #[error("`{command}` could not get into the remote: {hint}.{}", if stderr.is_empty() { String::new() } else { format!("\n{stderr}") })]
    Access {
        command: String,
        /// What to do about it.
        hint: &'static str,
        /// What git printed on standard error.
        stderr: String,
    },
    /// What was asked of a remote has no answer in this repository as it
    /// stands: `HEAD` on no branch, a branch that follows nothing, a remote
    /// that is not there.
    #[error("{0}")]
    Remote(String),
    /// What was asked of a branch or a tag has no answer in this repository
    /// as it stands: a name that is not here, a branch `HEAD` is on, a name
    /// taken by a branch that follows something else.
    #[error("{0}")]
    Ref(String),
    /// Deleting `branch` would leave `commits` commits that nothing else
    /// names - no other branch, remote-tracking branch or tag, nor `HEAD`.
    #[error("{branch} holds {}", only_it_holds(*commits))]
    Unmerged { branch: String, commits: usize },
    /// What was asked of a worktree or a submodule has no answer as they
    /// stand: one that is not here, the main worktree asked to go, one that
    /// is locked.
    #[error("{0}")]
    Worktree(String),
    /// Removing the worktree at `path` would lose what is nowhere else.
    #[error(
        "{path} holds {}: removing it anyway loses that",
        in_a_worktree(losses)
    )]
    Unkept {
        path: String,
        losses: crate::worktree::WorktreeLosses,
    },
    /// The directory of a worktree could not be moved out of the way, which
    /// is how it goes whole or not at all: on Windows, something is running
    /// in it or has a file of it open. Nothing was removed.
    #[error(
        "{path} is in use, and nothing was removed: close the terminals and programs working in it ({source})"
    )]
    InUse {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// Updating the submodule at `path` would leave `commits` commits, made
    /// in it on no branch, that nothing else names.
    #[error("{path} holds {}", on_no_branch(*commits))]
    Adrift { path: String, commits: usize },
    /// An operation is halfway here - a merge, a rebase, a cherry-pick -
    /// and another cannot begin until it is continued or aborted.
    #[error("{} is halfway here: continue or abort it first", operation.words())]
    Halfway {
        operation: crate::standing::Operation,
    },
    /// What was asked of an operation, or of a conflict, has no answer as
    /// the repository stands: nothing halfway, a merge asked to skip, a path
    /// that is not in conflict.
    #[error("{0}")]
    Operation(String),
    /// An operation cannot go on while paths are still in conflict.
    #[error("{}", still_in_conflict(*paths))]
    Unresolved { paths: usize },
    /// A file taken as it is still holds the markers git wrote into it.
    #[error(
        "{path} still holds conflict markers, from line {line}: resolve them, or take it as it is anyway"
    )]
    Markers { path: String, line: usize },
}

/// How many paths are left to resolve, as [`Error::Unresolved`] says it.
fn still_in_conflict(paths: usize) -> String {
    if paths == 1 {
        "1 path is still in conflict: resolve it first".to_owned()
    } else {
        format!("{paths} paths are still in conflict: resolve them first")
    }
}

/// What a branch alone holds, as [`Error::Unmerged`] says it.
fn only_it_holds(commits: usize) -> String {
    if commits == 1 {
        "1 commit that no other branch or tag has: deleting it anyway loses it".to_owned()
    } else {
        format!("{commits} commits that no other branch or tag has: deleting it anyway loses them")
    }
}

/// What only a worktree holds, as [`Error::Unkept`] says it.
fn in_a_worktree(losses: &crate::worktree::WorktreeLosses) -> String {
    [
        (
            losses.changes,
            "change that is not committed",
            "changes that are not committed",
        ),
        (
            losses.commits,
            "commit on no branch",
            "commits on no branch",
        ),
        (
            losses.submodules,
            "submodule checked out, its own repository with it",
            "submodules checked out, their own repositories with them",
        ),
    ]
    .into_iter()
    .filter(|(count, ..)| *count > 0)
    .map(|(count, one, many)| format!("{count} {}", if count == 1 { one } else { many }))
    .collect::<Vec<_>>()
    .join(", ")
}

impl Error {
    /// Whether git lost its way to a remote - a name that did not resolve, a
    /// connection refused, broken off or never answered, a server that is down -
    /// rather than being told no. It says nothing of what was asked, and the
    /// same command may go through in a minute.
    pub fn lost_the_remote(&self) -> bool {
        const SAID: [&str; 18] = [
            "could not resolve host",
            "couldn't resolve host",
            "failed to connect",
            "couldn't connect to server",
            "connection refused",
            "connection reset",
            "connection timed out",
            "connection was reset",
            "operation timed out",
            "network is unreachable",
            "empty reply from server",
            "recv failure",
            "send failure",
            "the remote end hung up unexpectedly",
            "early eof",
            "requested url returned error: 5",
            "ssl_error_syscall",
            "tls connect error",
        ];
        let Error::Git { stderr, .. } = self else {
            return false;
        };
        let stderr = stderr.to_lowercase();
        SAID.iter().any(|said| stderr.contains(said))
    }
}

/// What a submodule alone holds, as [`Error::Adrift`] says it.
fn on_no_branch(commits: usize) -> String {
    if commits == 1 {
        "1 commit made on no branch: updating it anyway leaves that behind, so give it a branch first"
            .to_owned()
    } else {
        format!(
            "{commits} commits made on no branch: updating it anyway leaves them behind, so give them a branch first"
        )
    }
}

/// A boxed error from gix, whose concrete type is not part of this API.
pub type Source = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Boxes any gix error into [`Source`] for the variant `wrap` picks: a plain
/// error type, or an `Exn`, which converts with its whole tree of causes.
pub(crate) fn wrap<E>(variant: fn(Source) -> Error) -> impl FnOnce(E) -> Error
where
    E: Into<Source>,
{
    move |error| variant(error.into())
}

#[cfg(test)]
mod tests {
    use super::Error;

    fn said(stderr: &str) -> Error {
        Error::Git {
            command: "git push origin".to_owned(),
            code: Some(128),
            stderr: stderr.to_owned(),
        }
    }

    #[test]
    fn a_remote_that_was_lost_is_told_from_one_that_said_no() {
        for lost in [
            "fatal: unable to access 'https://example.com/x.git/': Could not resolve host: example.com",
            "fatal: unable to access 'https://example.com/x.git/': Failed to connect to example.com port 443 after 21040 ms: Couldn't connect to server",
            "error: RPC failed; curl 56 Recv failure: Connection was reset\nfatal: the remote end hung up unexpectedly",
            "fatal: unable to access 'https://example.com/x.git/': The requested URL returned error: 503",
            "ssh: connect to host example.com port 22: Connection timed out",
        ] {
            assert!(said(lost).lost_the_remote(), "{lost}");
        }
        for no in [
            " ! [rejected]        main -> main (fetch first)\nerror: failed to push some refs",
            " ! [remote rejected] main -> main (pre-receive hook declined)",
            "fatal: unable to access 'https://example.com/x.git/': The requested URL returned error: 403",
        ] {
            assert!(!said(no).lost_the_remote(), "{no}");
        }
        assert!(!Error::Remote("there is no origin".to_owned()).lost_the_remote());
    }
}
