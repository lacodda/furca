---
title: Reading the history
description: The graph of the history in the window - searching it, moving through it, a commit with its files and their changes, and the history and blame of one file.
---

**History** is what the window opens a repository on: a graph of every branch, the
commit chosen in it with the files it changed, and from there the history of any one
file. Everything on this page is read in the app and changes nothing.

## The graph

Beside the column is the history, in the order `git log --all --date-order`
lists it, with every stash entry on the commit it was made on - one row each,
without the commits git keeps an entry's index and untracked files in. A commit is never below one of its parents, and among the commits
that could come next the newest goes first. Each line of descent is a lane of
its own colour, and a branch keeps its lane from its tip down to where it forked
off, so the eye can follow it. A hollow dot is a merge; the commit `HEAD` is on
has a ring.

| Column | |
| --- | --- |
| **Graph** | The lanes. A history wider than sixteen lanes is cut at the right edge of the column. |
| **Subject** | The first line of the message, after what points at the commit: the branch `HEAD` is on in the accent, other branches, remote-tracking branches, tags and stash entries. |
| **Author** | Who wrote it; pointing at the name shows the address. |
| **Date** | When it was written, in your language's format. |
| **Commit** | The short id. |

Above the graph, the branch `HEAD` is on and how far it stands from its
upstream, with what is changed, untracked and stashed. **History of** shows
the history of one branch - local or remote-tracking - instead of everything;
the commit you had chosen stays chosen when it is in that history too.

