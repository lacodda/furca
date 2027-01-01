---
title: The keyboard
description: The command palette - commands, branches, tags, commits and files behind one key - picking the lines of a change without a pointer, walking a line back through its changes, and every key the window answers to.
---

Everything the window does from a key is one table in its source: the key that
runs a command, the hint beside it in the palette and the row for it in the
sheet <kbd>?</kbd> opens are read from the same row, and this page is held to
that table by a test, so none of them can say a different key. The keys follow
[Fork](https://git-fork.com) where Fork has one for the same thing, so a hand
used to Fork finds them where it expects.

On a Mac, <kbd>Ctrl</kbd> on this page is <kbd>⌘</kbd>, except in
<kbd>Ctrl</kbd>+<kbd>Tab</kbd>, which is the control key there too. The keys are
read by their place on the keyboard, so they work on any layout.

## The palette

<kbd>Ctrl</kbd>+<kbd>K</kbd> or <kbd>Ctrl</kbd>+<kbd>P</kbd> opens the palette:
one field, and under it what it finds as you type.

| | What it finds |
| --- | --- |
| **Commands** | Everything the window can do now, with its key beside it. A command that cannot run - Pull with no upstream, Commit with nothing staged - is not listed. |
| **Branches and tags** | Unasked, the local branches; once you type, the remote branches and the tags too. Enter shows the commit it points at in the history. |
| **Changed files** | The files of the working copy, in every list. Enter opens the file's change in **Local changes**. |
| **Files of the commit** | The files of the commit chosen in the history, once you type. Enter opens the file's change under it. |
| **Commits** | What the history search finds - the words of a subject, an author, the start of an id - up to thirty. Enter shows the commit. It is a search of its own: the one in the history's search field is left as it was. |

A command that needs a branch - **Check out a branch**, **Merge a branch**,
**Rebase onto a branch**, **Delete a branch** - asks for it in the palette, and
the answer opens the same dialog the left column's menu does, which says what
will happen before it does. **New branch** and **New tag** start at the commit
chosen in the history, or at `HEAD` when the history is not on show. A command
that moves the focus - Search the history, say - puts it where it belongs once
the palette has closed.

## Picking lines without a pointer

In **Local changes**, <kbd>Tab</kbd> into the change of a file - or click one of
its line numbers - and a cursor stands on a changed line. It walks only the lines
that can be picked: each hunk's removed lines, then its added ones, in the same
order whether the change is drawn **Split** or **Inline**, so a key does the same
thing in both.

| | |
| --- | --- |
| Arrows | Move the cursor a changed line; with <kbd>Shift</kbd>, stretch it over the lines it passes. |
| <kbd>Ctrl</kbd> and an arrow | Take the whole of the next hunk, or the one before - from the list of files as well, which is the short way in. |
| <kbd>Space</kbd> | Pick the lines under the cursor - or let them go, when all of them are picked. |
| <kbd>Enter</kbd> | Stage the picked lines - unstage them, in **Staged** - or, with none picked, the lines under the cursor. |
| <kbd>A</kbd> | [Absorb](/furca/guides/merging-and-rebasing/#rebasing-squashing-and-absorbing) the same lines into a commit already made, once the window has asked which. |
| <kbd>Delete</kbd> | Discard the same lines, once the window has asked. |
| <kbd>Esc</kbd> | Let the picked lines go. |

Once lines are staged, the file is read again and the cursor stays where it was
in the walk, so the next line is the one under it: <kbd>Enter</kbd>,
<kbd>Enter</kbd>, <kbd>Enter</kbd> stages a change line by line, and
<kbd>Ctrl</kbd>+<kbd>↓</kbd> then <kbd>Enter</kbd> stages it hunk by hunk.
<kbd>Ctrl</kbd>+<kbd>L</kbd> goes back to the list of files, and
<kbd>Ctrl</kbd>+<kbd>G</kbd> on to the commit's subject. The
lines go to git as the [mouse's picks do](/furca/guides/changes-and-commits/#lines).

The change of a file in a commit is only read, so there is nothing to pick in it
and its text takes a caret instead. <kbd>Ctrl</kbd>+<kbd>↓</kbd> and
<kbd>Ctrl</kbd>+<kbd>↑</kbd> take the caret to the next hunk and the one before,
from wherever it stands. They answer in the graph and in the lists beside the
change too, so a commit is read without leaving them: an arrow to the commit,
<kbd>Ctrl</kbd>+<kbd>↓</kbd> through what it changed.

## Every key

A key that acts on a part of the window - copying a commit, the lines of a
change, committing - answers while the focus is in that part. The rest answer
anywhere, a field included, when the key is one a field has no use for.

### Window

**Zoom back to 100%** has no key, as <kbd>Ctrl</kbd>+<kbd>0</kbd> goes to `HEAD`:
it is run from the palette, or with the percentage the status line shows while
the window is zoomed.

| Keys | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>K</kbd>, <kbd>Ctrl</kbd>+<kbd>P</kbd> | Command palette |
| <kbd>?</kbd> | Keyboard shortcuts |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>C</kbd> | Open a terminal in the repository |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>O</kbd> | Open the repository in the file manager |
| <kbd>Ctrl</kbd>+<kbd>=</kbd>, <kbd>Ctrl</kbd>+<kbd>+</kbd> | Zoom in |
| <kbd>Ctrl</kbd>+<kbd>-</kbd> | Zoom out |

### Tabs

| Keys | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | Open a repository |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | Reopen the tab closed last |
| <kbd>Ctrl</kbd>+<kbd>W</kbd> | Close the tab |
| <kbd>Ctrl</kbd>+<kbd>Tab</kbd> | Next tab |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd> | Previous tab |
| <kbd>Ctrl</kbd>+<kbd>1</kbd> | First tab |
| <kbd>Ctrl</kbd>+<kbd>2</kbd> | Second tab |
| <kbd>Ctrl</kbd>+<kbd>3</kbd> | Third tab |
| <kbd>Ctrl</kbd>+<kbd>4</kbd> | Fourth tab |
| <kbd>Ctrl</kbd>+<kbd>5</kbd> | Fifth tab |
| <kbd>Ctrl</kbd>+<kbd>6</kbd> | Sixth tab |
| <kbd>Ctrl</kbd>+<kbd>7</kbd> | Seventh tab |
| <kbd>Ctrl</kbd>+<kbd>8</kbd> | Eighth tab |
| <kbd>Ctrl</kbd>+<kbd>9</kbd> | Last tab |

### Views

| Keys | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | Show the changes |
| <kbd>Ctrl</kbd>+<kbd>H</kbd> | Show the history |
| <kbd>Ctrl</kbd>+<kbd>R</kbd> | Show the release |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> | Show or hide the commit's details |
| <kbd>Ctrl</kbd>+<kbd>J</kbd> | Show or hide the console |
| <kbd>F5</kbd> | Read the repository again |

### History

| Keys | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Search the history |
| <kbd>Ctrl</kbd>+<kbd>0</kbd> | Go to HEAD |
| <kbd>Ctrl</kbd>+<kbd>C</kbd> | Copy the commit id |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd> | Copy the short id and subject |

### File history and blame

**Show the history of a file** and **Blame a file** have no key: they are run
from the palette, or from **History** and **Blame** above a file's change. The
keys below answer while the focus is in the file's view; the two that act on a
line act on the one under the cursor in the blame.

| Keys | |
| --- | --- |
| <kbd>Alt</kbd>+<kbd>←</kbd> | Back to where the file was |
| <kbd>Alt</kbd>+<kbd>→</kbd> | Forward again |
| <kbd>Alt</kbd>+<kbd>Enter</kbd> | Show the change that made the line |
| <kbd>Alt</kbd>+<kbd>↓</kbd> | Blame the file before that change |

### Remote

| Keys | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> | Fetch |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> | Pull |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> | Push |

### Branches

**Merge a branch**, **Rebase onto a branch** and **Delete a branch** have no key:
they are run from the palette, or from the left column's menu.

| Keys | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>B</kbd> | Check out a branch |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd> | New branch |
| <kbd>F2</kbd> | Rename the current branch |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd> | New tag |

### Worktrees and submodules

**Open a worktree**, **Remove a worktree** and **Update every submodule** have no
key: they are run from the palette, or from the left column's menu.

| Keys | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> | Start a task in its own worktree |

### Changes

**Stage everything** and **Unstage everything** are run from the palette.

| Keys | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd> | Stash the changes |
| <kbd>Ctrl</kbd>+<kbd>G</kbd> | Write the commit's subject |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd> | Commit |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Enter</kbd> | Commit and push |

### Lines of a change

| Keys | |
| --- | --- |
| <kbd>↓</kbd> | Next changed line |
| <kbd>↑</kbd> | Previous changed line |
| <kbd>Shift</kbd>+<kbd>↓</kbd> | Take in the next line |
| <kbd>Shift</kbd>+<kbd>↑</kbd> | Take in the line before |
| <kbd>Ctrl</kbd>+<kbd>↓</kbd> | Next hunk |
| <kbd>Ctrl</kbd>+<kbd>↑</kbd> | Previous hunk |
| <kbd>Space</kbd> | Pick the lines, or let them go |
| <kbd>Enter</kbd> | Stage or unstage the lines |
| <kbd>A</kbd> | Absorb the lines into a commit |
| <kbd>Delete</kbd> | Discard the lines |
| <kbd>Esc</kbd> | Let the picked lines go |

The search field, the commit form and the dialogs keep the keys they have:
<kbd>Enter</kbd> and <kbd>Shift</kbd>+<kbd>Enter</kbd> step through the matches of
a search, and <kbd>Esc</kbd> ends it, as [the window's guide](/furca/guides/reading-the-history/#searching)
says. See
[ADR 0025](https://github.com/lacodda/furca/blob/main/docs/adr/0025-one-table-of-keys-and-a-palette-over-it.md).
