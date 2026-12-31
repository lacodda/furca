//! The commands that make, move and take away names in the history - `branch`,
//! `checkout` and `tag`. Each is one call into the core, which decides what a
//! checkout means, which new branch follows what and what a deletion loses,
//! and has the system `git` do it (ADR 0022).
//!
//! A change prints a sentence for a person; for `--json`, the branch or tag
//! as it now is, read afresh - a handle reads the configuration once, when it
//! is opened, and what a branch follows is configuration.

use furca_core::{Branch, Deleted, Remotes, Repository, Switched, Tag, TagPushed};
use serde::Serialize;

use crate::reach::{NotPushed, Ticker};
use crate::{Answer, BranchCommand, Common, TagCommand, emit, line, open, say, short};

pub(crate) fn branch(command: Option<BranchCommand>, common: &Common) -> Result<Answer, String> {
    let Some(command) = command else {
        let branches = open(&common.repo)?
            .refs()
            .map_err(|e| e.to_string())?
            .branches;
        return emit(common.json, branches.as_slice(), branches_text);
    };
    let (common, name, said) = match command {
        BranchCommand::Create {
            common,
            name,
            from,
            checkout,
        } => {
            let repo = open(&common.repo)?;
            let said = if checkout {
                let to = repo.checkout_new(&name, &from).map_err(|e| e.to_string())?;
                let switched = repo.git().checkout(&to).map_err(|e| e.to_string())?;
                switched_text(&switched)
            } else {
                repo.git()
                    .branch_create(&name, &from)
                    .map_err(|e| e.to_string())?;
                // Read afresh: what it follows is configuration, which a
                // handle reads when it is opened.
                let made = branch_named(&open(&common.repo)?, &name)?;
                match made.upstream {
                    Some(upstream) => format!(
                        "Made {name} at {}, following {}.",
                        short(&made.target),
                        upstream.name
                    ),
                    None => format!("Made {name} at {}.", short(&made.target)),
                }
            };
            (common, name, said)
        }
        BranchCommand::Rename { common, from, to } => {
            open(&common.repo)?
                .git()
                .branch_rename(&from, &to)
                .map_err(|e| e.to_string())?;
            let said = format!("Renamed {from} to {to}.");
            (common, to, said)
        }
        BranchCommand::Delete {
            common,
            name,
            force,
            remote,
            all_remotes,
        } => {
            let from = match (remote, all_remotes) {
                (Some(remote), _) => Some(Remotes::Named(remote)),
                (None, true) => Some(Remotes::All),
                (None, false) => None,
            };
            return delete_branch(&common, &name, force, from);
        }
        BranchCommand::Follow {
            common,
            name,
            upstream,
        } => {
            open(&common.repo)?
                .git()
                .branch_follow(&name, Some(&upstream))
                .map_err(|e| e.to_string())?;
            let said = format!("{name} follows {upstream} now.");
            (common, name, said)
        }
        BranchCommand::Unfollow { common, name } => {
            open(&common.repo)?
                .git()
                .branch_follow(&name, None)
                .map_err(|e| e.to_string())?;
            let said = format!("{name} follows nothing now.");
            (common, name, said)
        }
    };
    if !common.json {
        println!("{said}");
        return Ok(Answer::Yes);
    }
    let branch = branch_named(&open(&common.repo)?, &name)?;
    emit(true, &branch, |_| String::new())
}

/// A branch that was deleted: the one here, as `--json` has always said it,
/// and beside it the ones on remotes.
#[derive(Serialize)]
struct BranchDeleted {
    /// The branch as it was here; nothing when only remotes had it.
    #[serde(flatten)]
    here: Option<Deleted>,
    /// The branches deleted on remotes, each by its name here: `origin/topic`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    remotes: Vec<Deleted>,
    /// Each remote it was not deleted on, and git's words for why.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    failed: Vec<NotPushed>,
}

