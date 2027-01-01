---
title: The window
description: Install the window and keep it up to date, open repositories in tabs, save sets of them as sessions, find your way around the left column, and see every git command the window runs.
---

The desktop window is the third door onto the same engine as the CLI: what it
shows of a repository is what `furca log`, `furca status`, `furca refs` and `furca line` print,
read the same way, in-process. It is laid out as Fork lays a git client out -
tabs of repositories along the top, a column of refs on the left, the graph of
the history beside it - and it draws its own title bar, so the tabs sit in it
rather than in a band under it.

![The window with two repositories open: the branches in folders on the left, the graph of the history with its branches and tags beside it, and under the graph the chosen commit - its files, a binary and a git LFS file named with their sizes, and the change of one file side by side](../../../assets/window.png)

What you do in it has pages of its own:

| | |
| --- | --- |
| [Reading the history](/furca/guides/reading-the-history/) | The graph, searching it, a commit's details, the history and blame of a file. |
| [Changes and commits](/furca/guides/changes-and-commits/) | Staging files, hunks and lines, discarding, the commit, the stash. |
| [Branches and remotes](/furca/guides/branches-and-remotes/) | Fetch, pull, push, branches, tags, a task in a worktree of its own, submodules. |
| [Merging and rebasing](/furca/guides/merging-and-rebasing/) | Merges, conflicts in three panes, rebasing, squashing, absorbing. |
| [Releasing a project](/furca/guides/releasing/) | The release engine, from the terminal and from the window. |
| [The keyboard](/furca/guides/the-keyboard/) | The palette, and every key. |

## Get it

One line on Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/lacodda/furca/main/tools/install-window.ps1 | iex
```

One line on macOS / Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/lacodda/furca/main/tools/install-window.sh | sh
```

It needs no administrator: on Windows the window goes to `%LOCALAPPDATA%\Furca`
and into the Start menu, on macOS to `~/Applications`, and on Linux it is an
AppImage in `~/.local/share/furca`, in the menu of applications, for a system with
glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 36. The line puts in
the window alone; the `furca` command has [a line of its own](/furca/getting-started/).

