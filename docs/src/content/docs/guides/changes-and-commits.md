---
title: Changes and commits
description: The working copy in the window, kept up to date as files are saved - staging files, hunks and lines, discarding, writing the commit from its parts, and the stash.
---

**Local changes** is where a commit is made: what differs from `HEAD`, what of it goes
in, and the message that says why.

## Local changes

**Local changes** (<kbd>Ctrl</kbd>+<kbd>L</kbd>; <kbd>Ctrl</kbd>+<kbd>H</kbd> goes
back to the history) shows what differs from `HEAD`, kept up to date as files are
saved. Nothing needs refreshing: save a file in your editor and its row and its
open change follow in a moment.

![Local changes: the lists of the working copy on the left, and under them the commit to make; on the right the change of the file chosen, side by side, with Stage hunk and Discard hunk above each hunk, and two lines picked by their numbers - one removed, one added - with Stage lines and Discard lines in the header](../../../assets/window-changes.png)

| List | What it holds |
| --- | --- |
| **Conflicted** | Paths a merge, a cherry-pick, a revert, a rebase or a stash left unresolved, and how the two sides disagree. Choosing one opens it [to resolve](/furca/guides/merging-and-rebasing/#merging-and-conflicts). |
| **Staged** | What the next commit would change. |
| **Not staged** | What the index does not have. A file both staged and changed again is in both lists, and each shows its own change. |
| **Untracked** | Files git does not track and does not ignore, each on its own. |

The lists are one control, as the left column is: <kbd>Tab</kbd> reaches it once
and the arrows move through all of them. A row says what a commit's file says -
how it changed, its lines, and **BIN**, **LFS** or **SUB** with a size for a file
with no lines - and the warning on a binary comes while it can still be left out of
the commit. What a file holds is read just after the list arrives, so a change
across thousands of files lists them at once and fills in. The window is given
the first thousand rows of each list and says how many more there are;
[`furca status`](/furca/reference/status/) prints them all.

On the right is the change of the chosen file, drawn as a commit's is, against
what is on disk: a file is compared as `git add` would take it, so with
`core.autocrlf` on, a checkout's `\r\n` is no change. It keeps your place when
the file is saved again. A file staged in a terminal moves to the other list with
the choice following it; one that has gone from every list hands over to the row
now in its place.

What git ignores never wakes the list, so a build in an ignored folder costs
nothing. See
[ADR 0014](https://github.com/lacodda/furca/blob/main/docs/adr/0014-the-status-is-kept-by-the-paths-a-watcher-names.md).

Only the tab in front is watched; the others are read when they come forward. A
working tree that cannot be watched - on Linux, one past the system's limit of
inotify watches, where each folder takes one and what git ignores takes none - is
read when the window gets the focus, and the foot of the window says so. See
[ADR 0016](https://github.com/lacodda/furca/blob/main/docs/adr/0016-on-linux-the-folders-are-walked.md).

## Committing

Staging goes through your own `git`, 2.25 or later, one command at a time, so the
index is never something only furca understands. Every row moves across with the button at its
edge, or <kbd>Space</kbd> with the keyboard on it: to **Staged** from the other two
lists, and back. A folder moves what is under it in that list, and a list's own
row moves all of it, however long it is. A file staged as a rename takes its old
path back with it. The next file down the list is then the one on show, so a list
is gone through with one key.

A file changed in place has a bar above each change, with **Stage hunk**, or
**Unstage hunk** in **Staged**. Only that hunk moves, byte for byte, whatever the
file's encoding and line endings. If the file has moved on since it was drawn, git
refuses the patch and nothing changes: the change on the screen is read again and
you press again. Added and deleted files are one hunk, which their row moves.

### Lines

Less than a hunk is a few of its lines. Click a changed line's number to pick it,
drag over the numbers to pick a run of them, and <kbd>Shift</kbd>+click to pick
from the last one pressed; clicking a picked line lets it go. In **Inline** a
removed line has no number of its own, and is picked by clicking the line itself.
A picked line carries the accent from its number across its text, and the header
says how many are picked, with **Stage lines** (**Unstage lines** in **Staged**),
**Discard lines** and a button that lets them all go. **Absorb…**, there and on a
hunk's bar, puts them into a commit already made instead: see
[absorbing](/furca/guides/merging-and-rebasing/#rebasing-squashing-and-absorbing).

Each line goes where it stood: picking the removal of one line and the addition
that replaced it changes that line and leaves the rest of the hunk as it was. A
removed line left out stays; an added line left out is not added. The lines go
through `git apply` as a hunk does, so a file that moved on since is refused, and
picks the file no longer has are let go when it is read again.

The keyboard picks lines too: <kbd>Tab</kbd> into the change, walk its changed
lines with the arrows, <kbd>Space</kbd> picks, <kbd>Enter</kbd> stages and
<kbd>A</kbd> absorbs - see
[picking lines without a pointer](/furca/guides/the-keyboard/#picking-lines-without-a-pointer).

### Discarding

**Discard hunk**, **Discard lines**, and the button beside a row's
**Stage** put a change back as the index has it, so what is staged stays. In
**Untracked** the same button deletes the file. A folder discards what is under it
in that list, and a list's own row discards all of it. <kbd>Delete</kbd> does the
same with the keyboard on a row.

Nothing keeps a change that was never staged, committed or stashed, so the window
asks first and says what goes; a click beside the question does nothing, and
<kbd>Esc</kbd> keeps it. The work is git's: `git restore --worktree` for a file,
`git clean` for an untracked one and `git apply` for lines, which reads and writes
the file through the same filters and line endings as a checkout. See
[ADR 0020](https://github.com/lacodda/furca/blob/main/docs/adr/0020-lines-a-discard-and-the-stash-go-through-git.md).

### The commit

Under the lists is the commit to make: its type, scope and description, a body, and
**Breaking** for the `!` of a Conventional Commit. <kbd>Ctrl</kbd>+<kbd>G</kbd> goes
to the description from any view. <kbd>Ctrl</kbd>+<kbd>Enter</kbd>
commits from anywhere in **Local changes**, and <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Enter</kbd>
commits and pushes the branch as **Push** does. The author, signing and hooks are your git's, as in a terminal.

| | What it says |
| --- | --- |
| **Your commit-msg hook** | Your hook is asked each time typing pauses, the one `git commit` will run, wherever `core.hooksPath` puts it, and what it refuses is shown in its own words. This needs git 2.36; on an older one the hook is heard when you commit. |
| **The message** | It is read with the parser the [release engine](/furca/reference/release/) reads commits by: not Conventional, an unknown type, a long subject, a final full stop, another language. All of it is advice. **No type** writes a subject as you typed it, for a repository that does not use the convention. |
| **What is staged** | Line endings that changed, which read as every line changed; files of 5 MB or more that are not in git LFS; an assistant's files. See [`furca doctor`](/furca/reference/doctor/). |

What you typed and did not commit is there when the window opens again, for each
repository apart. An amend is not kept: by then the last commit may be another.

The button stops only at what git would refuse: nothing staged, no description, a
merge left unresolved. It also stops while a release is running in this repository,
from a terminal or a window, since whatever is staged goes into the release's
commit.

**Amend** fills the form from the last commit, and what is staged goes into it;
leaving the box again brings back what you had typed. It warns when that commit has
been pushed, because amending rewrites what others may already have.

**Draft** asks [Claude Code](https://claude.com/claude-code) for a message, when its
CLI is on this machine; without it there is no button. Nothing is sent until you
press it, and then what is staged goes to your own CLI, under your own session. Its
draft lands in the form to read and change, and it commits nothing. It is off while
the form holds something you typed. See
[ADR 0019](https://github.com/lacodda/furca/blob/main/docs/adr/0019-a-commit-is-made-by-git-and-judged-by-its-hook.md).

## Stashing

**Stash** above the history puts every change away - what is staged, what is not,
and untracked files - with a message to know it by, and leaves the working tree as
`HEAD` has it. It is `git stash push --include-untracked`, and off when there is
nothing to put away. Where the bar is short it is its icon alone.

![A stash entry chosen in the left column: under the graph, its message and parents, a bar with Apply, Pop and Drop, and the file it put away with its change](../../../assets/window-stash.png)

Choosing an entry in **Stashes** opens it under the graph as a commit is opened,
with what it holds against the commit it was made on: the files that were tracked,
and the untracked ones it put away as added. Over its files is what can be done to
it:

| | What it does |
| --- | --- |
| **Apply** | Applies it to the working tree and keeps it. |
| **Pop** | Applies it and drops it. |
| **Drop** | Drops it without applying it, once you have said so. |

A change that meets one the working tree has is a conflict, left in the file to be
resolved as git leaves it, and git's own words say where; a pop that met one keeps
the entry. An entry is named by its place, `stash@{1}`, and checked against the
commit the window read before anything is done to it: one made or dropped since in
a terminal moves every entry after it, and the window refuses rather than act on
another.
