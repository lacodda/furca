---
title: Releasing a project
description: Write the release.toml of a project, plan its next release, run it from the bump to a proven page, and pick up a run that stopped - from the terminal or the window.
---

A release is a dozen steps that have to agree with each other: a number, the files
that carry it, a changelog, a green CI, a tag, and whatever the tag puts out. `furca
release` does them in order and stops at the first that is not right. This page takes
one project there; [release](/furca/reference/release/) has every key and every check.

## What it needs

- A repository on GitHub or Forgejo whose branch follows that remote, with a workflow
  that checks every push. The tag waits for it.
- A workflow that a tag starts, which puts the release page out. The smallest one:

  ```yaml
  name: Publish
  on:
    push:
      tags: ['v*']
  permissions:
    contents: write
  jobs:
    page:
      runs-on: ubuntu-latest
      steps:
        - uses: actions/checkout@v7
        - name: Put the release page out
          run: gh release create "$GITHUB_REF_NAME" --verify-tag --generate-notes
          env:
            GH_TOKEN: ${{ github.token }}
  ```

- A `CHANGELOG.md` with a header, and [git-cliff](https://git-cliff.org/) on the
  `PATH`: the new section is written from the commits.
- A way to ask the forge how CI went: the `gh` command signed in, or `GH_TOKEN`.

## Say how the project is released

`release.toml` at the root of the repository:

```toml
[project]
name = "ledger"
changelog = "CHANGELOG.md"
manifests = ["Cargo.toml"]      # every file that carries the version

[gate]
commands = ["cargo fmt --all --check"]   # seconds; CI does the rest

[ci]
provider = "github"
workflow = "ci.yml"        # has to be green before the tag
publish = "publish.yml"    # what the tag starts
```

A package that goes to crates.io or npm is one more table, `[[package]]`, and the
files the page has to carry are listed in `[page]`. The file is public and names no
machine, no stand and no secret.

## Look before running

```console
$ furca release plan
ledger 0.3.0 -> 0.4.0, a minor step, from the commits

  pass  number        v0.4.0 is free: a minor step after v0.3.0
  pass  commits       2 commits since v0.3.0: 1 feature, 1 other
  pass  manifests     2 fields say 0.3.0, the bump rewrites them
  pass  readme        one README, its links absolute
  pass  changelog     the new section goes under the header of CHANGELOG.md
  pass  remote        main follows origin on GitHub
  pass  trigger       pushing v0.4.0 starts publish.yml
  ...

The run would
  bump       Cargo.toml package.version: 0.3.0 -> 0.4.0
             Cargo.lock package.ledger.version: 0.3.0 -> 0.4.0
  changelog  a section for 0.4.0 in CHANGELOG.md
  gate       cargo fmt --all --check
  commit     chore(release): v0.4.0
  ci         wait for ci.yml on GitHub
  tag        v0.4.0, which starts publish.yml
  verify     release page: out, not a draft
             the links the manifests show

Ready: nothing stands in the way.
```

It changes nothing, so run it as often as you like. The number comes from the commits,
as [Conventional Commits](https://www.conventionalcommits.org/) say them: a feature is a
minor step, a fix a patch. A `fail` says what is wrong and where; mend it, commit, and
plan again.

## Run it

```sh
furca release run
```

Every step is printed as it happens, and the run waits for CI by itself. What happens
before the release commit is undone if it stops there; what comes after is kept.

- **Before the commit** - a red gate, a check that failed: everything is put back.
  Fix it, commit, `furca release run` again.
- **After the commit** - a red CI, a registry that did not answer: fix it with a new
  commit if it needs one, then `furca release resume`, which goes on from the step that
  stopped.
- **When it cannot go out at all**: `furca release abandon` clears the way for the
  next number. A tag that is out is never moved.

Any release can be checked later, this one or last year's:

```sh
furca release verify v0.4.0
```

## From the window

A repository with a [`release.toml`](/furca/reference/release/) has a third row
above the left column: **Release** (<kbd>Ctrl</kbd>+<kbd>R</kbd>). It is
[`furca release`](/furca/reference/release/) in a window, and the same engine
decides everything in it.

![The release panel during a run: the checks of the plan and the steps of the run on the left, the gate running, and what the gate prints following along on the right](../../../assets/window-release.png)

On the left are the checks of the plan, then the steps of a run. A step that has
not run says what it would do; one that has says how it went, and what it printed.
While a run goes, the panel follows the step it is on and the end of its log, until
you choose another row or scroll away. The newest 20 000 lines of each step are
kept.

| Button | What it does |
| --- | --- |
| **Plan** | Reads the plan again: the number, and what stands in its way. It changes nothing. |
| **Run** | Carries the plan out, and asks first. It needs a plan with no red check. |
| **Resume** | Carries on a run that stopped past its commit, and asks first. It is the only way on from there. |

Red stops the release, as it does in a terminal. A red check means there is nothing
to run; a step that stops says why, in the bar across the panel. A stop before the
commit takes its edits back, and a stop after it waits for **Resume**. A run started
in a terminal shows here as far as its checkpoint says, and the run keeps going if
you move to another tab.

Closing the window stops a run where it is, as closing a terminal would, and the
checkpoint knows where that was. See
[ADR 0015](https://github.com/lacodda/furca/blob/main/docs/adr/0015-the-window-runs-the-release-the-engine-decides.md).

## In a workflow

GitHub Actions has the command from furca's own action, and a CI that checks, builds and
releases in one run asks it whether a commit is a release: see
[A CI that releases in one pass](/furca/reference/release/#a-ci-that-releases-in-one-pass).