The graph is read in pages as it scrolls, and the history is laid out in the
background while the first screen is already there: a history of a hundred
thousand commits opens as fast as one of a hundred. See
[ADR 0012](https://github.com/lacodda/furca/blob/main/docs/adr/0012-the-graph-stays-in-the-app-and-the-window-asks-for-rows.md).

### Searching

<kbd>Ctrl</kbd>+<kbd>F</kbd> searches the history: the words of a subject, an
author's name or address, or the start of a commit's id - four hex digits or
more, as git takes an abbreviated id. Case does not matter. The search goes
through the whole history, the first matches arrive at once, and the window
moves to the first one from where you are; the places found are marked in each
row.

| Keys | |
| --- | --- |
| <kbd>Enter</kbd>, <kbd>Shift</kbd>+<kbd>Enter</kbd> | The next or the previous match |
| <kbd>Escape</kbd> | End the search |

With [nooma](https://lacodda.github.io/nooma/) on the `PATH`, the search asks
its history of the repository too, which reads the whole message: a commit
whose reason is written only in the body of its message is found, and marked
**in the message**. nooma reads a repository's history the first time it is
asked and keeps it, so the first search there takes a moment longer. Without
nooma the search is furca's own.

### Moving through the history

The graph is one control: <kbd>Tab</kbd> reaches it once.

| Keys | |
| --- | --- |
| <kbd>Up</kbd>, <kbd>Down</kbd> | The commit above or below |
| <kbd>Page Up</kbd>, <kbd>Page Down</kbd> | A screen up or down |
| <kbd>Home</kbd>, <kbd>End</kbd> | The newest commit, the first one |
| <kbd>Ctrl</kbd>+<kbd>0</kbd> | The commit `HEAD` is on, from anywhere |
| <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd> | Copy the commit's id; its short id and subject |

A commit, a fetch or a checkout made in a terminal shows up as it happens: the
window hears `HEAD` and the refs of the tab in front move. A tab is read again
when it comes forward too, and when the window gets the focus back. The graph is
laid out again only when a branch, a tag or `HEAD` moved.

## A commit's details

Under the graph is the commit you chose - the one `HEAD` is on when a
repository opens, as Fork opens one. Its header says who made it and when, its
id (a click copies it), its parents (a click takes the graph there), the whole
message, and how many files and lines it changed. The commit is compared with
its first parent: a merge shows what it brought into the line it was merged
into.

Below the header, on the left, are the files it changed, in their folders - a
folder that only holds another is one row, `src/lib`. Each says how it changed
(**A** added, **M** modified, **D** deleted, **R** renamed, **C** copied) and,
at the right edge, the lines it added and removed. A file that is not text says
what it is and how large instead:

| | |
| --- | --- |
| **BIN** | A binary committed as it is. Marked in the warning colour: every version of it stays in the history for good, which in a public repository is the most expensive mistake a commit can make. |
| **LFS** | A file in git LFS. The size is the file's, not the pointer's. |
| **SUB** | A submodule moved to another of its commits. |

On the right is the change of the file chosen, as `git diff` counts it, with
its language's colours: **Side by side** keeps the two versions level, line for
line; **Inline** shows the removed lines over the added ones. A removed line is
marked `−` and an added one `+`, so the change reads without colour too, and
the characters that changed inside a line are marked again. Unchanged
stretches fold away to a line saying how many there are - a click opens them -
so a long file opens as fast as its changes allow. The header above the change
names a rename and how alike the file stayed, a change of mode, and line
endings that changed - `CRLF → LF` - which otherwise show as every line
changed for no visible reason.

The window keeps where you put the borders between the graph, the files and
the change, and which way changes are drawn, with the tabs.

**Details** at the foot of the window (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd>)
hides all of this, for a graph as tall as the window, and brings it back.
<kbd>Ctrl</kbd>+<kbd>↓</kbd> and <kbd>Ctrl</kbd>+<kbd>↑</kbd> go through the change
from hunk to hunk, from the graph and the list of files as well.

## A file's history and blame

**History** and **Blame** above the change of a file - in a commit's details or
in **Local changes** - open the file in a view of its own, as Fork's file history
does; so do **Show the history of a file** and **Blame a file** in the palette,
which ask which of the tracked files. The left column keeps a row for the file
under the views until you close it.

![The history of src/render.rs: on the left the five commits that changed it, newest first, the oldest named as coming from src/draw.rs; on the right the newest one's blame - each run of lines beside its short id, author and how long ago, the column washed brighter the newer the run, from last year's lines barely tinted to yesterday's bright - and the legend of the five steps of heat in the header beside Change and Blame](../../../assets/window-blame.png)

Down the left are the commits that changed the file, newest first, each with how
it changed it, who made it and when, and the lines it added and removed. The
history goes from `HEAD` down the first parents, so a merge counts when it
changed the file against the line it was merged into, and it follows the file
through its renames: past the commit that moved it, the history goes on under
the old path, which the rows name. Opened from a commit's details, that commit
is chosen in it - or, for a commit `HEAD` never came by, the history is read from
the commit itself, and the header says **up to** it, with **From HEAD** beside.
Two hundred commits are read at first; **Read further back** reads more.

On the right is the commit chosen. **Change** shows what it did to the file, as
under the graph. **Blame** shows the file as it left it, each run of lines beside
the commit that last changed them - its short id, its author and how long ago -
and hovering them tells the subject, the address and the date in full. The
column is heated by age, in dowel's five steps from **this week** to **longer
ago**, so the code nobody has touched in a year reads as such at a glance; the
legend in the header names the steps, and the words beside each run say the same
for whoever does not tell the shades apart.

From a line of the blame the view jumps, and keeps the places it jumped from:

| | |
| --- | --- |
| A click on a run's commit, or <kbd>Alt</kbd>+<kbd>Enter</kbd> on its line | The change that made the line: its commit is chosen in the history - or, for a commit of a branch merged in, the history is read from it - and its blame opens at the line. |
| **↶** beside the run, or <kbd>Alt</kbd>+<kbd>↓</kbd> | The file before that change: the blame of the commit's first parent, under the path the file had there, about where the line was. Pressed again and again, it walks a line back through every change it went through. |
| <kbd>Alt</kbd>+<kbd>←</kbd> and <kbd>Alt</kbd>+<kbd>→</kbd> | Back to where the view was before a jump, at the line you jumped from, and forward again. The arrows in the header do the same. |

**Show in the history** takes the graph to the commit chosen. A binary or a git
LFS file has no lines to blame, and says so; a commit that deleted the file
offers its blame from before the change. Everything here is read in the app
through gitoxide, as the graph is: no `git blame` runs, and nothing is written.
The CLI has the same reads, [log](/furca/reference/log/#the-history-of-one-file)
and [blame](/furca/reference/blame/). See
[ADR 0026](https://github.com/lacodda/furca/blob/main/docs/adr/0026-a-blame-is-read-in-process-and-a-jump-is-a-place-to-come-back-to.md).
