//! furca: the headless CLI door onto furca-core. See
//! `docs/adr/0002-one-core-three-doors.md`.
//!
//! Every command prints for a person by default and for a program with
//! `--json`. The JSON is the core's own types serialized as they are, so the
//! CLI adds no second shape to keep in step.
//!
//! Exit status: 0 when the command did what was asked, 1 when it answered
//! "no" (a release plan that is not ready, a run that stopped, CI that is
//! not green), 2 when it could not answer at all - the same split as `grep`.

mod checks;
mod line;
mod mcp;
mod merge;
mod reach;
mod rebase;
mod refs;
mod show;
mod worktrees;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use furca_core::{
    FastForward, FileChange, Log, Patch, Proceed, Reconcile, Refs, Remotes, Repository, Tips,
};
use furca_release::hosting::forge_at as forge;
use furca_release::{
    Abandoned, CHANNELS, Check, Config, Due, Local, Occasion, Origin, Output, Plan, Provider,
    Release, Report, Runner, Shops, Sources, Status, Told, Verified,
};
use serde::Serialize;

/// musl's own allocator is slow when many threads allocate at once, which is
/// what reading a history does.
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser)]
#[command(
    name = "furca",
    version,
    about = "A fast git client that stays out of your way."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show where HEAD is, and the working copy: what is staged, what is not, what is untracked.
    Status {
        #[command(flatten)]
        common: Common,
    },
    /// List branches, remote-tracking branches and tags.
    Refs {
        #[command(flatten)]
        common: Common,
    },
    /// Show the history, newest first, parents after their children; or, after `--`, the history of one file.
    Log {
        #[command(flatten)]
        common: Common,
        /// Where the history starts: an id, a branch, a tag, `abc123^` for what came before a change. Defaults to HEAD.
        #[arg(conflicts_with = "all")]
        revision: Option<String>,
        /// How many commits to show at most.
        #[arg(short = 'n', long, default_value_t = 100)]
        limit: usize,
        /// Start from every branch and tag, not only HEAD.
        #[arg(long, conflicts_with = "file")]
        all: bool,
        /// The file whose history to show, followed through its renames.
        #[arg(last = true, value_name = "PATH")]
        file: Option<String>,
    },
    /// Show who last changed each line of a file, as HEAD or another commit left it.
    Blame {
        #[command(flatten)]
        common: Common,
        /// The commit to read the file at: an id, a branch, a tag, `abc123^` for the file before a change. Defaults to HEAD.
        #[arg(default_value = "HEAD")]
        revision: String,
        /// The file, followed through its renames.
        #[arg(last = true, value_name = "PATH", required = true)]
        file: String,
    },
    /// Show a commit: who made it, its message, and the files it changed with their lines and sizes.
    Show {
        #[command(flatten)]
        common: Common,
        /// The commit: an id, a branch, a tag. Defaults to HEAD.
        #[arg(default_value = "HEAD")]
        revision: String,
    },
    /// Show the lines a commit changed, or the working copy's, as patches.
    Diff {
        #[command(flatten)]
        common: Common,
        /// The commit: an id, a branch, a tag. Defaults to HEAD.
        #[arg(default_value = "HEAD", conflicts_with_all = ["staged", "unstaged"])]
        revision: String,
        /// What is staged: HEAD against the index.
        #[arg(long, conflicts_with = "unstaged")]
        staged: bool,
        /// What is not staged: the index against the working tree, and untracked files.
        #[arg(long)]
        unstaged: bool,
        /// Only these files, by their path after the commit.
        #[arg(last = true, value_name = "PATH")]
        paths: Vec<String>,
        /// Unchanged lines shown around each change.
        #[arg(short = 'U', long, default_value_t = 3)]
        context: u32,
    },
    /// Say what is staged that would cost more to mend after the commit: line endings, large files, an assistant's files.
    Doctor {
        #[command(flatten)]
        common: Common,
    },
    /// Read a commit message as the release engine will, for a commit-msg hook or an assistant.
    Message {
        #[command(subcommand)]
        command: MessageCommand,
    },
    /// List the local branches, or make, rename or delete one, or set what it follows.
    #[command(args_conflicts_with_subcommands = true)]
    Branch {
        #[command(subcommand)]
        command: Option<BranchCommand>,
        #[command(flatten)]
        common: Common,
    },
    /// Check out a branch - a remote one as a local branch that follows it - or, with --detach, a commit on no branch.
    Checkout {
        #[command(flatten)]
        common: Common,
        /// The branch: a local one, or a remote-tracking one such as origin/feature.
        #[arg(
            value_name = "BRANCH",
            required_unless_present = "detach",
            conflicts_with = "detach"
        )]
        branch: Option<String>,
        /// Check out this commit, tag or branch tip on no branch.
        #[arg(long, value_name = "REVISION")]
        detach: Option<String>,
    },
    /// List the tags, or make, delete or push one.
    #[command(args_conflicts_with_subcommands = true)]
    Tag {
        #[command(subcommand)]
        command: Option<TagCommand>,
        #[command(flatten)]
        common: Common,
    },
    /// List the worktrees, or check a branch out in a new one, or remove one.
    #[command(args_conflicts_with_subcommands = true)]
    Worktree {
        #[command(subcommand)]
        command: Option<WorktreeCommand>,
        #[command(flatten)]
        common: Common,
    },
    /// Begin work in a worktree of its own: on a branch, made if it is not there, or on the branch of a rigger task card.
    Start {
        #[command(flatten)]
        common: Common,
        /// The branch, or the card's key. Left out, the open task cards are listed.
        #[arg(value_name = "BRANCH|CARD")]
        name: Option<String>,
        /// Where a new branch starts: a branch, a tag, a commit. Defaults to the main branch, as the remote has it when the one here is behind.
        #[arg(long, value_name = "REVISION", requires = "name")]
        from: Option<String>,
        /// Where the worktree goes. Defaults to a directory named after the branch, in the one beside the repository that holds its worktrees.
        #[arg(long, value_name = "PATH", requires = "name")]
        path: Option<PathBuf>,
    },
    /// Show where each submodule is against the commit recorded for it, or update them.
    #[command(args_conflicts_with_subcommands = true)]
    Submodule {
        #[command(subcommand)]
        command: Option<SubmoduleCommand>,
        #[command(flatten)]
        common: Common,
    },
    /// Merge a branch, a remote branch, a tag or a commit into the current branch.
    Merge {
        #[command(flatten)]
        common: Common,
        /// What to merge: a branch, a remote-tracking branch such as origin/main, a tag, a commit.
        name: String,
        /// Make a merge commit even where moving the branch along would do.
        #[arg(long, conflicts_with = "ff_only")]
        no_ff: bool,
        /// Only move the branch along, and refuse when the two have parted.
        #[arg(long)]
        ff_only: bool,
    },
    /// Apply the change commits made onto the current branch, each as a new commit.
    CherryPick {
        #[command(flatten)]
        common: Common,
        /// The commits, in the order to apply them.
        #[arg(required = true, value_name = "REVISION")]
        revisions: Vec<String>,
    },
    /// Undo the change commits made, each with a new commit that says so.
    Revert {
        #[command(flatten)]
        common: Common,
        /// The commits, in the order to undo them.
        #[arg(required = true, value_name = "REVISION")]
        revisions: Vec<String>,
    },
    /// Replay the current branch's commits on another branch, or by a todo list that reorders, rewords, folds and drops them.
    Rebase {
        #[command(flatten)]
        common: Common,
        /// Where to land: a branch, a remote-tracking branch such as origin/main, a tag, a commit.
        #[arg(
            value_name = "ONTO",
            required_unless_present = "root",
            conflicts_with = "root"
        )]
        onto: Option<String>,
        /// Replay the whole history, from its first commit: with --plan or --todo.
        #[arg(long)]
        root: bool,
        /// Say which commits would be replayed, oldest first, and change nothing.
        #[arg(long, conflicts_with = "todo")]
        plan: bool,
        /// Replay them as this JSON todo list says; `-` reads it from standard input.
        #[arg(long, value_name = "FILE")]
        todo: Option<PathBuf>,
    },
    /// Make one commit of a commit and every commit after it, up to HEAD.
    Squash {
        #[command(flatten)]
        common: Common,
        /// The oldest commit to squash: it and everything after it become one.
        #[arg(value_name = "REVISION")]
        revision: String,
        /// The message of the one commit. Defaults to their messages, oldest first.
        #[arg(short = 'm', long)]
        message: Option<String>,
    },
    /// Put what is staged into a commit already made, and replay the commits after it.
    Absorb {
        #[command(flatten)]
        common: Common,
        /// The commit that takes what is staged.
        #[arg(value_name = "REVISION")]
        revision: String,
    },
    /// Go on with the merge, cherry-pick, revert or rebase halfway here, once nothing is in conflict.
    Continue {
        #[command(flatten)]
        common: Common,
        /// Leave out the commit it stopped at instead, and go on with the next.
        #[arg(long)]
        skip: bool,
    },
    /// Abort the merge, cherry-pick, revert or rebase halfway here, and put everything back as it was.
    Abort {
        #[command(flatten)]
        common: Common,
    },
    /// List what is in conflict, or show one file's conflicting blocks.
    Conflicts {
        #[command(flatten)]
        common: Common,
        /// The file whose conflict to show.
        #[arg(value_name = "PATH")]
        path: Option<String>,
    },
    /// Resolve a file in conflict and stage it: as the working tree has it, one side whole, or each conflict from one side.
    Resolve {
        #[command(flatten)]
        common: Common,
        /// The file in conflict.
        #[arg(value_name = "PATH")]
        path: String,
        /// Take every conflicting block from this side, and every change that does not conflict from both.
        #[arg(long, value_enum, conflicts_with_all = ["ours", "theirs", "delete", "force"])]
        take: Option<merge::Take>,
        /// Take our file whole: their changes to it are left out.
        #[arg(long, conflicts_with_all = ["theirs", "delete", "force"])]
        ours: bool,
        /// Take their file whole: our changes to it are left out.
        #[arg(long, conflicts_with_all = ["delete", "force"])]
        theirs: bool,
        /// Resolve it as no file at all.
        #[arg(long, conflicts_with = "force")]
        delete: bool,
        /// Take the working tree's file even though it still holds conflict markers.
        #[arg(long)]
        force: bool,
    },
    /// Fetch from the remote the current branch follows, from one remote, or from every one.
    Fetch {
        #[command(flatten)]
        common: Common,
        /// The remote to fetch from. Defaults to the one the current branch follows, or `origin`.
        #[arg(value_name = "REMOTE", conflicts_with = "all")]
        remote: Option<String>,
        /// Fetch from every remote.
        #[arg(long)]
        all: bool,
        /// Also take away the remote-tracking branches whose branch the remote no longer has.
        #[arg(long)]
        prune: bool,
    },
    /// Pull into the current branch from the branch it follows.
    Pull {
        #[command(flatten)]
        common: Common,
        /// Merge what came, whatever the configuration says.
        #[arg(long, conflicts_with_all = ["rebase", "ff_only"])]
        merge: bool,
        /// Replay the branch's own commits on what came.
        #[arg(long, conflicts_with = "ff_only")]
        rebase: bool,
        /// Only fast-forward, and refuse when the branch and its upstream have parted.
        #[arg(long)]
        ff_only: bool,
    },
    /// Push the current branch where it goes, to one remote, or to every one.
    Push {
        #[command(flatten)]
        common: Common,
        /// The remote to push to. Defaults to where the branch is pushed, the remote it follows, or `origin`.
        #[arg(long, value_name = "NAME", conflicts_with = "all_remotes")]
        remote: Option<String>,
        /// Push to every remote, one after another.
        #[arg(long)]
        all_remotes: bool,
        /// Replace what the remote's branch holds, but only if it is what the last fetch saw there.
        #[arg(long)]
        force_with_lease: bool,
        /// Then wait for the CI runs the push starts, and say how they ended.
        #[arg(long)]
        wait_ci: bool,
    },
    /// List the remotes, or add, rename, point elsewhere, remove or prune one.
    #[command(args_conflicts_with_subcommands = true)]
    Remote {
        #[command(subcommand)]
        command: Option<RemoteCommand>,
        #[command(flatten)]
        common: Common,
    },
    /// Show the CI runs on a commit, and why one that failed did.
    Checks {
        #[command(flatten)]
        common: Common,
        /// The commit: an id, a branch, a tag. Defaults to HEAD.
        #[arg(default_value = "HEAD")]
        revision: String,
        /// Wait until every run has ended or one has failed.
        #[arg(long)]
        wait: bool,
        /// Start the jobs that failed, or had no machine, again.
        #[arg(long)]
        rerun: bool,
    },
    /// Serve what furca reads to a coding assistant, over MCP on standard input and output.
    Mcp,
    /// Show where every repository of the line stands: uncommitted, unpushed, unreleased.
    Line {
        /// Repositories to read: paths inside them, or patterns such as "DIR/*". Defaults to every repository the rigger record keeps.
        #[arg(value_name = "PATH")]
        paths: Vec<String>,
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Plan and run the next release from release.toml, and verify one that went out.
    Release {
        #[command(subcommand)]
        command: ReleaseCommand,
    },
}

