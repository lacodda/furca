---
title: worktree
description: List the worktrees of a repository, check a branch out in a new one, or remove one.
---

```sh
furca worktree [-C PATH] [--json]
furca worktree add BRANCH [PATH] [--from REVISION]
furca worktree add --detach REVISION [PATH]
furca worktree remove WORKTREE [--force]
```

A worktree is a second working tree of one repository: another branch checked
out in another directory, with the same history, remotes and stash. Work in one
does not disturb the other - no stash, no second clone.

Without a verb the list is the same whichever worktree it is asked in, with `*`
at the one it was:

```console
$ furca worktree
* 8676ad8 main  ~/src/app  main worktree
  8676ad8 feature/login  ~/src/app.worktrees/feature-login
```

To begin work on something new, [`furca start`](/furca/reference/start/) makes
the branch and its worktree in one step.

## Adding one

`BRANCH` is a local branch; or one a remote has, which is checked out as a
local branch that follows it; or, with `--from`, a new branch made at that
branch, tag or commit. A name that is none of these is refused, and not taken
for a new branch. A branch is checked out in one worktree at a time: git
refuses a second.

```console
$ furca worktree add feature/login --from main
Checked out feature/login in ~/src/app.worktrees/feature-login.

$ furca worktree add feature/logn
furca: there is no branch feature/logn here or on a remote: --from main makes it
```

Without a `PATH` it goes in one directory beside the repository that holds all
its worktrees, under the branch's name with `-` for `/`: `app.worktrees` for
`app`. `--detach` checks a commit out on no branch, to build or to look at.

Files git ignores - a `.env`, installed packages - are not in a new worktree,
and submodules are not checked out in it until
[`furca submodule update`](/furca/reference/submodule/).

## Removing one

`WORKTREE` is its path, the branch checked out in it, or its directory's name.
The directory goes with everything in it, what git ignores there included; the
branch stays.

What would be lost with it is said first, and refused without `--force`:
changes that are not committed, commits made on no branch, and submodules
checked out in it - a worktree has their whole repositories to itself.

```console
$ furca worktree remove feature/login
furca: ~/src/app.worktrees/feature-login holds 1 change that is not committed: removing it anyway loses that

$ furca worktree remove feature/login --force
Removed ~/src/app.worktrees/feature-login. The branch feature/login stays.
```

It goes whole or not at all: a directory a program is working in - which
Windows will not move - is left as it was, and furca says so. A link in it is
taken away, and what it points at is not touched. This is furca's own doing and
not `git worktree remove`'s: Git for Windows follows a junction, such as
`node_modules` is full of, and empties the directory at the other end.

The main worktree, the one the command runs in, and a locked one are refused
even with `--force`. One whose directory is gone already is taken off git's
list.

## JSON

Without a verb, `--json` prints the list; `add` prints the worktree it made and
`remove` the one that went, each in the same shape:

```console
$ furca worktree add feature/login --from main --json
{
  "path": "/home/ada/src/app.worktrees/feature-login",
  "branch": "feature/login",
  "commit": "8676ad8e…",
  "main": false,
  "current": false,
  "locked": null,
  "missing": false
}
```

| Field | Meaning |
| --- | --- |
| `path` | Its root. |
| `branch` | The branch checked out in it; `null` when its `HEAD` is on a commit. |
| `commit` | The commit its `HEAD` is on; `null` before the first one. |
| `main` | The repository's own working tree, which cannot be removed. |
| `current` | The one the command ran in. |
| `locked` | Why it is locked, an empty string when no reason was given; `null` when it is not. |
| `missing` | Its directory is gone, and git still lists it. |

## Exit status

`0` when it was done; `2` when git or furca refused - a branch that is not
there or is checked out elsewhere, a worktree that holds what is nowhere else,
a directory in use.

## Options

| Option | Meaning |
| --- | --- |
| `-C, --repo <PATH>` | A path inside the repository. Defaults to `.`. |
| `--json` | Print JSON instead of text. |

## Related

- [start](/furca/reference/start/) - a branch and its worktree in one step.
- [submodule](/furca/reference/submodule/) - what a new worktree does not have yet.