/// Deletes the branch `name` here, and on the remotes `from` names. The one
/// here goes first: what keeps it - `HEAD`, another worktree - is found out
/// before anything is gone from where others see it.
fn delete_branch(
    common: &Common,
    name: &str,
    force: bool,
    from: Option<Remotes>,
) -> Result<Answer, String> {
    let repo = open(&common.repo)?;
    let refs = repo.refs().map_err(|e| e.to_string())?;
    let here = refs.branches.iter().any(|branch| branch.name == name);
    let known = |full: &String| refs.remote_branches.iter().any(|each| each.name == *full);
    let Some(from) = from else {
        if !here && let Ok((remote, branch)) = repo.there(name) {
            return Err(format!(
                "{name} is a branch on {remote}: `furca branch delete {branch} --remote {remote}` deletes it there"
            ));
        }
        let here = repo
            .git()
            .branch_delete(name, force)
            .map_err(|e| e.to_string())?;
        let deleted = BranchDeleted {
            here: Some(here),
            remotes: Vec::new(),
            failed: Vec::new(),
        };
        return emit(common.json, &deleted, deleted_branch_text);
    };

    let mut there: Vec<(String, String)> = repo
        .push_remotes(&from)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|remote| {
            let full = format!("{remote}/{name}");
            (remote, full)
        })
        .collect();
    if from == Remotes::All {
        there.retain(|(_, full)| known(full));
        if there.is_empty() && !here {
            return Err(format!(
                "there is no branch {name} here, nor on any remote as last fetched"
            ));
        }
    }
    let names: Vec<&str> = there.iter().map(|(_, full)| full.as_str()).collect();
    let lost = repo
        .only_on_both(here.then_some(name), &names)
        .map_err(|e| e.to_string())?;
    if lost > 0 && !force {
        let kept = furca_core::Error::Unmerged {
            branch: name.to_owned(),
            commits: lost,
        };
        return Err(kept.to_string());
    }

    // What goes with all of them has been counted: none is asked again alone.
    let mut deleted = BranchDeleted {
        here: None,
        remotes: Vec::new(),
        failed: Vec::new(),
    };
    if here {
        let gone = repo
            .git()
            .branch_delete(name, true)
            .map_err(|e| e.to_string())?;
        deleted.here = Some(gone);
    }
    let mut ticker = Ticker::new("branch");
    for (remote, full) in &there {
        let done = repo
            .git()
            .remote_branch_delete(full, true, &mut |progress| ticker.hear(remote, progress));
        ticker.clear();
        match done {
            Ok(gone) => deleted.remotes.push(gone),
            Err(error) => {
                say("branch", &format!("not deleted on {remote}"));
                deleted
                    .failed
                    .push(not_pushed(remote, format!("refs/heads/{name}"), &error));
            }
        }
    }
    emit(common.json, &deleted, deleted_branch_text)?;
    refused(&deleted.failed)
}

pub(crate) fn checkout(
    common: &Common,
    branch: Option<String>,
    detach: Option<String>,
) -> Result<Answer, String> {
    let repo = open(&common.repo)?;
    let to = match (branch, detach) {
        (_, Some(revision)) => repo.checkout_detached(&revision),
        (Some(name), None) => repo.checkout_of(&name),
        (None, None) => return Err("name the branch to check out, or --detach a commit".into()),
    }
    .map_err(|e| e.to_string())?;
    let switched = repo.git().checkout(&to).map_err(|e| e.to_string())?;
    emit(common.json, &switched, switched_text)
}

/// What `tag delete` did, for `--json`.
#[derive(Serialize)]
struct TagDeleted {
    /// The tag as it was here; `null` when only the remotes had it.
    deleted: Option<Deleted>,
    /// Each remote it was taken away from.
    remotes: Vec<TagPushed>,
    /// Each remote it was not, and git's words for why.
    failed: Vec<NotPushed>,
}

/// What `tag push` did, for `--json`.
#[derive(Serialize)]
struct TagPushes {
    tag: String,
    pushed: Vec<TagPushed>,
    failed: Vec<NotPushed>,
}