#[derive(Subcommand)]
enum MessageCommand {
    /// Say what is wrong with a message. Answers no when it goes against the convention.
    Check {
        /// The file holding the message, as a commit-msg hook is given it; standard input when left out or `-`.
        file: Option<PathBuf>,
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum RemoteCommand {
    /// Add a remote. Nothing is fetched from it yet.
    Add {
        #[command(flatten)]
        common: Common,
        name: String,
        url: String,
    },
    /// Rename a remote: its remote-tracking branches and the branches that follow it go with it.
    Rename {
        #[command(flatten)]
        common: Common,
        from: String,
        to: String,
    },
    /// Point a remote at another address.
    SetUrl {
        #[command(flatten)]
        common: Common,
        name: String,
        url: String,
    },
    /// Remove a remote and its remote-tracking branches. What is on the remote stays.
    Remove {
        #[command(flatten)]
        common: Common,
        name: String,
    },
    /// Take away the remote-tracking branches whose branch the remote no longer has.
    Prune {
        #[command(flatten)]
        common: Common,
        name: String,
    },
}

#[derive(Subcommand)]
enum BranchCommand {
    /// Make a branch at a commit, a tag or another branch. HEAD stays where it is unless --checkout.
    Create {
        #[command(flatten)]
        common: Common,
        name: String,
        /// Where it starts: a commit, a tag, a branch. Defaults to HEAD.
        #[arg(default_value = "HEAD")]
        from: String,
        /// Check it out once it is made.
        #[arg(long)]
        checkout: bool,
    },
    /// Rename a branch: what it follows goes with it.
    Rename {
        #[command(flatten)]
        common: Common,
        from: String,
        to: String,
    },
    /// Delete a branch here, and with --remote or --all-remotes there too. One holding commits no other branch or tag has is refused unless --force.
    Delete {
        #[command(flatten)]
        common: Common,
        name: String,
        /// Delete it even though commits only it holds go with it.
        #[arg(long)]
        force: bool,
        /// Also delete the branch of this name on this remote.
        #[arg(long, value_name = "NAME", conflicts_with = "all_remotes")]
        remote: Option<String>,
        /// Also delete the branch of this name on every remote that has it.
        #[arg(long)]
        all_remotes: bool,
    },
    /// Have a branch follow another, such as origin/main: what pull pulls and push pushes to.
    Follow {
        #[command(flatten)]
        common: Common,
        name: String,
        /// The branch to follow: a remote-tracking one, such as origin/main, or a local one.
        upstream: String,
    },
    /// Have a branch follow nothing.
    Unfollow {
        #[command(flatten)]
        common: Common,
        name: String,
    },
}

#[derive(Subcommand)]
enum WorktreeCommand {
    /// Check a branch out in a new worktree: one here, one a remote has, or a new one with --from.
    Add {
        #[command(flatten)]
        common: Common,
        #[arg(required_unless_present = "detach")]
        branch: Option<String>,
        /// Where it goes. Defaults to a directory named after the branch, in the one beside the repository that holds its worktrees.
        path: Option<PathBuf>,
        /// Make the branch, starting at this branch, tag or commit.
        #[arg(long, value_name = "REVISION", conflicts_with = "detach")]
        from: Option<String>,
        /// Check this commit, tag or branch tip out on no branch instead; what comes first is then the path.
        #[arg(long, value_name = "REVISION", conflicts_with = "path")]
        detach: Option<String>,
    },
    /// Remove a worktree: its directory and everything in it. The branch stays. One holding what is nowhere else is refused unless --force.
    Remove {
        #[command(flatten)]
        common: Common,
        /// Its path, the branch checked out in it, or its directory's name.
        #[arg(value_name = "WORKTREE")]
        name: String,
        /// Remove it even though changes, commits on no branch or submodules go with it.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
enum SubmoduleCommand {
    /// Check out the commit recorded for each submodule, cloning the ones that are not here yet.
    Update {
        #[command(flatten)]
        common: Common,
        /// The submodules, by their paths. Defaults to every one.
        #[arg(value_name = "PATH")]
        paths: Vec<String>,
        /// Update one even though commits made in it on no branch are left behind.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
enum TagCommand {
    /// Make a tag: an annotated one with a message, a plain one without.
    Create {
        #[command(flatten)]
        common: Common,
        name: String,
        /// What it tags: a commit, a branch, another tag. Defaults to HEAD.
        #[arg(default_value = "HEAD")]
        target: String,
        /// The message of an annotated tag, which a push of its branch takes along.
        #[arg(short = 'm', long)]
        message: Option<String>,
    },
    /// Delete a tag here, and with --remote or --all-remotes there too.
    Delete {
        #[command(flatten)]
        common: Common,
        name: String,
        /// Also take it away from this remote.
        #[arg(long, value_name = "NAME", conflicts_with = "all_remotes")]
        remote: Option<String>,
        /// Also take it away from every remote.
        #[arg(long)]
        all_remotes: bool,
    },
    /// Push a tag where the current branch is pushed, to one remote, or to every one.
    Push {
        #[command(flatten)]
        common: Common,
        name: String,
        /// The remote to push it to. Defaults to where the current branch is pushed, or `origin`.
        #[arg(long, value_name = "NAME", conflicts_with = "all_remotes")]
        remote: Option<String>,
        /// Push it to every remote, one after another.
        #[arg(long)]
        all_remotes: bool,
    },
}

#[derive(Subcommand)]
enum ReleaseCommand {
    /// Say what the next release is, what stands in its way and what a run would do. Changes nothing.
    Plan {
        #[command(flatten)]
        common: Common,
    },
    /// Release: bump, changelog, gate, commit, push, wait for CI, tag, wait for the publish, record.
    Run {
        #[command(flatten)]
        common: Common,
    },
    /// Carry on a release that stopped after its commit, from the step it stopped at.
    Resume {
        #[command(flatten)]
        common: Common,
    },
    /// Give up a release under way that cannot be carried on. What is out stays out; the next run starts afresh.
    Abandon {
        #[command(flatten)]
        common: Common,
    },
    /// Check the shop windows of a release: its page and files, the registries, the links.
    Verify {
        #[command(flatten)]
        common: Common,
        /// The release tag. Defaults to the newest one.
        tag: Option<String>,
        /// Also install it into a temporary directory with the repository's installer and prove the build.
        #[arg(long)]
        install: bool,
    },
    /// Say whether the commit checked out is a release to put out: for a CI that releases by itself.
    Due {
        #[command(flatten)]
        common: Common,
    },
    /// Say which version each update channel offers now, stable and alpha.
    Channels {
        #[command(flatten)]
        common: Common,
        /// Count this release as out: its page is about to be.
        #[arg(long, value_name = "TAG", conflicts_with = "publish")]
        with: Option<String>,
        /// Put the list, `channels.json`, on the page of the latest stable release.
        #[arg(long)]
        publish: bool,
    },
    /// Say what a release tells an installed product, once its bundles are signed: `latest.json`.
    Feed {
        #[command(flatten)]
        common: Common,
        /// The release whose page it goes on.
        tag: String,
        /// The directory with the bundles and their signatures, `<file>.sig`.
        #[arg(long, value_name = "DIR")]
        bundles: PathBuf,
    },
}

#[derive(Args)]
struct Common {
    /// Path inside the repository. Defaults to the current directory.
    #[arg(long, short = 'C', value_name = "PATH", default_value = ".")]
    repo: PathBuf,
    /// Print JSON instead of text.
    #[arg(long)]
    json: bool,
}

/// What a command answered, for the exit status.
enum Answer {
    Yes,
    No,
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(Answer::Yes) => ExitCode::SUCCESS,
        Ok(Answer::No) => ExitCode::from(1),
        Err(message) => {
            eprintln!("furca: {message}");
            ExitCode::from(2)
        }
    }
}

fn run(command: Command) -> Result<Answer, String> {
    match command {
        Command::Status { common } => {
            let status = show::working_copy(&open(&common.repo)?)?;
            emit(common.json, &status, show::status_text)
        }
        Command::Refs { common } => {
            let refs = open(&common.repo)?.refs().map_err(|e| e.to_string())?;
            emit(common.json, &refs, refs_text)
        }
        Command::Log {
            common,
            revision,
            limit,
            file: Some(file),
            ..
        } => {
            let log = open(&common.repo)?
                .file_log(revision.as_deref().unwrap_or("HEAD"), &file, limit)
                .map_err(|e| e.to_string())?;
            emit(common.json, &log, show::file_log_text)
        }
        Command::Log {
            common,
            revision,
            limit,
            all,
            ..
        } => {
            let tips = match revision {
                Some(revision) => Tips::Revisions(vec![revision]),
                None if all => Tips::All,
                None => Tips::Head,
            };
            let log = open(&common.repo)?
                .log(tips, limit)
                .map_err(|e| e.to_string())?;
            emit(common.json, &log, log_text)
        }
        Command::Blame {
            common,
            revision,
            file,
        } => {
            let blame = blamed(&common.repo, &revision, &file)?;
            emit(common.json, &blame, show::blame_text)
        }
        Command::Show { common, revision } => {
            let details = open(&common.repo)?
                .details(&revision)
                .map_err(|e| e.to_string())?;
            emit(common.json, &details, show::details_text)
        }
        Command::Diff {
            common,
            revision,
            staged,
            unstaged,
            paths,
            context,
        } => {
            let side = if staged {
                Side::Staged
            } else if unstaged {
                Side::Unstaged
            } else {
                Side::Commit(&revision)
            };
            let patches = changed(&common.repo, side, &paths, context)?;
            emit(common.json, patches.as_slice(), show::patches_text)
        }
        Command::Line { paths, json } => {
            let line = line::asked(&paths)?;
            emit(json, &line, line::text)?;
            Ok(if line.settled {
                Answer::Yes
            } else {
                Answer::No
            })
        }
        Command::Mcp => {
            mcp::serve().map_err(|e| e.to_string())?;
            Ok(Answer::Yes)
        }
        Command::Doctor { common } => {
            let copy = show::working_copy(&open(&common.repo)?)?;
            let warnings = furca_core::doctor(copy.staged());
            emit(common.json, warnings.as_slice(), show::doctor_text)?;
            Ok(if warnings.is_empty() {
                Answer::Yes
            } else {
                Answer::No
            })
        }
        Command::Message {
            command: MessageCommand::Check { file, json },
        } => {
            let text = message_text(file.as_deref())?;
            let findings = furca_release::message::check(&text);
            emit(json, findings.as_slice(), show::findings_text)?;
            Ok(if findings.iter().any(|f| f.breaks_the_convention()) {
                Answer::No
            } else {
                Answer::Yes
            })
        }
        Command::Branch { command, common } => refs::branch(command, &common),
        Command::Checkout {
            common,
            branch,
            detach,
        } => refs::checkout(&common, branch, detach),
        Command::Tag { command, common } => refs::tag(command, &common),
        Command::Worktree { command, common } => worktrees::worktree(command, &common),
        Command::Start {
            common,
            name,
            from,
            path,
        } => worktrees::start(&common, name.as_deref(), from.as_deref(), path.as_deref()),
        Command::Submodule { command, common } => worktrees::submodule(command, &common),
        Command::Merge {
            common,
            name,
            no_ff,
            ff_only,
        } => {
            let ff = if no_ff {
                FastForward::Never
            } else if ff_only {
                FastForward::Only
            } else {
                FastForward::AsConfigured
            };
            merge::merge(&common, &name, ff)
        }
        Command::CherryPick { common, revisions } => merge::cherry_pick(&common, &revisions),
        Command::Revert { common, revisions } => merge::revert(&common, &revisions),
        Command::Rebase {
            common,
            onto,
            root: _,
            plan,
            todo,
        } => {
            let asked = match (&todo, plan) {
                (Some(file), _) => rebase::Asked::Todo(file),
                (None, true) => rebase::Asked::Plan,
                (None, false) => rebase::Asked::Replay,
            };
            rebase::rebase(&common, onto.as_deref(), asked)
        }
        Command::Squash {
            common,
            revision,
            message,
        } => rebase::squash(&common, &revision, message.as_deref()),
        Command::Absorb { common, revision } => rebase::absorb(&common, &revision),
        Command::Continue { common, skip } => merge::proceed(
            &common,
            if skip {
                Proceed::Skip
            } else {
                Proceed::Continue
            },
        ),
        Command::Abort { common } => merge::proceed(&common, Proceed::Abort),
        Command::Conflicts { common, path } => merge::conflicts(&common, path.as_deref()),
        Command::Resolve {
            common,
            path,
            take,
            ours,
            theirs,
            delete,
            force,
        } => {
            let asked = match (take, ours, theirs, delete) {
                (Some(take), ..) => merge::Asked::Each(take),
                (None, true, _, _) => merge::Asked::Whole { ours: true },
                (None, _, true, _) => merge::Asked::Whole { ours: false },
                (None, _, _, true) => merge::Asked::Delete,
                (None, false, false, false) => merge::Asked::AsIs { force },
            };
            merge::resolve(&common, &path, asked)
        }
        Command::Fetch {
            common,
            remote,
            all,
            prune,
        } => reach::fetch(&common, remote, all, prune),
        Command::Pull {
            common,
            merge,
            rebase,
            ff_only,
        } => {
            let how = if merge {
                Reconcile::Merge
            } else if rebase {
                Reconcile::Rebase
            } else if ff_only {
                Reconcile::FastForward
            } else {
                Reconcile::AsConfigured
            };
            reach::pull(&common, how)
        }
        Command::Push {
            common,
            remote,
            all_remotes,
            force_with_lease,
            wait_ci,
        } => {
            let to = match (remote, all_remotes) {
                (Some(name), _) => Remotes::Named(name),
                (None, true) => Remotes::All,
                (None, false) => Remotes::Default,
            };
            reach::push(&common, &to, force_with_lease, wait_ci)
        }
        Command::Remote { command, common } => reach::remote(command, &common),
        Command::Checks {
            common,
            revision,
            wait,
            rerun,
        } => checks::checks(&common, &revision, wait, rerun),
        Command::Release {
            command: ReleaseCommand::Run { common },
        } => release_run(
            &common,
            |release, runner| {
                let report = release.run(runner)?;
                Ok((report.released, report))
            },
            report_text,
        ),
        Command::Release {
            command: ReleaseCommand::Resume { common },
        } => release_run(
            &common,
            |release, runner| {
                let report = release.resume(runner)?;
                Ok((report.released, report))
            },
            report_text,
        ),
        Command::Release {
            command: ReleaseCommand::Abandon { common },
        } => release_run(
            &common,
            |release, runner| {
                let abandoned = release.abandon(runner)?;
                Ok((abandoned.given_up, abandoned))
            },
            abandoned_text,
        ),
        Command::Release {
            command:
                ReleaseCommand::Verify {
                    common,
                    tag,
                    install,
                },
        } => release_verify(&common, tag, install),
        Command::Release {
            command: ReleaseCommand::Due { common },
        } => release_due(&common),
        Command::Release {
            command:
                ReleaseCommand::Channels {
                    common,
                    with,
                    publish,
                },
        } => release_channels(&common, with.as_deref(), publish),
        Command::Release {
            command:
                ReleaseCommand::Feed {
                    common,
                    tag,
                    bundles,
                },
        } => release_feed(&common, &tag, &bundles),
        Command::Release {
            command: ReleaseCommand::Plan { common },
        } => {
            let plan = next_release(&common.repo)?;
            emit(common.json, &plan, plan_text)?;
            Ok(if plan.ready { Answer::Yes } else { Answer::No })
        }
    }
}

/// The next release of the repository at `path`, and what stands in its way.
fn next_release(path: &Path) -> Result<Plan, String> {
    Release::open(path)
        .and_then(|release| {
            release.plan(&Sources {
                registries: Some(&furca_release::Http::default()),
                record: Some(&furca_release::Rigger),
                now: std::time::SystemTime::now(),
            })
        })
        .map_err(|e| e.to_string())
}

/// A file of `revision` with the commit of each of its lines.
fn blamed(path: &Path, revision: &str, file: &str) -> Result<furca_core::Blame, String> {
    open(path)?
        .blame(revision, file)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("{revision} has no file {file}"))
}

/// What a diff is of.
#[derive(Clone, Copy)]
enum Side<'a> {
    Commit(&'a str),
    Staged,
    Unstaged,
}

/// The patches of one side of the repository at `path`, all or of `paths`.
fn changed(path: &Path, side: Side, paths: &[String], context: u32) -> Result<Vec<Patch>, String> {
    let repo = open(path)?;
    let (of, files) = match side {
        Side::Commit(revision) => (
            revision,
            repo.changes(revision).map_err(|e| e.to_string())?.files,
        ),
        Side::Staged => ("the index", working_files(&repo, true)?),
        Side::Unstaged => ("the working tree", working_files(&repo, false)?),
    };
    patches(&repo, of, &files, paths, context)
}

fn open(path: &Path) -> Result<Repository, String> {
    Repository::open(path).map_err(|e| e.to_string())
}

/// The message in `file`, or on standard input when there is none or it is `-`.
fn message_text(file: Option<&Path>) -> Result<String, String> {
    match file.filter(|file| *file != Path::new("-")) {
        Some(file) => std::fs::read_to_string(file)
            .map_err(|e| format!("could not read {}: {e}", file.display())),
        None => std::io::read_to_string(std::io::stdin())
            .map_err(|e| format!("could not read standard input: {e}")),
    }
}

/// A progress line on standard error: standard output carries the answer.
fn say(step: &str, line: &str) {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "  {step:<9}  {line}");
}

/// Where what a release runs prints: `--json` keeps standard output for its
/// one document.
fn output_for(common: &Common) -> Output {
    if common.json {
        Output::Stderr
    } else {
        Output::Terminal
    }
}

/// Does `act` on the release with the world a run works in, and shows what it
/// answered; `act` says whether that is a yes.
fn release_run<T: serde::Serialize>(
    common: &Common,
    act: impl FnOnce(&Release, &Runner) -> Result<(bool, T), furca_release::Error>,
    text: fn(&T) -> String,
) -> Result<Answer, String> {
    let release = Release::open(&common.repo).map_err(|e| e.to_string())?;
    let http = furca_release::Http::default();
    let factory = |url: &str, provider: Provider| forge(url, Some(provider));
    let machine = Local {
        output: output_for(common),
    };
    let progress = |told: Told| {
        if let Told::Said { step, line } = told {
            say(step, &line);
        }
    };
    let runner = Runner {
        registries: &http,
        web: &http,
        record: Some(&furca_release::Rigger),
        forge: &factory,
        machine: &machine,
        now: &std::time::SystemTime::now,
        sleep: &std::thread::sleep,
        tell: &progress,
    };
    let (yes, answer) = act(&release, &runner).map_err(|e| e.to_string())?;
    emit(common.json, &answer, text)?;
    Ok(if yes { Answer::Yes } else { Answer::No })
}

fn abandoned_text(abandoned: &Abandoned) -> String {
    let mut out = vec![format!("{} {}", abandoned.project, abandoned.summary)];
    out.extend(abandoned.details.iter().map(|line| format!("  {line}")));
    out.join("\n")
}

fn release_verify(common: &Common, tag: Option<String>, install: bool) -> Result<Answer, String> {
    let release = Release::open(&common.repo).map_err(|e| e.to_string())?;
    let tag = match tag {
        Some(tag) => tag,
        None => release
            .released_tag()
            .map_err(|e| e.to_string())?
            .ok_or("there is no release tag here yet: name one")?,
    };
    let repo = release.repository();
    let (remote, url) = remote_of(repo)?;
    let forge = forge(&url, Some(release.config().ci.provider))
        .ok_or_else(|| not_a_forge(&remote, &url))?;
    let http = furca_release::Http::default();
    let mut verified = release
        .verify(
            &tag,
            &Shops {
                registries: &http,
                web: &http,
                forge: forge.as_ref(),
            },
        )
        .map_err(|e| e.to_string())?;
    if install {
        let dir = tempfile::tempdir().map_err(|e| format!("no temporary directory: {e}"))?;
        let machine = Local {
            output: output_for(common),
        };
        let checks = release
            .install_check(&tag, dir.path(), forge.as_ref(), &machine, &mut |line| {
                say("install", line)
            })
            .map_err(|e| e.to_string())?;
        verified.checks.extend(checks);
        verified.ok = verified.checks.iter().all(|c| c.status != Status::Fail);
    }
    emit(common.json, &verified, verified_text)?;
    Ok(if verified.ok { Answer::Yes } else { Answer::No })
}

/// Says whether there is a release to put out, to whoever reads it and to the
/// workflow it runs in. No is an answer like any other here: most commits are
/// no release, and none of them fails for it.
fn release_due(common: &Common) -> Result<Answer, String> {
    let env = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let due = Release::open(&common.repo)
        .and_then(|release| {
            release.due(&Occasion {
                event: env("GITHUB_EVENT_NAME"),
                // For a tag it names the tag, and nothing goes out from one.
                branch: env("GITHUB_REF_NAME"),
            })
        })
        .map_err(|e| e.to_string())?;
    if let Some(outputs) = env("GITHUB_OUTPUT") {
        use std::io::Write as _;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&outputs)
            .and_then(|mut file| file.write_all(due_outputs(&due).as_bytes()))
            .map_err(|e| format!("could not write the outputs to {outputs}: {e}"))?;
    }
    emit(common.json, &due, |due| {
        if due.due {
            format!("{} {}", due.project, due.why)
        } else {
            format!("{} nothing to put out: {}", due.project, due.why)
        }
    })?;
    Ok(Answer::Yes)
}

/// The outputs a workflow's step gives the jobs after it.
fn due_outputs(due: &Due) -> String {
    format!(
        "due={}\nversion={}\ntag={}\nearly={}\n",
        due.due, due.version, due.tag, due.early
    )
}

/// Makes the file an installed product reads. It is refused, and not written
/// short, when a bundle is missing or is not one the product will take.
fn release_feed(common: &Common, tag: &str, bundles: &Path) -> Result<Answer, String> {
    let release = Release::open(&common.repo).map_err(|e| e.to_string())?;
    let (remote, url) = remote_of(release.repository())?;
    let forge = forge(&url, Some(release.config().ci.provider))
        .ok_or_else(|| not_a_forge(&remote, &url))?;
    let feed = match release.feed(forge.as_ref(), tag, bundles) {
        Ok(feed) => feed,
        Err(furca_release::Error::Feed(problems)) => {
            for problem in problems {
                eprintln!("furca: {problem}");
            }
            return Ok(Answer::No);
        }
        Err(error) => return Err(error.to_string()),
    };
    // `--json` is the file itself, byte for byte what a release carries.
    if common.json {
        print!("{}", feed.text());
    } else {
        println!("{} {}", release.config().project.name, feed.line());
    }
    Ok(Answer::Yes)
}

fn release_channels(common: &Common, with: Option<&str>, publish: bool) -> Result<Answer, String> {
    let release = Release::open(&common.repo).map_err(|e| e.to_string())?;
    let (remote, url) = remote_of(release.repository())?;
    let forge = forge(&url, Some(release.config().ci.provider))
        .ok_or_else(|| not_a_forge(&remote, &url))?;
    if !publish {
        let channels = release
            .channels(forge.as_ref(), with)
            .map_err(|e| e.to_string())?;
        // `--json` is the file itself, byte for byte what a release carries.
        if common.json {
            print!("{}", channels.text());
        } else {
            println!("{} {}", channels.project, channels.line());
        }
        return Ok(Answer::Yes);
    }
    let put_out = release
        .publish_channels(forge.as_ref())
        .map_err(|e| e.to_string())?;
    if common.json {
        print!("{}", put_out.channels.text());
    } else {
        println!("{} {}", put_out.channels.project, put_out.channels.line());
    }
    let told = match &put_out.on {
        None => "no stable release is out yet, and the list goes on the page of one".to_owned(),
        Some(on) if put_out.same => format!("{CHANNELS} on the page of {on} says it already"),
        Some(on) => format!("{CHANNELS} is on the page of {on}"),
    };
    say("channels", &told);
    Ok(if put_out.on.is_some() {
        Answer::Yes
    } else {
        Answer::No
    })
}

/// The remote the current branch follows, or `origin`, and its address.
fn remote_of(repo: &Repository) -> Result<(String, String), String> {
    match repo.upstream().map_err(|e| e.to_string())? {
        Some(upstream) => Ok((upstream.remote, upstream.url)),
        None => {
            let url = repo.remote_url("origin").map_err(|e| e.to_string())?.ok_or(
                "the current branch follows no remote and there is no `origin`: no forge to ask",
            )?;
            Ok(("origin".to_owned(), url))
        }
    }
}

/// The provider `release.toml` names, when the repository has one.
fn provider_of(repo: &Repository) -> Option<Provider> {
    Config::load(repo.workdir()?).ok().map(|c| c.ci.provider)
}

fn not_a_forge(remote: &str, url: &str) -> String {
    format!("`{remote}` ({url}) is not a repository on GitHub or Forgejo")
}

fn report_text(report: &Report) -> String {
    let mut out = Vec::new();
    let tag = report.tag.as_deref().unwrap_or("the next release");
    out.push(if report.released {
        format!("{} {tag} is out.", report.project)
    } else {
        format!("{} {tag} stopped.", report.project)
    });
    out.push(String::new());
    let width = report.steps.iter().map(|s| s.name.len()).max().unwrap_or(0);
    for step in &report.steps {
        out.push(format!(
            "  {:<7}  {:<width$}  {}",
            serde_word(&step.status),
            step.name,
            step.summary
        ));
        for detail in &step.details {
            out.push(format!("  {:<7}  {:<width$}    {detail}", "", ""));
        }
    }
    if let Some(step) = report.stopped() {
        out.push(String::new());
        out.push(format!("Stopped at {}: {}", step.name, step.summary));
    }
    out.join("\n")
}

fn verified_text(verified: &Verified) -> String {
    let mut out = vec![
        format!("{} {}", verified.project, verified.tag),
        String::new(),
    ];
    out.extend(check_lines(&verified.checks));
    out.push(String::new());
    let failing: Vec<&str> = verified
        .checks
        .iter()
        .filter(|c| c.status == Status::Fail)
        .map(|c| c.name)
        .collect();
    out.push(if failing.is_empty() {
        "Every shop window is in order.".to_owned()
    } else {
        format!("Not in order: {} fails.", failing.join(", "))
    });
    out.join("\n")
}

/// Checks one per line, their details under them.
fn check_lines(checks: &[Check]) -> Vec<String> {
    let width = checks.iter().map(|c| c.name.len()).max().unwrap_or(0);
    let mut out = Vec::new();
    for check in checks {
        out.push(format!(
            "  {:<4}  {:<width$}  {}",
            serde_word(&check.status),
            check.name,
            check.summary
        ));
        for detail in &check.details {
            out.push(format!("  {:<4}  {:<width$}    {detail}", "", ""));
        }
    }
    out
}

fn emit<T: Serialize + ?Sized>(
    json: bool,
    value: &T,
    text: fn(&T) -> String,
) -> Result<Answer, String> {
    let out = if json {
        serde_json::to_string_pretty(value).map_err(|e| e.to_string())?
    } else {
        text(value)
    };
    println!("{out}");
    Ok(Answer::Yes)
}

/// The files of one side of the working copy: what is staged, or what is not,
/// untracked files with it - each a change from nothing, as `git add` would
/// see it.
fn working_files(repo: &Repository, staged: bool) -> Result<Vec<FileChange>, String> {
    let mut status = repo.status().map_err(|e| e.to_string())?;
    if staged {
        return Ok(status.staged);
    }
    status.unstaged.append(&mut status.untracked);
    status.unstaged.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(status.unstaged)
}

/// The patches of the `files` `of` changed: every file, or the ones `paths`
/// names - a path that names none of them is an error, not an empty answer,
/// so a mistyped path is not taken for an unchanged file.
fn patches(
    repo: &Repository,
    of: &str,
    files: &[FileChange],
    paths: &[String],
    context: u32,
) -> Result<Vec<Patch>, String> {
    if let Some(missing) = paths
        .iter()
        .find(|path| !files.iter().any(|file| &file.path == *path))
    {
        return Err(format!("{of} did not change {missing}"));
    }
    files
        .iter()
        .filter(|file| paths.is_empty() || paths.contains(&file.path))
        .map(|file| {
            repo.diff(file)
                .map(|diff| diff.patch(context))
                .map_err(|e| e.to_string())
        })
        .collect()
}

fn short(id: &str) -> &str {
    &id[..id.len().min(7)]
}

fn refs_text(refs: &Refs) -> String {
    let mut lines: Vec<String> = refs.branches.iter().map(refs::branch_line).collect();
    for remote in &refs.remote_branches {
        lines.push(format!("  {} {}", short(&remote.target), remote.name));
    }
    lines.extend(refs.tags.iter().map(refs::tag_line));
    if lines.is_empty() {
        return "No refs yet".to_owned();
    }
    lines.join(
        "
",
    )
}

fn log_text(log: &Log) -> String {
    if log.commits.is_empty() {
        return "No commits yet".to_owned();
    }
    let mut lines: Vec<String> = log
        .commits
        .iter()
        .map(|commit| {
            // The date alone: the full time with its offset is in --json.
            let date = commit.author.time.get(..10).unwrap_or(&commit.author.time);
            format!(
                "{} {date} {}  {}",
                short(&commit.id),
                commit.author.name,
                commit.subject
            )
        })
        .collect();
    if log.truncated {
        lines.push(format!(
            "... more history; raise --limit (now {})",
            log.commits.len()
        ));
    }
    lines.join("\n")
}

fn plan_text(plan: &Plan) -> String {
    let mut out = Vec::new();
    let released = plan
        .released
        .as_ref()
        .map_or("nothing released".to_owned(), ToString::to_string);
    match &plan.proposed {
        Some(proposed) => {
            let step = proposed
                .bump
                .map(|b| format!(", a {} step", serde_word(&b)))
                .unwrap_or_default();
            let source = match proposed.source {
                Origin::Next => "an early build, from the branch `next`".to_owned(),
                source => format!("from the {}", serde_word(&source)),
            };
            out.push(format!(
                "{} {released} -> {}{step}, {source}",
                plan.project, proposed.version,
            ));
        }
        None => out.push(format!("{} {released} -> nothing to propose", plan.project)),
    }
    for stage in plan.stage.iter().chain(&plan.together) {
        out.push(format!("stage v{} \"{}\"", stage.version, stage.title));
    }
    out.push(String::new());

    out.extend(check_lines(&plan.checks));
    out.push(String::new());

    out.push("The run would".to_owned());
    let width = plan.would.iter().map(|w| w.step.len()).max().unwrap_or(0);
    let mut last = "";
    for would in &plan.would {
        let label = if would.step == last { "" } else { would.step };
        out.push(format!("  {label:<width$}  {}", would.what));
        last = would.step;
    }
    out.push(String::new());

    let failing: Vec<&str> = plan
        .checks
        .iter()
        .filter(|c| c.status == Status::Fail)
        .map(|c| c.name)
        .collect();
    if failing.is_empty() {
        out.push("Ready: nothing stands in the way.".to_owned());
    } else {
        out.push(format!("Not ready: {} fails.", failing.join(", ")));
    }
    out.join("\n")
}

/// The word a value serializes to, such as `minor` or `pass`: the text
/// output and the JSON name things the same.
fn serde_word<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(word)) => word,
        _ => String::new(),
    }
}
