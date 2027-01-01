---
title: start
description: Begin work in a worktree of its own - on a branch, made if it is not there, or on the branch of a rigger task card.
---

```sh
furca start BRANCH [--from REVISION] [--path PATH] [-C PATH] [--json]
furca start CARD [--from REVISION] [--path PATH]
furca start
```

Makes the branch and checks it out in a [worktree](/furca/reference/worktree/)
of its own, so what is open in the repository stays as it is. Said again, it
changes nothing and answers where the work is.

```console
$ furca start fix/footer
Started fix/footer from main, in ~/src/app.worktrees/fix-footer.

$ furca start fix/footer
fix/footer is begun already, in ~/src/app.worktrees/fix-footer.
```

## Which branch, and from where

- **A branch that is here** is checked out as it is.
- **A branch one remote has** is checked out as a local branch that follows it.
  When several remotes have it, furca does not guess: check out the one you
  mean first.
- **Any other name** is a new branch. It starts at `--from`, or else at the
  main branch: the one the remote calls its default, or `main` or `master`.
  When the main branch here is behind what the last fetch brought, it starts at
  the remote's - `origin/main` - so new work does not begin on old. It does not
  start at `HEAD`, which may be in the middle of something else.

`--from` with a branch that is there already is refused: it starts where it is.
`--path` puts the worktree somewhere other than the directory beside the
repository.

## From a task card

With [rigger](https://lacodda.github.io/rigger/) on the machine, the name may be
a task card's key or one of its aliases:

```console
$ furca start
ACME-7310  active  Export drops the footer  on fix/ACME-7310-footer
ACME-7342  new  Import skips empty rows  would be ACME-7342-import-skips-empty-rows

$ furca start ACME-7342
Started ACME-7342 on ACME-7342-import-skips-empty-rows from main, in ~/src/app.worktrees/ACME-7342-import-skips-empty-rows.
```

The branch is the one the card names for this repository; or else one here
whose name carries the card's; or else a new one named after the key and the
title. A card that named no branch is told which one it was begun on, so rigger
and the next `furca start` know it.

Without a name the open cards are listed: the ones worked in this repository,
and then the ones worked nowhere yet. Without rigger, or with no card of that
name, the name is a branch's and nothing is missed. A local branch called as a
card is comes first.

## JSON

```console
$ furca start fix/footer --json
{
  "branch": "fix/footer",
  "worktree": {
    "path": "/home/ada/src/app.worktrees/fix-footer",
    "branch": "fix/footer",
    "commit": "8676ad8e…",
    "main": false,
    "current": false,
    "locked": null,
    "missing": false
  },
  "from": "main",
  "made": true,
  "task": null
}
```

| Field | Meaning |
| --- | --- |
| `worktree` | Where the branch is checked out, as [worktree](/furca/reference/worktree/#json) gives one. |
| `from` | What the branch was made from; `null` when it was there before. |
| `made` | Whether the worktree was made now. |
| `task` | The card it was begun for, in the shape below; `null` when a branch was named. |

Without a name, `--json` prints the list of the cards:

| Field | Meaning |
| --- | --- |
| `key`, `title`, `status` | The card's, as rigger has them. |
| `branch` | The branch it is worked on here; `null` when there is none. |
| `proposed` | The name a new branch for it would take. |
| `here` | Whether it is worked in this repository; `false` for one worked nowhere yet. |

## Exit status

`0` when the work is begun, now or before; `2` when git or furca refused, or
the cards were asked for and there is no rigger to ask.

## Options

| Option | Meaning |
| --- | --- |
| `-C, --repo <PATH>` | A path inside the repository. Defaults to `.`. |
| `--json` | Print JSON instead of text. |

## Related

- [worktree](/furca/reference/worktree/) - lists them and removes one when the work is done.
- [The window](/furca/guides/branches-and-remotes/#starting-a-task) - the same, opened in a tab.
