---
title: Merging and rebasing
description: Merge, cherry-pick and revert in the window, resolve a conflict in three panes, and rebase, reorder, squash or absorb commits - with the way back from each.
---

Two lines of work brought together, and commits put in order before anyone sees them.
What stops halfway says so above the graph, and goes on or aborts from there.

## Merging and conflicts

**Merge … into …** from the menu of a branch, a remote branch, a tag or a commit
asks first, with the one choice git leaves open: **Always make a merge commit**,
even where the current branch only has to move along to what it merges. git merges
with its own message - `Merge branch 'feature/retry'` - and your hooks run.
**Cherry-pick** puts a commit's change onto the current branch as a new commit with
its own message; **Revert** makes a new commit that undoes one. A merge commit is
picked or reverted against its first parent: what it brought into the line it was
merged into. Each asks first, and says what the new commit will be.

One that meets a conflict has not failed: it stops halfway, and a bar across the top
says so until it is done - what it is bringing in, how many files are still in
conflict, and the way on. **Resolve** opens them in Local changes. **Continue**
makes the commit with the message git wrote, once nothing is left in conflict, and
goes on with the next commit of a pick or a rebase; **Skip** leaves out the commit it
stopped at; **Abort** puts everything back as it was before it began, after a
question. The bar is there for an operation begun anywhere - a merge in a terminal,
a pull that rebased and stopped - and no other merge, pick or revert begins while it
is. While one is halfway the commit form starts from the message git wrote for it -
`Merge branch 'feature/retry'`, the message of the commit a rebase stopped at - when
nothing is typed in it. If your `commit-msg` hook refuses that message, change it
there and commit: that finishes the merge too.

![A merge halfway: the bar says Merging feature/retry into main, 2 files in conflict, with Abort and Continue; Local changes lists the two files, and the resolver shows our file and theirs above, level, with the conflicting line marked in each, and under them the result - the first conflict resolved, the second still written out between git's markers, with Ours, Theirs, Both and Base over it](../../../assets/window-conflicts.png)

A file in conflict opens in three panes. Above, **Ours** - the current branch - and
**Theirs** - what is being brought in - are kept level, the lines that conflict
marked in each. Below is the **Result**, the file being written: everything that
goes in on its own is already in - a change only one side made, a change both made
alike - and each conflict is written out between git's markers, with the common
ancestor's lines between them, as a file git left looks. A bar over each conflict
takes **Ours**, **Theirs**, **Both** - ours, then theirs - or **Base**, the ancestor's
lines, neither change; the arrows go from one conflict to the next in all three
panes, and **Every one left** takes a side for all that remain. The result is an
editor: type into it, and <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes back a choice as it does a
keystroke. A conflict is resolved once no markers are left in it, and
**Save and stage** writes the file - through your repository's filters and line
endings - and stages it, and it leaves the list.

The conflicts are read from what git keeps of the three versions, not from the
markers in the file, so the resolver is the same whatever `merge.conflictStyle`
says. A file one side deleted, or one that is not text, is taken whole: the pane says
what each side has, with a button for each - keep this file, or delete it. **Mark
resolved as it is** stages the file as the working tree has it, edited by hand or in
another editor; it asks first while git's markers are still in it. A file whose
markers are already gone says so, since resolving it here would write over what was
done elsewhere. See
[ADR 0023](https://github.com/lacodda/furca/blob/main/docs/adr/0023-an-operation-halfway-is-a-state-and-a-conflict-is-read-from-its-stages.md).

## Rebasing, squashing and absorbing

**Rebase … onto …** from the menu of a branch, a remote branch, a tag or a commit
replays the commits the current branch has and the other does not on top of it, one
by one, and moves the branch there. It asks first. Changes not committed are put
away and brought back after, by git's own autostash. A rebase that meets a conflict
stops halfway like a merge: the bar says which step of how many it stopped at, the
files open in the resolver - where **Ours** is the new base and **Theirs** the commit
being replayed - and **Continue**, **Skip** and **Abort** go on from there.

**Rebase interactively from …** on a commit of the current branch opens that commit
and every one after it as a list, oldest first, the way git replays them:

![The rebase dialog: five commits of main as rows, each with a grip to drag it by, what becomes of it - Pick, Reword, Squash, Fixup or Drop - its short id and its subject; one commit has been moved up, one is reworded, with its message open to edit under it, one is dropped and struck through, one is fixed up; the foot says 3 commits will be left of 5, with Cancel and Rebase](../../../assets/window-rebase.png)

| What becomes of a commit | |
| --- | --- |
| **Pick** | Replayed as it is. |
| **Reword** | Replayed under another message, which opens under the row to edit. Your hooks judge it as they judge any commit. |
| **Squash** | Folded into the commit above it, their two messages one after the other. |
| **Fixup** | Folded into the commit above it, its own message left out. |
| **Drop** | Left out. |

Drag a row by its grip to another place, or move it with the up and down arrows
while the grip has the focus. The foot says how many commits will be left, and
**Rebase** stays off while the list says nothing new, or while the first commit is
set to fold into a commit that is not there. Commits the branch's upstream has
already are marked **pushed**: rewriting them parts the branch from what was pushed,
and the next push has to force it. A range with a merge in it is not offered a plan
- a rebase would replay what the merge brought in commit by commit and leave the
merge out - so rebase the commits after it.

**Squash down to …** makes one commit of the commit you chose and every commit after
it, in one step: the dialog starts from their messages one after another, to edit.
Nothing can conflict - the one commit holds exactly what the branch held - and it
keeps the first commit's author. It waits while something is staged, which would
otherwise go into the commit unasked.

**Absorb** puts a change into a commit that is already made, as if it had been made
with it - a typo found two commits later, a line that belongs with an earlier fix:

- on a hunk's bar in [Local changes](/furca/guides/changes-and-commits/#lines), or beside **Stage lines** once lines are
  picked, **Absorb…** asks which commit. The list is the line of commits the branch
  came by, newest first, with the ones that **changed this file** marked and the
  newest of them chosen;
- **Absorb what is staged into …** in a commit's menu takes everything staged.

Only what you named goes in: other staged changes stay staged, and what is not
staged stays in the working tree. The commits after it are replayed on the result.
If the change does not fit that commit, or a later commit does not replay over it,
nothing is changed and the window says so - an absorb never leaves a rebase halfway.

After any step that moves the branch - a rebase, a squash, an absorb, a cherry-pick,
a merge - the graph goes to the commit the branch is on now. See
[ADR 0024](https://github.com/lacodda/furca/blob/main/docs/adr/0024-a-rebase-is-given-its-plan-and-a-rewrite-in-place-happens-whole.md).
