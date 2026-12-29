# 0029 — A release goes out from the commit that was pushed

Date: 2026-12-29
Status: Accepted. Amends ADR 0007: a resume no longer takes `HEAD`.

## Context

ADR 0007 had `resume` push `HEAD` and wait for CI on it, because the fix of a red CI is a new commit. Between a release commit and its green CI there is an hour, though, and work goes on in it. In December a release commit lost its machine and passed when it was started again; by then the branch had the next version's commits. `resume` first asked for them to be pulled, and then would have tagged the last of them - a release with half of another in it, and a changelog that did not say so. The tag was set by hand and the checkpoint edited.

The same month two repositories began to release in one pass: their CI checks the release commit, builds from it, and tags it itself. `furca release run` found the tag on the remote and made one of its own beside it, another object with the same name, which `git fetch --tags` then refuses to replace.

And a release was tagged whose workflow could not pass on that tag. It could only be carried on, not left: the checkpoint had to be moved aside by hand.

## Decision

- **What was pushed is the release.** `resume` stays with the commit it pushed while CI is running on it, passed, or had no machine. A newer commit takes its place only when CI failed on it, was cancelled, or never ran - the cases a commit mends. Where the branch is by then, here or on the remote, is not asked.
- **A standing tag is the answer.** If the remote has the release's tag on a commit that holds the release commit, that commit is the release, and the tag is fetched. One tag object, in one place. On a commit that does not hold it, the tag is somebody else's, and the run stops as before: a tag is never moved.
- **A CI that sets the tag is recognised, not declared.** A job that may write to the repository and pushes to `refs/tags/` or makes a release page is one that releases. A key in `release.toml` would say the same thing twice, and every older reader of that file refuses a key it does not know. When such a CI passes and there is no tag, that is a stop: furca does not set one behind its back.
- **A release can be given up.** `furca release abandon` deletes the draft of the page, tells the record, and removes the checkpoint. The tag stays and its number is spent; nothing a registry holds is taken back, because it cannot be. Refused once the release is out whole.

## Consequences

**Positive.** Work on the branch does not wait for the release, and cannot get into it. A resume can be made from any branch and after any push. A one-pass release needs no step by hand after it.

**Negative.** A person who wants a commit made after the release commit to be in the release while CI is still running on it has to stop that run first. Recognising the one-pass workflow reads shell inside YAML: one that tags through an action of its own is not seen, and furca then sets the tag itself, on the same green commit, as it always did.
