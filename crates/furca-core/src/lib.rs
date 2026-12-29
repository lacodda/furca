//! furca-core: a plain library over gitoxide, with no Tauri or terminal
//! knowledge of its own. See `docs/adr/0002-one-core-three-doors.md`.
//!
//! Reads happen in-process through gitoxide. Mutations - commits, branches,
//! tags, merges, pushes - run the system `git` CLI, all of them through
//! [`Repository::git`], which logs every run (ADR 0001).
//!
//! ```no_run
//! let repo = furca_core::Repository::open(".")?;
//! let head = repo.head()?;
//! let log = repo.log(furca_core::Tips::Head, 20)?;
//! for commit in &log.commits {
//!     println!("{} {}", &commit.id[..7], commit.subject);
//! }
//!
//! // The graph the window draws: lanes laid out a chunk at a time.
//! let mut graph = repo.graph(furca_core::Tips::All)?;
//! graph.extend(&repo, 500)?;
//! for row in graph.rows(0..20) {
//!     println!("lane {} with {} segments", row.column, row.segments.len());
//! }
//!
//! // What a commit changed, and one file's lines.
//! let changes = repo.changes("HEAD")?;
//! if let Some(file) = changes.files.first() {
//!     let diff = repo.diff(file)?;
//!     println!("{}: {} hunks", file.path, diff.hunks.len());
//! }
//!
//! // One file's history, and who last changed each of its lines.
//! let history = repo.file_log("HEAD", "README.md", 20)?;
//! println!("{} commits changed it", history.commits.len());
//! if let Some(blame) = repo.blame("HEAD", "README.md")? {
//!     for hunk in &blame.hunks {
//!         println!("{} lines from {}", hunk.lines.count, &hunk.commit[..7]);
//!     }
//! }
//!
//! // The working copy: staged, unstaged, untracked; no file opened yet.
//! let status = repo.status()?;
//! for file in &status.unstaged {
//!     println!("changed: {}", file.path);
//! }
//! # Ok::<(), furca_core::Error>(())
//! ```

mod blame;
mod branch;
mod commit_graph;
mod conflict;
mod diff;
mod doctor;
mod error;
mod file_log;
mod find;
mod git_cmd;
mod graph;
mod history;
mod log;
mod operation;
mod rebase;
mod refs;
mod remote;
mod repo;
mod stage;
mod standing;
mod stash;
mod status;
mod submodule;
mod walk;
#[cfg(feature = "watch")]
mod watch;
mod worktree;

pub use blame::{Blame, BlameHunk};
pub use branch::{Checkout, Deleted, Switched};
pub use commit_graph::CommitGraph;
pub use conflict::{Block, BlockKind, Conflict, Pick, Resolution, Texts};
pub use diff::{
    Changes, Content, Details, Endings, FileChange, FileDiff, FileMode, FileStatus, Hunk,
    LineCount, LineKind, LineRange, Patch, PatchHunk, PatchLine, Side,
};
pub use doctor::{LARGE_FILE, Warning, doctor};
pub use error::Error;
pub use file_log::{FileLog, FileRevision};
pub use find::repositories;
pub use git_cmd::{Git, GitRun, Hear, Progress, hear_git_runs};
pub use graph::{COLORS, Graph, Query, Row, Segment, SegmentKind};
pub use history::History;
pub use log::{Commit, Log, Person, Tips};
pub use operation::{FastForward, Halfway, Proceed, Stepped};
pub use rebase::{RebaseAction, RebasePlan, RebaseStep, RebaseTodo};
pub use refs::{Branch, Refs, RemoteBranch, Tag};
pub use remote::{
    Destination, Fetched, Moved, Pulled, Pushed, Reconcile, Remote, Remotes, TagPushed,
};
pub use repo::{HeadSummary, Repository, Upstream};
pub use stage::Picked;
pub use standing::{NearestTag, Operation, Standing, Tracking, Unsent};
pub use stash::Stash;
pub use status::{ConflictKind, Conflicted, Refreshed, Status, StatusCache};
pub use submodule::{Submodule, SubmoduleMoved, SubmoduleState};
#[cfg(feature = "watch")]
pub use watch::{Batch, Watcher};
pub use worktree::{Started, Worktree, WorktreeLosses};