pub(crate) fn tag(command: Option<TagCommand>, common: &Common) -> Result<Answer, String> {
    let Some(command) = command else {
        let tags = open(&common.repo)?.refs().map_err(|e| e.to_string())?.tags;
        return emit(common.json, tags.as_slice(), tags_text);
    };
    match command {
        TagCommand::Create {
            common,
            name,
            target,
            message,
        } => {
            open(&common.repo)?
                .git()
                .tag(&name, &target, message.as_deref())
                .map_err(|e| e.to_string())?;
            let tag = open(&common.repo)?
                .refs()
                .map_err(|e| e.to_string())?
                .tags
                .into_iter()
                .find(|tag| tag.name == name)
                .ok_or_else(|| format!("git made {name}, and it is not here"))?;
            emit(common.json, &tag, |tag| {
                format!("Tagged {} {}.", short(&tag.target), tag_words(tag))
            })
        }
        TagCommand::Delete {
            common,
            name,
            remote,
            all_remotes,
        } => {
            let repo = open(&common.repo)?;
            let from = match (remote, all_remotes) {
                (Some(remote), _) => repo.push_remotes(&Remotes::Named(remote)),
                (None, true) => repo.push_remotes(&Remotes::All),
                (None, false) => Ok(Vec::new()),
            }
            .map_err(|e| e.to_string())?;
            let mut remotes = Vec::new();
            let mut failed = Vec::new();
            let mut ticker = Ticker::new("tag");
            for remote in &from {
                let done = repo
                    .git()
                    .push_tag_delete(remote, &name, &mut |progress| ticker.hear(remote, progress));
                ticker.clear();
                match done {
                    Ok(gone) => remotes.push(gone),
                    Err(error) => {
                        say("tag", &format!("not taken away from {remote}"));
                        failed.push(not_pushed(remote, format!("refs/tags/{name}"), &error));
                    }
                }
            }
            // A tag only a remote has is taken away from there, and from here
            // there is nothing to take.
            let here = repo
                .refs()
                .map_err(|e| e.to_string())?
                .tags
                .iter()
                .any(|tag| tag.name == name);
            let deleted = if here || from.is_empty() {
                Some(repo.git().tag_delete(&name).map_err(|e| e.to_string())?)
            } else {
                None
            };
            let answer = TagDeleted {
                deleted,
                remotes,
                failed,
            };
            emit(common.json, &answer, tag_deleted_text)?;
            refused(&answer.failed)
        }
        TagCommand::Push {
            common,
            name,
            remote,
            all_remotes,
        } => {
            let repo = open(&common.repo)?;
            let to = match (remote, all_remotes) {
                (Some(name), _) => Remotes::Named(name),
                (None, true) => Remotes::All,
                (None, false) => Remotes::Default,
            };
            let remotes = repo.push_remotes(&to).map_err(|e| e.to_string())?;
            let mut answer = TagPushes {
                tag: name.clone(),
                pushed: Vec::new(),
                failed: Vec::new(),
            };
            let mut ticker = Ticker::new("tag");
            for remote in &remotes {
                let done = repo
                    .git()
                    .push_tag(remote, &name, &mut |progress| ticker.hear(remote, progress));
                ticker.clear();
                match done {
                    Ok(pushed) => answer.pushed.push(pushed),
                    Err(error) => {
                        say("tag", &format!("not to {remote}"));
                        answer
                            .failed
                            .push(not_pushed(remote, format!("refs/tags/{name}"), &error));
                    }
                }
            }
            emit(common.json, &answer, tag_pushes_text)?;
            refused(&answer.failed)
        }
    }
}

/// A run on remotes, as the exit status says it: every one took it, or not.
fn refused(failed: &[NotPushed]) -> Result<Answer, String> {
    if failed.is_empty() {
        return Ok(Answer::Yes);
    }
    let names: Vec<&str> = failed.iter().map(|f| f.remote.as_str()).collect();
    Err(format!("not done on {}", names.join(", ")))
}

fn not_pushed(remote: &str, to: String, error: &furca_core::Error) -> NotPushed {
    NotPushed {
        remote: remote.to_owned(),
        to,
        error: error.to_string(),
    }
}

/// The branch `name` as it is now.
fn branch_named(repo: &Repository, name: &str) -> Result<Branch, String> {
    repo.refs()
        .map_err(|e| e.to_string())?
        .branches
        .into_iter()
        .find(|branch| branch.name == name)
        .ok_or_else(|| format!("there is no branch {name} here"))
}