The builds carry no publisher's certificate. What the line brings is not stopped
for it; the same file taken from
[Releases](https://github.com/lacodda/furca/releases/latest) in a browser is
marked by it, and SmartScreen or Gatekeeper asks before the first start.

To build the window from a checkout instead, see
[CONTRIBUTING](https://github.com/lacodda/furca/blob/main/CONTRIBUTING.md).

## Updates

Once a day, a while after it is open, the window asks github.com for the number of
the newest release. When there is a newer one, its number stands in the status line
along the foot; a press on it shows what that version brings, and every one before it
that you missed. Nothing is installed by itself.

**Update and restart** brings the new version down, holds it to the signature of
furca's own key, closes the window, puts the new one in its place and opens it again
with the tabs you have open. A commit message typed and not committed is still in its
form afterwards - as it is whenever the window is closed. While a commit, a push or a
release is going on, the button says so and does nothing.

**Check for updates** in [the palette](/furca/guides/the-keyboard/#the-palette) asks
now, and shows where this version stands. There are two more things there:

- **The channel.** *Stable* offers finished versions. *Alpha* offers early builds of
  the next major version as well, and finished ones when they are newer. Before the
  first early build is put in, the window copies `state.json` into a folder named
  `before-alpha-` and the version beside it: that copy is the way back.
- **The daily look** can be turned off. The window then asks only when you do.

A copy that cannot replace itself - one built from a checkout, or a Linux one that is
no AppImage - says so, and shows the line that brings the new version.

## Opening repositories

Each open repository is a tab. A repository opens

- from **Open repository…** (<kbd>Ctrl</kbd>+<kbd>O</kbd>), which asks for a
  folder;
- from **Recent**, the repositories opened lately, in the `+` menu after the
  tabs and on the empty window;
- by **dropping a folder** on the window - or a file: a path inside a working
  tree opens the repository around it, as `git -C` does;
- from a terminal: `furca-desktop PATH` opens `PATH`. With the window open
  already, the path opens as a tab in it and the window comes forward - there
  is one window, and its tabs are the one list of what is open.

Opening a repository that is open already brings its tab forward instead of
opening a second one, however the path was written. Two tabs with the same
directory name add their parent's, so the bar never shows two it cannot tell
apart. A [worktree](/furca/guides/branches-and-remotes/#starting-a-task)'s tab says whose it is: `app · fix-footer`.

| Keys | |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | Open a repository |
| <kbd>Ctrl</kbd>+<kbd>W</kbd>, <kbd>Delete</kbd> on a tab, a middle click | Close the tab |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | Open again the tab closed last |
| <kbd>Ctrl</kbd>+<kbd>Tab</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd> | The next or the previous tab |
| <kbd>Ctrl</kbd>+<kbd>1</kbd> … <kbd>Ctrl</kbd>+<kbd>8</kbd>, <kbd>Ctrl</kbd>+<kbd>9</kbd> | That tab, the last tab |

Tabs are dragged along the bar to change their order; a strip too long for the
bar scrolls with the wheel. The keys are read by their place on the keyboard,
so they work on any layout. <kbd>Ctrl</kbd>+<kbd>K</kbd> opens the palette, which
runs any command and finds a branch, a commit or a file, and <kbd>?</kbd> lists
every key: see [the keyboard](/furca/guides/the-keyboard/).

<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>C</kbd> opens a terminal in the repository in
front, and <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>O</kbd> opens it in the file
manager. The terminal is the system's: Windows Terminal with its default profile,
or the command prompt where it is not installed; Terminal on macOS; on Linux the
one `TERMINAL` names, or else the first of the usual ones that is installed.

<kbd>Ctrl</kbd>+<kbd>=</kbd> and <kbd>Ctrl</kbd>+<kbd>-</kbd> zoom the whole window
in and out, from 50% to 200%, and it opens at that size the next time. The status
line says the percentage while it is not 100%, and a click on it goes back.

## Sessions

A session is a set of tabs saved under a name: **Save tabs as a session…** in
the `+` menu. Opening it later replaces the open tabs with its own, in its
order, with the one that was in front in front again. Saving under a name
that is taken replaces that session, and the dialog says so first.

**The line** is a session that is never saved: every repository your
[rigger](https://lacodda.github.io/rigger/) record keeps - the list
[`furca line`](/furca/reference/line/) reads - fetched from the record each time
it opens, so a project added to the record is in it the next time. It is
offered only where rigger is installed.

A repository of a session that is no longer there is left out, and the window
says which.

## The left column

At the top are the two things the middle of the window shows of a repository:
**Local changes**, with how many files differ from `HEAD`, and **History**. Under
them are the repository's refs:

| Section | What it shows |
| --- | --- |
| **Branches** | Local branches, in folders by the `/` in their names. The branch `HEAD` is on is in bold with its mark in the accent; `↑2 ↓1` is how far it is from its upstream, and `gone` an upstream deleted on the remote and pruned. A right click checks one out, branches from it, renames it, sets what it follows or deletes it - see [Branches and tags](/furca/guides/branches-and-remotes/#branches-and-tags). A branch checked out in another worktree carries a mark that names the directory. |
| **Remotes** | Each remote with its remote-tracking branches, in folders the same way. Pointing at a remote shows its address, without any password written into it; a right click fetches, prunes, edits or removes it - see [Fetching, pulling and pushing](/furca/guides/branches-and-remotes/#fetching-pulling-and-pushing). |
| **Tags** | Newest version first: `v1.10.0` comes before `v1.9.0`. A right click checks one out on no branch, pushes it or deletes it. |
| **Stashes** | The stash, newest first, by the message git wrote. Choosing an entry opens it under the graph, with what can be done to it - see [Stashing](/furca/guides/changes-and-commits/#stashing). |
| **Worktrees** | The repository itself and the worktrees linked to it, each by the branch in it, or by the commit when it is on none. The one on show has its mark in the accent; `locked` and `directory gone` say what git says of one. A right click opens one in a tab or removes it - see [Starting a task](/furca/guides/branches-and-remotes/#starting-a-task). |
| **Submodules** | Each submodule by its path, marked `not checked out` when it is not, and `moved` when what is checked out is not the commit the repository records. A right click opens one in a tab or checks out the commit recorded for it - see [Submodules](/furca/guides/branches-and-remotes/#submodules). |

The distances are against the last fetch: the window reads this machine only
and asks no remote until you fetch. The column is one control - <kbd>Tab</kbd> reaches it once,
the arrows move inside it, <kbd>Right</kbd> and <kbd>Left</kbd> open and close a
folder. Choosing a branch, a remote branch, a tag, a stash entry or a worktree takes
the graph to its commit.

## The console

**Console** at the foot of the window (<kbd>Ctrl</kbd>+<kbd>J</kbd>) lists every run
of git the window made in this repository: when, the command as you could type it (a
click copies it), how long it took, and how it ended. Under it is what it was given,
the paths of an `add`, a commit's message, a patch, and what git said. A password or
a token in an address is taken out before it gets here.

It holds what this window did, the release engine's pushes and the background's
commit-graph included, up to the last 500 runs of each repository, and starts clean
with the window. Reads go through gitoxide, in-process, and are not here. The button
turns red when the last run failed.

## What the window writes

Nothing in your history unless you press **Commit**, **Pull**, **Merge**, **Cherry-pick**, **Revert**, **Continue**, **Run** or **Resume**; nothing on a remote unless you push, run or resume; nothing in your working tree, your stash or your list of remotes unless you stage, discard, stash, pull, merge, resolve, update a submodule or change a remote. A worktree is made beside the repository when you start a task, and removed when you remove it. A fetch moves only remote-tracking branches and tags. One file, in the background: when a repository has no
commit-graph file, or one more than a thousand commits behind, the window has
git write one - `git commit-graph write --reachable --split`, the file `git gc`
writes on its own - and the status line along the foot says so. Without it the
graph of a long history costs seconds to open; with it, milliseconds. A
repository with `core.commitGraph` set to `false` is left alone. See
[ADR 0010](https://github.com/lacodda/furca/blob/main/docs/adr/0010-the-window-has-git-write-the-commit-graph.md).

What the window remembers - the open tabs, the recent list, the sessions, the
layout, the zoom - is one file, `state.json`, in the app's data directory: `%APPDATA%\com.lacodda.furca`
on Windows, `~/Library/Application Support/com.lacodda.furca` on macOS and
`~/.local/share/com.lacodda.furca` on Linux. A file that cannot be read is moved
aside as `state.broken.json` and the window starts empty. What it heard of a newer
version, and the channel it follows, is `updates.json` in the app's local data
directory: `%LOCALAPPDATA%\com.lacodda.furca` on Windows, the same one elsewhere.

`FURCA_DESKTOP_DATA` names another directory for all of it, the webview's own
profile included - for a run that must not touch the window you use every day.
Such a run is a window of its own: it neither hands its paths to the window you
use nor takes theirs.

## Speed

The window holds budgets of its own, measured on the built app before every
commit and with every release: it is on the screen within 300 ms of its start,
in the colours of your theme, and the app and its webview hold under 300 MB
with three repositories of 100 000 commits open, each graph laid out to its
end - on Windows; Linux's number, measured without a GPU, is published but
not promised. The first diff it opens is on the screen within 300 ms of being
asked for, a 5 000-line change side by side and highlighted, and a saved file
reaches the status within 50 ms in a working copy of 10 000 files. The first frame
with a repository - its column and the first rows of its graph - is measured and
published too. See [the budgets](/furca/concepts/budgets/).
