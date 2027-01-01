---
title: submodule
description: Show where each submodule is against the commit recorded for it, or bring them there.
---

```sh
furca submodule [-C PATH] [--json]
furca submodule update [PATH]... [--force]
```

A repository records one commit for each of its submodules. Without a verb,
this says where each one is against it:

```console
$ furca submodule
vendor/grid  main at 9f809d5, e2f3bc0 recorded (ahead 1), 2 changes
vendor/icons  not checked out, 77ab120 recorded
vendor/theme  41c09de
```

A name before the commit is the branch checked out in the submodule; without
one, its `HEAD` is on the commit itself, which is how an update leaves it.
`not fetched yet` says the recorded commit is not in the submodule's
repository, as after a pull.

## Updating

`update` checks out the recorded commit in each submodule, or in the ones named
by their paths: one not here yet is cloned, and the submodules inside it too.
It runs `git submodule update --init --recursive`, so your credential helper
answers for the clone, and `submodule.<name>.update` in your configuration
applies.

```console
$ furca submodule update
vendor/grid  9f809d5 -> e2f3bc0
vendor/icons  checked out at 77ab120
```

A branch checked out in a submodule keeps its commits, and changes stay where
they do not meet the files being checked out; where they do, git refuses.
Commits made in a submodule on no branch are another matter: once it moves,
nothing names them. That is refused, unless `--force`:

```console
$ furca submodule update
furca: vendor/grid holds 1 commit made on no branch: updating it anyway leaves that behind, so give it a branch first
```

## JSON

```console
$ furca submodule --json
[
  {
    "name": "vendor/grid",
    "path": "vendor/grid",
    "url": "https://example.com/grid.git",
    "recorded": "e2f3bc09…",
    "checked_out": "9f809d52…",
    "branch": "main",
    "ahead": 1,
    "behind": 0,
    "changes": 2,
    "adrift": 0
  }
]
```

| Field | Meaning |
| --- | --- |
| `name` | Its name in `.gitmodules`, often its path. |
| `url` | Where it is cloned from, with any password left out. |
| `recorded` | The commit the index records for it: what an update checks out. |
| `checked_out` | The commit checked out in it; `null` when it is not checked out. |
| `branch` | The branch checked out in it; `null` when there is none. |
| `ahead`, `behind` | Commits only what is checked out has, and only the recorded commit; `null` when the recorded one is not fetched yet. |
| `changes` | Paths in it that are not committed there. |
| `adrift` | Commits made in it on no branch, which an update would leave with nothing naming them. |

`update --json` prints the ones that moved, each with its `path`, the commit it
was on as `from` - `null` when it was not checked out - and `to`.

## Exit status

`0` when it was done; `2` when git or furca refused.

## Options

| Option | Meaning |
| --- | --- |
| `-C, --repo <PATH>` | A path inside the repository. Defaults to `.`. |
| `--json` | Print JSON instead of text. |

## Related

- [status](/furca/reference/status/) - a submodule on another commit is a change of the repository.
- [worktree](/furca/reference/worktree/) - a new one has no submodules checked out.