/// A local branch on one line: `*` for the one `HEAD` is on, its commit, its
/// name, and what it follows with how far apart the two are.
pub(crate) fn branch_line(branch: &Branch) -> String {
    let mark = if branch.head { '*' } else { ' ' };
    let upstream = match &branch.upstream {
        None => String::new(),
        Some(tracking) => match line::sync(tracking).as_str() {
            "up to date" => format!(" -> {}", tracking.name),
            sync => format!(" -> {} ({sync})", tracking.name),
        },
    };
    format!("{mark} {} {}{upstream}", short(&branch.target), branch.name)
}

/// A tag among the other refs on one line: its commit and its name.
pub(crate) fn tag_line(tag: &Tag) -> String {
    format!("  {} tag: {}", short(&tag.target), tag.name)
}

/// A tag's name, and `annotated` for one with a message of its own.
fn tag_words(tag: &Tag) -> String {
    if tag.annotated {
        format!("{} (annotated)", tag.name)
    } else {
        tag.name.clone()
    }
}

fn branches_text(branches: &[Branch]) -> String {
    if branches.is_empty() {
        return "No branches yet".to_owned();
    }
    branches
        .iter()
        .map(branch_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn tags_text(tags: &[Tag]) -> String {
    if tags.is_empty() {
        return "No tags".to_owned();
    }
    tags.iter()
        .map(|tag| format!("{} {}", short(&tag.target), tag_words(tag)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn switched_text(switched: &Switched) -> String {
    let at = switched.commit.as_deref().map(short).unwrap_or("no commit");
    match (&switched.branch, &switched.upstream) {
        (None, _) => format!("HEAD is on {at}, on no branch."),
        (Some(branch), Some(upstream)) if switched.created => {
            format!("Checked out {branch}, a new branch at {at} following {upstream}.")
        }
        (Some(branch), None) if switched.created => {
            format!("Checked out {branch}, a new branch at {at}.")
        }
        (Some(branch), _) => format!("Checked out {branch} at {at}."),
    }
}

fn deleted_branch_text(deleted: &BranchDeleted) -> String {
    let gone = |deleted: &Deleted, after: [&str; 2]| {
        let was = format!(
            "Deleted {}, which was at {}",
            deleted.name,
            short(&deleted.target)
        );
        match deleted.lost {
            0 => format!("{was}."),
            1 => format!("{was}; the 1 commit only it held {}.", after[0]),
            lost => format!("{was}; the {lost} commits only it held {}.", after[1]),
        }
    };
    let mut out = Vec::new();
    if let Some(here) = &deleted.here {
        out.push(gone(
            here,
            [
                "went with it, and git's reflog keeps it a while",
                "went with it, and git's reflog keeps them a while",
            ],
        ));
    }
    // git drops the reflog of a remote-tracking branch with the branch: the
    // commit it was at is all there is to find them by.
    for each in &deleted.remotes {
        out.push(gone(each, ["is on no branch now", "are on no branch now"]));
    }
    for failed in &deleted.failed {
        out.push(format!(
            "Not deleted on {}: {}",
            failed.remote, failed.error
        ));
    }
    out.join("\n")
}

fn tag_deleted_text(deleted: &TagDeleted) -> String {
    let mut out = Vec::new();
    if let Some(here) = &deleted.deleted {
        out.push(format!(
            "Deleted {}, which was at {}.",
            here.name,
            short(&here.target)
        ));
    }
    for gone in &deleted.remotes {
        out.push(format!("Taken away from {}.", gone.remote));
    }
    for failed in &deleted.failed {
        out.push(format!(
            "Not taken away from {}: {}",
            failed.remote, failed.error
        ));
    }
    out.join("\n")
}

fn tag_pushes_text(pushes: &TagPushes) -> String {
    let mut out = Vec::new();
    for pushed in &pushes.pushed {
        out.push(format!("Pushed {} to {}", pushed.tag, pushed.remote));
    }
    for failed in &pushes.failed {
        out.push(format!("Not pushed to {}: {}", failed.remote, failed.error));
    }
    out.join("\n")
}
