---
title: release
description: Plan, run, resume and verify a release from release.toml - the number, what stands in its way, every step from the bump to the install, and the shop windows after it.
---

```sh
furca release plan   [-C PATH] [--json]
furca release run    [-C PATH] [--json]
furca release resume [-C PATH] [--json]
furca release abandon [-C PATH] [--json]
furca release verify [TAG] [--install] [-C PATH] [--json]
furca release due [-C PATH] [--json]
furca release channels [--with TAG | --publish] [-C PATH] [--json]
furca release feed TAG --bundles DIR [-C PATH] [--json]
```

`plan` reads `release.toml` at the root of the repository and says what the
next release is, what stands in its way and what a run would do. It changes
nothing: no file, no tag, no commit.

`run` makes the same plan and carries it out - bump, changelog, gate, commit,
push, CI, tag, mirrors, publish, verify, install, deploy, notes, record - and
stops at the first step that is not green. `resume` carries on a run that stopped after
its commit, and `abandon` gives up one that cannot be carried on. See [Run](#run) below.

`verify` checks the shop windows of a release that went out - its page and
files, the registries, the links - for any tag. See [Verify](#verify).

`due` tells a workflow whether its commit is a release to put out, `channels`
which version each update channel offers, and `feed` what an installed product is
told of a release. See
[A CI that releases in one pass](#a-ci-that-releases-in-one-pass),
[Update channels](#update-channels) and
[What an installed product reads](#what-an-installed-product-reads).

```console
$ furca release plan
furca 0.2.0 -> 0.3.0, a minor step, from the record
stage v0.3.0 "Release engine: plan"

  pass  number        v0.3.0 is free: a minor step after v0.2.0
                        the commits alone would give v0.2.1
  pass  commits       1 commit since v0.2.0: 1 other
  pass  stack         updated less than a day ago
                        297fbea chore(deps): update the toolchain and dependencies on 2026-10-04
  pass  manifests     7 fields say 0.2.0, the bump rewrites them
  pass  readme        one README, its links absolute
  pass  descriptions  3 packages describe themselves
  pass  texts         1 follows the bump, 3 name a later version
                        later: crates/furca-core/benches/budgets.json:25: v0.7.0
  pass  changelog     the new section goes under the header of CHANGELOG.md
  warn  registries    furca-release is not published yet: the first publish is by hand
                        crates.io `furca-core`: 0.2.0
                        crates.io `furca-release` is not published yet: the first publish is by hand, and only then can a tag publish it
                        crates.io `furca`: 0.2.0
  pass  remote        main follows origin on GitHub
  pass  trigger       pushing v0.3.0 starts publish.yml
  pass  installers    2 installers ask for 3 targets the release page carries
  pass  record        stage v0.3.0 "Release engine: plan"

The run would
  bump       Cargo.toml workspace.package.version: 0.2.0 -> 0.3.0
             crates/furca-cli/Cargo.toml dependencies.furca-core.version: 0.2.0 -> 0.3.0
             package.json version: 0.2.0 -> 0.3.0
             README.md line 50: v0.2.0 -> v0.3.0
  changelog  a section for 0.3.0 in CHANGELOG.md
  gate       cargo fmt --all --check
             cargo test --workspace
  commit     chore(release): v0.3.0
  ci         wait for ci.yml on GitHub
  tag        v0.3.0, which starts publish.yml
  publish    crates.io furca-core (0.2.0 now)
             crates.io furca-release (not there yet: the first publish is by hand)
             crates.io furca (0.2.0 now)
  verify     release page: furca-v0.3.0-x86_64-pc-windows-msvc.zip
             crates.io: furca-core
             the links the manifests show
  install    furca from the release, proven by its hash

Ready: nothing stands in the way.
```

Lists are shortened here; the command prints every line.

## The number

The plan proposes the next free number, always. How big the step is comes
from the first source that says:

1. **The record.** When [rigger](https://lacodda.github.io/rigger/) is
   installed and keeps this project at this path, or at another worktree of the
   same repository, the stage it says goes out next names the version -
   `v0.3.0`, or `v1.15` for 1.15.0.
2. **The commits** since the last release tag, read as
   [Conventional Commits](https://www.conventionalcommits.org/): a breaking
   change (`!` or a `BREAKING CHANGE:` footer) is a major step, a `feat` a
   minor one, anything else a patch. Before 1.0 a breaking change is a minor
   step.
3. **The manifests**, for a first release with no tag and nothing in any
   registry yet.

Taken means a tag or any version a registry has ever held - crates.io keeps
yanked versions and npm never reuses an unpublished one. A stage whose number
is out already, would skip one (0.7.0 after 0.5.0), or is a smaller step than
the commits ask for (a patch over a feature) stops nothing: the release goes
out under the next free number, the plan says so as a warning, and the record
is told once it is out
([ADR 0030](https://github.com/lacodda/furca/blob/main/docs/adr/0030-a-number-is-the-next-free-one-and-next-puts-out-early-builds.md)).

**Several versions at once.** What is built is on the branch, so a release
carries it all. When the record has several stages with nothing left to do but
a release, the plan names each, the release has the number of the first, and
the record hears that the others went out in it.

## Early builds

On the branch `next` a release is an early build of the next major version:
`2.0.0-alpha.1`, then `2.0.0-alpha.2`. Which version it leads to is what the
early tags before it say, else the files, else the version the record has
beside the stable line, else the next major one. The commands are the same, run
on that branch or in a worktree of it:

```console
$ furca release plan -C ../app-next
app 1.9.0 -> 2.0.0-alpha.3, an early build, from the branch `next`

  pass  number        v2.0.0-alpha.3 is the next early build of 2.0.0
  pass  commits       6 commits since v2.0.0-alpha.2: 2 features, 3 fixes, 1 other
```

What an early build does not touch is the stable line:

- Its page is a pre-release, and is never offered as the latest one. The
  workflow that makes the page marks it (`--prerelease`); `verify` checks it.
- Nothing goes to a registry. `ci.publish` has to leave such tags out -
  `tags: ['v*', '!v*-*']` - and the plan fails when it would not.
- The examples in the texts stay at the stable release. Nothing is installed
  or deployed, and no stage of the record is closed.
- The changelog section holds what neither the last early build nor the last
  stable release has told. A stable release that is not merged into `next` yet
  is a warning: this build would take back what that one mended.
- Files for macOS and the list of channels are not asked of its page.

Once `next` is merged into the stable branch, the next release there is the
milestone itself, `2.0.0`, with everything since the last stable release in its
section.

## Checks

| Check | Fails when |
| --- | --- |
| `number` | There is nothing to propose: no commits since the last release, and no stage ahead of it. A number of the record's that cannot be used is a warning, and so is an early build without the last stable release in it. |
| `commits` | Nothing has been committed since the last release. Commits outside the convention are a warning. |
| `stack` | The last update of the dependencies is seven days old or more: the stack is updated before a new version, at most once a week. An update is a `chore(deps)` or `build(deps)` commit, and any other that moved ten packages or more in a `Cargo.lock`, a `pnpm-lock.yaml` or a `package-lock.json` - a `fix(deps)` that cleared an audit, say. With none in the history the first commit stands in for it - a project is born on the stack of its day - until that too is a week old. |
| `manifests` | The files in `manifests` disagree, or say neither the last release nor the next. A Cargo workspace brings in its members and the `version` of every path dependency between them - but not a member that keeps [a version of its own](#a-member-with-a-version-of-its-own). Among the JSON manifests an exact version of one of them in another's dependencies is the same number and moves with it; a range or an alias stays. A package's manifest must be among the files the bump rewrites, name the package as `release.toml` does and allow publishing. |
| `readme` | There is no `README.md` at the root, a published package's directory keeps a README of its own, a crate's `readme` is not the root one, or a link in it is relative (it breaks on crates.io and npm). |
| `descriptions` | A package has no description, or a wrapper describes the product in other words than the package it wraps. |
| `texts` | A text names a stale version of the product - see below. |
| `changelog` | The changelog already has a section for the new number while the manifests still carry the old one - the run would write it twice. Once the manifests carry the new number, the section is the release's own. A missing section for the last release is a warning. |
| `registries` | A registry could not be asked, so the number is not proven free. A package no registry has seen is a warning: the first publish is by hand, and only then can a tag publish it. |
| `remote` | The branch follows a remote that is not on `ci.provider`, while another one is: the run would push to a mirror and wait for a CI it does not have. The plan names the command that has the branch follow the forge. A branch that follows nothing, or an address furca cannot read a forge from, is a warning here and a stop in a run. |
| `trigger` | Pushing the tag would not start `ci.publish`: its tag filter leaves the tag out, it starts on pushed branches only, or it cannot be read. A held trigger - no push event at all - is a warning, and the bump puts it back (see below). |
| `installers` | `tools/install.ps1` or `tools/install.sh` asks for a target - `x86_64-unknown-linux-musl`, or the tail of one built from a variable - that no file of `[page] assets` is built for. An installer whose targets cannot be read, or `[page]` missing, is a warning. An installer for a system the page has no file for is not looked for, and one that is there only to say so is no warning. |
| `record` | Never fails. A warning when there is no stage to read. |

`warn` is worth reading and does not stop the release; `fail` does.

A version the bump would rewrite on a Markdown table row is a `texts`
warning: a row is as likely a record ("since v1.4.0") as a sample, and
rewriting a record turns it into a lie. If it is history, put it in a
historical-versions block.

### A member with a version of its own

A workspace that keeps one number for its members under `[workspace.package]`
may hold a crate with a life of its own - a library other products take, whose
number moves when it changes and not when this product is released. A member
that writes a `version` itself, instead of `version.workspace = true`, is left
alone: its number is not compared with the product's and not bumped, nor is
the `version` of a dependency on it, nor its entry in `Cargo.lock`. The
`manifests` check names each one and the version it keeps. A member listed as
a `[[package]]`, or by its own path in `project.manifests`, goes with the
product after all.

Where the root of the workspace is a package itself, its members write their
versions out, and one that differs from the root's is a forgotten bump. Unless
it says `publish = false`: a crate nobody outside can take counts for itself.

### The tag trigger comes back by itself

A new repository's first publish is by hand - a tag cannot create a package
its registry has never seen - and the habit was to hold the publish
workflow's tag trigger until then, and to forget to put it back. A run never
tags before every package is in its registry, so the hold protects nothing.
When the publish workflow has no push event, the bump writes one into its
`on:` - `on: workflow_dispatch`, `on: [a, b]` and a block map are all
rewritten, every other line kept - and the release commit carries it:

```yaml
on:
  push:
    tags: ['v*']
  workflow_dispatch:
```

The workflow is read with a YAML parser and the tag matched against its
filters as GitHub matches them (`*`, `**`, `?`, `+`, `[0-9]`, `!`), so a
`tags:` in a comment is no trigger. A comment that explains the hold stays,
and is worth deleting.

## Versions in texts

Every tracked file that carries samples and examples - Markdown, workflows,
installers, JSON, TOML, HTML, scripts - is read for versions of the product:
`v1.2.3`, or a version after one of its names (`furca 1.2.3`,
`furca@1.2.3`), or a release pinned by its variable (`FURCA_VERSION=1.2.3`,
`FURCA_VERSION: "1.2.3"`, `${FURCA_VERSION:-1.2.3}`). A bare `1.2.3` is left
alone; in prose it is as often a dependency's number. Lockfiles and source code are not read.

Each one is:

- **the last release** - the bump rewrites it to the new number, and the plan
  lists it under `bump`;
- **the new number** - already written;
- **a later version** - a plan for the future, listed and allowed;
- **history** - inside a block that says so;
- **stale** - anything else, and the release stops.

An example that means "some version" writes the shape, `vX.Y.Z`, which is no
version at all and never goes stale. The target in an archive's name
(`furca-vX.Y.Z-aarch64-apple-darwin`) ends the number; it is no pre-release.
A number that is history - the release
that first did a thing - goes inside a block whose end is stated:

```md
<!-- historical versions -->
| Since | Command |
| --- | --- |
| v0.1.0 | `status` |
<!-- /historical versions -->
```

In files that are not markup the same words go in a `#` or `//` comment. A
block left open is reported, so an exemption cannot quietly cover the rest of
the file. Whole files whose numbers stay as written - ADRs, pages of examples
- are listed in `as_written`.

## Run

```console
$ furca release run
  plan       v0.4.0 is ready
  bump       Cargo.toml workspace.package.version: 0.3.0 -> 0.4.0
  bump       Cargo.lock package.furca-core.version: 0.3.0 -> 0.4.0
  changelog  ## [0.4.0] - 2026-10-11
  gate       cargo fmt --all --check
  gate       cargo test --workspace
  commit     4c3ea3f chore(release): v0.4.0
  push       4c3ea3f to origin refs/heads/main
  ci         ci.yml running
  ci         ci.yml passed
  tag        v0.4.0 on 4c3ea3f
  mirrors    main and v0.4.0 to backup
  publish    publish.yml running, page.yml running
  publish    publish.yml passed, page.yml passed
  publish    0.4.0 is in crates.io; the release page has 6 files
  verify     page, registries, links pass
  install    tools/install.ps1 for v0.4.0
  install    comparing C:\Users\ada\AppData\Local\Programs\furca\furca.exe with the release's own build
  install    furca 0.4.0 is installed, the release's own build
  record     v0.4.0 shipped
furca v0.4.0 is out.

  done     plan       furca 0.3.0 -> 0.4.0
  done     bump       8 places say 0.4.0
  ...
  done     install    furca 0.4.0 is installed, the release's own build
  skipped  deploy     release.toml asks for no deploy
  done     record     the record has v0.4.0 as shipped
```

Each step is printed on standard error as it happens; the report goes to
standard output at the end. Lists are shortened here.

| Step | What it does | It stops when |
| --- | --- | --- |
| `plan` | Makes the plan. The branch must follow a remote whose CI furca can read, the working tree must be clean, and the remote must have nothing the branch lacks. | A check fails. |
| `bump` | Rewrites every place in `steps.bump` and nothing else, keeping each file's formatting: comments, key order, line endings. A Cargo workspace's tracked `Cargo.lock` is bumped with it, so a build does not change it later. A held tag trigger is put back. Then runs `bump.after` from the root, as the gate runs its commands, and takes the tracked files they changed into the release's edits: they go into the release commit, or back with the rest. So do the files `bump.new` names. | A file no longer says what the plan saw, a command after the bump fails or makes a file nobody named, or one that `bump.new` names is not there. |
| `changelog` | Renders the release's section with [git-cliff](https://git-cliff.org/) from the repository's `cliff.toml` (git-cliff's default without one); a type of commit the configuration says nothing of gets a heading with a name, `Style` and not `style`. Puts it under the changelog's header. Everything already in the file stays byte for byte. | - |
| `gate` | Runs `gate.commands` one by one from the root, through `cmd /C` on Windows and `sh -c` elsewhere, their output on the terminal. | A command fails, or the gate changed a tracked file: a gate checks, it does not edit. |
| `commit` | Commits the release's edits as `chore(release): vX.Y.Z` with your own `git`, hooks and all. | git refuses. |
| `push` | Pushes the branch to its remote. | The remote moved on before the release commit was there. |
| `ci` | Waits for `ci.workflow` on the pushed commit, as [checks --wait](/furca/reference/checks/#waiting) does: through a connection that breaks and a forge short of machines. It has to pass on that commit itself; for any other workflow the run of a newer push answers when it replaced this one's. | It fails - the job, the step and the lines of its log are in the answer - is skipped, never starts, is still running after two hours, or has had no machine six times. |
| `tag` | Makes the annotated tag on the green commit and pushes it. Every package must already be in its registry: a tag cannot create one. Where CI [releases in one pass](#a-ci-that-releases-in-one-pass) the tag stands by now, and is taken from the remote. | A package was never published, the tag already names another commit, here or on the remote, or a CI that sets the tag itself has set none. |
| `mirrors` | Pushes the branch, as far as the tag, and the tag to each remote `project.mirrors` names. Skipped without one, or in a clone that has none of them. | Never: the release is out, and a mirror that is down or has moved on is said, with the command that pushes to it. |
| `publish` | Waits for the workflows the tag starts, `ci.publish` among them, then for each registry to hold the version. A release with no packages waits for `ci.publish` all the same: it is what puts the release page out. | A workflow fails, or a registry still lacks the version ten minutes after. |
| `verify` | Checks the shop windows of the tag, as [`verify`](#verify) does: the page and its files, the registries, the links. | Any of them fails. |
| `install` | With `[post.install]`: runs `tools/install.ps1` (Windows) or `tools/install.sh` with `{APP}_VERSION` pinned to the tag, then proves it - see [The install proof](#the-install-proof). Windows PowerShell is started without the `PSModulePath` of the terminal, so a run from PowerShell 7 does not hand it modules it cannot load. Skipped without it. | The installer fails, or the proof does. |
| `deploy` | With `[post.deploy]`: runs `turnout deploy --foreground` from the root. turnout's own configuration names the stand; it checks the stand's health and rolls a failed deploy back. Skipped without it. | turnout exits non-zero or is not installed. |
| `notes` | Ticks the first box of the `### Checked live` list the release's notes end with, if they do: the install and the deploy have just proved it. The boxes after it stay for a person. Skipped when the run did neither, or there is nothing to tick. | Never: a list it cannot tick is said, and left to tick by hand. |
| `record` | Writes the release into the owner's [record](https://lacodda.github.io/rigger/) as shipped - tag, registries, the release page as it stands now, install, deploy - when rigger keeps this project here. Without one it says so and carries on. | - |

### The install proof

An installer that exits 0 has not proven anything: an alias can keep the old
binary, a self-update can say it updated and not have, and a local build of
the same number prints the same `--version`. So the `install` step checks
what is on the machine afterwards:

1. `found` - the program, by the name `post.install.bin`, is on the `PATH`.
   A first install adds its directory to the user `PATH`, which the running
   process does not see: open a new terminal and `resume`.
2. `version` - its `--version` names the release's number as a word of its
   own.
3. `build` - its SHA-256 equals that of the program inside the release
   page's archive for this machine's target (`x86_64-pc-windows-msvc`, ...),
   downloaded and unpacked by the system `tar` (`unzip` for a zip outside
   Windows). Where `post.install.files` names a file for the target, it is that
   file, and a file that is not an archive is hashed as it is. This is what
   tells the release's own bytes from anything else.
4. `aliases` - every name in `post.install.aliases` is on the `PATH` with the
   same hash.

The `PATH` may hold more than one copy of a product: the wrapper its npm package
puts there, a build of your own. The proof looks through them for the release's
build, and npm's wrapper is never taken for it - it is a script, and hashes like
nothing on the release page. A copy that runs before the proven one does not stop
the release, because the install is made; it is named, with what to do about it:

```text
  install    demo 0.3.0 is installed, the release's own build
  install    `demo` runs C:\Users\ada\AppData\Roaming\npm\demo.cmd of the npm package demo-cli, earlier on the PATH: it says `demo 0.2.0`
  install    `npm i -g demo-cli@0.3.0` brings it up to date
```

On Windows the installer renames a running `furca.exe` aside before it copies
the new one, so a furca can install its own release.

### A CI that releases in one pass

A release checked by one run and built by another waits twice. `ci.workflow`
can do both: on a release commit it checks, builds, and once everything is
green pushes the tag and puts the page out. furca sees such a workflow by what
it may do and does - a job with `permissions: contents: write` that pushes to
`refs/tags/` or calls `gh release create` - and then waits for it alone: the
tag it finds on the remote is the release's, and is fetched rather than made
here a second time.

A tag pushed with the token a workflow is given starts no other workflow. What
is to follow it, such as `ci.publish`, the CI starts by name:
`gh workflow run publish.yml --ref "$TAG"`. The `trigger` check of the plan
looks for that line.

Whether a commit is a release to put out, the workflow asks furca first, and
builds and publishes by the answer:

```console
$ furca release due
app v1.6.0 goes out from this commit
```

A release is due when the manifests carry a number the remote has no tag for, a
release commit says it - `chore(release): v1.6.0` - and no feature or breaking
change has been committed since. So a fix pushed over a red release commit goes
out under the same number, and the next version's work never does. A stable
version is due on the branch the remote stands on, an early build on `next`,
and only when the workflow was started by a push.

In a workflow the answer also goes to the step's outputs:

| Output | Meaning |
| --- | --- |
| `due` | `true` or `false`. |
| `version`, `tag` | What the manifests say, `1.6.0` and `v1.6.0`, due or not. |
| `early` | `true` for an early build. |

```yaml
jobs:
  plan:
    runs-on: ubuntu-latest
    outputs:
      due: ${{ steps.due.outputs.due }}
      tag: ${{ steps.due.outputs.tag }}
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - uses: lacodda/furca@vX.Y.Z
      - id: due
        run: furca release due
```

### Stopping and resuming

Before the release commit the steps are local, and a stop there is undone
rather than resumed: a red gate puts every edited file back as it was. Fix
the problem, commit the fix, and `run` again - a fix made on top of
uncommitted release edits would ride into `chore(release)` and miss the
changelog section written before it.

One run goes at a time, whichever door it came through. A run holds a lock on
`.git/furca-release.lock`, which the system lets go of when the process ends,
however it ended; a second run stops at `plan` and says one is going
([ADR 0018](https://github.com/lacodda/furca/blob/main/docs/adr/0018-a-run-holds-a-lock-the-system-lets-go-of.md)).

After the commit the steps are remote and slow, and a stop there keeps its
place in a checkpoint, `.git/furca-release.json`. `resume` carries on from the
step that stopped:

- **CI is red.** Fix it with a new commit. `resume` pushes it, waits for CI
  on it and tags it - the tag always names a commit whose CI is green.
- **A package was never published.** A tag cannot create a package its
  registry has not seen. Publish it by hand from the commit about to be
  tagged (`cargo publish -p NAME`), then `resume`.
- **A workflow of the tag failed.** The tag is out and stays, and the workflow
  in it cannot be mended. Fix it on the branch and start it again for the tag,
  or put out by hand what is missing; `resume` then judges the release by what
  is out. A version in its registries makes a red `ci.publish` no matter, and
  a release page with every file of `[page] assets` beside it makes any other
  red workflow of the tag no matter. The run stops on a red one once all the
  same, so that it is seen.
- **Something was pushed on top.** The release goes out from the commit that
  was pushed, whatever has been committed since, here or by somebody else:
  `resume` neither pushes that nor waits for its CI. Only a commit CI failed
  on, or never ran on, gives way to a newer one
  ([ADR 0029](https://github.com/lacodda/furca/blob/main/docs/adr/0029-a-release-goes-out-from-the-commit-that-was-pushed.md)).
- **It cannot go out at all.** What the tag starts fails, and only another
  commit mends that. [Give it up](#giving-a-release-up).
- **A shop window is out of order.** The tag is out and stays. Mend it - run
  the release workflow again for a missing file, fix the site for a dead
  link - then `resume`, which verifies again.
- **The install or the deploy failed.** Fix it, then `resume`: a step that
  passed is not repeated, so a red deploy does not install again.
- **The run was killed.** `resume` picks up the step it was in. A run killed
  before its commit has its edits taken back by the next `run`.

`run` refuses to start while a release is under way past its commit, and
`resume` with nothing under way says so. Nothing pushed is ever rewritten and
a tag is never moved.

### Giving a release up

```console
$ furca release abandon
app v1.6.0 is given up: the next run starts the release after it
  v1.6.0 stays on 4c3ea3f: a tag is never moved, and its number is spent
  the draft of its page is deleted, v1.6.0
  the record has it
```

What is out stays out: the tag, a version a registry holds, a page that is
public. The draft of a page goes, the record hears of it, and so that the next
`run` can start, the checkpoint goes too. The next release has the next number
and its changelog section lists what came after the one given up.

Before the tag there is less to give up: the edits of a run stopped before its
commit go back, and one stopped after it leaves its number free - the next
`run` takes it again, from `HEAD`. A release that is out whole, with only a
step after the publish to go, is refused: `resume` finishes it.

With `--json` the answer is `{ "project", "tag", "given_up", "summary",
"details" }`; the exit status is `0` when the release is given up and `1` when
it is not, or none is under way.

### Report

```console
$ furca release run --json
{
  "project": "furca",
  "version": "0.4.0",
  "tag": "v0.4.0",
  "released": true,
  "steps": [
    { "name": "plan", "status": "done", "summary": "furca 0.3.0 -> 0.4.0", "details": [] }
  ],
  "commit": "4c3ea3f…",
  "registries": ["crates.io"],
  "page": { "draft": false, "prerelease": false, "assets": ["furca-v0.4.0-x86_64-pc-windows-msvc.zip"], "url": "https://github.com/lacodda/furca/releases/tag/v0.4.0" },
  "git": [
    { "args": ["push", "--quiet", "origin", "HEAD:refs/heads/main"], "code": 0, "millis": 1840, "at": 1794021295042, "input": "", "said": "" }
  ]
}
```

Lists are shortened here to one entry each. With `--json` the gate's own
output goes to standard error, so standard output stays one document.

The window runs the same engine: see [Releasing](/furca/guides/releasing/#from-the-window).

| Field | Meaning |
| --- | --- |
| `released` | `true` once the release is tagged, published, in every shop window, installed and deployed where `release.toml` asks, and recorded. |
| `steps[].name` | `plan`, `bump`, `changelog`, `gate`, `commit`, `push`, `ci`, `tag`, `mirrors`, `publish`, `verify`, `install`, `deploy`, `notes`, `record`, always in this order. |
| `steps[].status` | `done`; `skipped` - nothing to do, or done before a resume; `stopped` - the run stopped here; `ahead` - not reached. |
| `steps[].details` | For `verify` and `install`, one line per check: `pass build: ...`, its details indented under it. |
| `registries` | The registries that hold the version. |
| `page` | The release page the tag's workflows put out; `null` when there is none. |
| `git` | Every git command the run made, in order: `at` is when it started, in milliseconds since the Unix epoch, `input` what it was given on standard input, and `said` what it printed on standard error, with any password in an address taken out. |

### In CI

The CLI runs anywhere a release archive does, GitHub Actions included. The
repository carries an action that installs it by tag:

```yaml
- uses: actions/checkout@v7
  with:
    fetch-depth: 0     # the tags: without them every release looks like the first
- uses: lacodda/furca@vX.Y.Z
- run: furca release plan
```

A run in CI pushes with the job's token, so it needs `contents: write`, and
commits as whoever `git config user.name` and `user.email` name there.

## Verify

```console
$ furca release verify v0.4.0 --install
furca v0.4.0

  pass  page        out with every file release.toml lists (3 of 6)
                      https://github.com/lacodda/furca/releases/tag/v0.4.0
  pass  registries  0.4.0 is in crates.io
                      crates.io `furca-core`: 0.4.0
                      crates.io `furca-release`: 0.4.0
  pass  links       2 links answer
                      https://lacodda.github.io/furca/: 200
                      https://github.com/lacodda/furca: 200
  pass  installer   tools/install.ps1 installed v0.4.0
  pass  found       C:\Users\ada\AppData\Local\Temp\.tmpXj4gTa\furca.exe
  pass  version     C:\Users\ada\AppData\Local\Temp\.tmpXj4gTa\furca.exe says `furca 0.4.0`
  pass  build       the release's own build, as in furca-v0.4.0-x86_64-pc-windows-msvc.zip
                      sha256 e4591bf9a6ff4c89b20ce593d1c59de6968ab15bd5f903cc1f1f007b305c7af4

Every shop window is in order.
```

`verify` reads what a stranger sees of a release that went out. `TAG`
defaults to the newest release tag. Nothing is changed.

| Check | Fails when |
| --- | --- |
| `page` | The tag has no release page, it is still a draft, or it lacks a file `[page] assets` lists. Other files on it are fine. An early build whose page is not marked as a pre-release, or a stable release whose page is. |
| `registries` | A package's registry does not hold the version. One that never saw the package says how the first publish goes by hand. |
| `links` | A homepage, documentation or repository link a manifest shows does not answer with a success after its redirects. No links at all is a warning. |
| `channels` | Only with `channels.json` in `[page] assets`: the list on the latest stable release does not say what is out. |
| `updates` | Only with `[updates]`: `latest.json` is not on the page or cannot be read, says another version, leaves out a system it should name, or leads to another release's file. |

`--install` also installs the release into a temporary directory with the
repository's installer - `{APP}_INSTALL_DIR` set to it, `{APP}_NO_PATH=1` so
the `PATH` is left alone - and proves it as the run's
[install proof](#the-install-proof) does, there instead of on the `PATH`.
It needs `[post.install]`.

The run's `verify` step is the same check without `--install`; its `install`
step proves the owner's own install.

## Update channels

A product with early builds has two kinds of users, and its updater has to
know what is new for each. `channels.json` says it, in one small file with one
address: `https://github.com/<owner>/<repo>/releases/latest/download/channels.json`.

```json
{
  "format": 1,
  "project": "app",
  "channels": {
    "stable": {
      "version": "1.9.0",
      "tag": "v1.9.0",
      "page": "https://github.com/ada/app/releases/tag/v1.9.0"
    },
    "alpha": {
      "version": "2.0.0-alpha.3",
      "tag": "v2.0.0-alpha.3",
      "page": "https://github.com/ada/app/releases/tag/v2.0.0-alpha.3"
    }
  }
}
```

`stable` is the newest finished version. `alpha` is the newest of either line:
an early build until the version it leads to is out, and that one from then on.
A channel with nothing out yet is left out.

A project asks for the list by naming `channels.json` in `[page] assets`. After
each release, of either line, the run makes it anew from the releases that are
out and puts it on the page of the latest stable one; `verify` reads it back
([ADR 0031](https://github.com/lacodda/furca/blob/main/docs/adr/0031-the-list-of-channels-is-on-the-latest-stable-release.md)).

```console
$ furca release channels
app stable 1.9.0, alpha 2.0.0-alpha.3
$ furca release channels --publish
app stable 1.9.0, alpha 2.0.0-alpha.3
  channels   channels.json is on the page of v1.9.0
```

`--json` prints the file itself. `--with TAG` counts a release as out whose
page is still a draft, for a workflow that puts the list on it together with
the other files:
`furca release channels --with "$TAG" --json > channels.json`. Files are put on
a page of GitHub; on Forgejo the list is printed, and put there by hand.

## What an installed product reads

A window that updates itself needs more than a number: what the new version
brings, where the bundle for its system is, and the signature that proves it.
That is `latest.json`, on the page of every release, in the shape
[Tauri's updater](https://v2.tauri.app/plugin/updater/) reads.

`release.toml` says which file updates which system, and where the product keeps
the key it holds them to:

```toml
[updates]
config = "src-tauri/tauri.conf.json"

[updates.bundles]
windows-x86_64 = "app_{version}_x64-setup.exe"
linux-x86_64 = "app_{version}_amd64.AppImage"
darwin-aarch64 = "app_{version}_aarch64.app.tar.gz"
```

The workflow that built the bundles signs them, for the version they are, and has
`furca` write the file:

```sh
for bundle in bundles/*; do
  pnpm tauri signer sign --app-version "$VERSION" "$bundle"
done
furca release feed "$TAG" --bundles bundles --json > latest.json
```

```console
$ furca release feed v1.9.0 --bundles bundles
app 1.9.0 for darwin-aarch64, linux-x86_64, windows-x86_64, signed
```

It is refused, every problem at once, unless each bundle is in the directory with
its signature beside it (`<file>.sig`), made with the key in
`plugins.updater.pubkey`, over these very bytes, for this very version. That is
what the product will ask of it, so it is asked before anybody has the release:

```console
$ furca release feed v1.9.0 --bundles bundles
furca: app_1.9.0_amd64.AppImage is signed for 1.8.0
furca: app_1.9.0_x64-setup.exe has no signature
```

- **The notes** are the newest thirty versions of the changelog, beginning with
  this one, so that a product can show every version somebody missed. The groups
  that say how it is made - tests, documentation, refactoring, CI - are left out.
- **A product without a key yet** gets a file without signatures. It learns that
  a version is out, and cannot take it by itself.
- **An early build** is not made for macOS, and its file says nothing of it.

`verify` reads the file back from the page: it has to say this version and lead
to its bundles. A window that reads both files, with the channels and the
refusals, is what the crate
[`lacodda-update`](https://docs.rs/lacodda-update) is for
([ADR 0033](https://github.com/lacodda/furca/blob/main/docs/adr/0033-one-updater-for-the-line-s-windows.md)).

## release.toml

```toml
[project]
name = "turnout"
changelog = "CHANGELOG.md"
manifests = ["Cargo.toml", "npm/package.json"]
as_written = ["docs/adr/"]

[bump]
after = ["cargo run --quiet -- export --to tests/fixtures/export.json"]

[gate]
commands = [
    "cargo fmt --all --check",
    "cargo clippy --all-targets -- -D warnings",
    "cargo test",
]

[ci]
provider = "github"
workflow = "ci.yml"
publish = "publish.yml"

[[package]]
registry = "crates"
name = "turnout"
manifest = "Cargo.toml"

[[package]]
registry = "npm"
name = "turnout-cli"
manifest = "npm/package.json"
wraps = "turnout"

[page]
assets = [
    "turnout-{tag}-x86_64-pc-windows-msvc.zip",
    "turnout-{tag}-x86_64-unknown-linux-gnu.tar.gz",
    "turnout-{tag}-aarch64-apple-darwin.tar.gz",
]

[post.install]
aliases = ["tn"]

[post.deploy]
```

Paths are relative to the root and use `/`. Every problem in the file is
reported at once; an unknown key is a problem, not something to ignore.

| Key | Meaning |
| --- | --- |
| `project.name` | The product's name: the word its own output prints before a version, and the name the record knows it by. |
| `project.changelog` | The changelog the release adds a section to, under its header. |
| `project.manifests` | Every file that carries the version: a `Cargo.toml` (a package, or a workspace root that brings in its members) or a JSON file with a top-level `"version"`, whose exact pins on the other JSON files here move too. |
| `project.as_written` | Files, or directories ending in `/`, whose versions are left as written. The changelog always is. |
| `project.mirrors` | The other remotes the release goes to, by the names `git remote` gives them: the branch and the tag, once the tag is out. Names only - the addresses stay in each clone's own configuration, and a clone without such a remote pushes nothing there. |
| `bump.after` | Shell commands run from the root once the new number is written and before the gate, in order: what only the new version can make, such as a fixture its own binary writes. The tracked files they change are committed with the bump. A file they make that git does not track stops the run - nothing would commit it - unless `bump.new` names it. |
| `bump.new` | Files that `bump.after` makes for the first time in every release, as paths from the root with `{tag}` and `{version}` filled in: `["tests/fixtures/exports/{tag}.json"]` for a product that keeps a sample written by each version. They are added to the release commit, and removed again by a run that stops before it. A run whose commands did not make one of them stops. |
| `gate.commands` | Shell commands run from the root, in order; the first to fail stops the release before anything is committed. Keep it to what takes seconds: what needs a build is CI's, and the `ci` step waits for it before the tag. |
| `ci.provider` | `github` or `forgejo`. |
| `ci.workflow` | The workflow that has to be green on the release commit before it is tagged, as a file in `.github/workflows/` or `.forgejo/workflows/`. |
| `ci.publish` | The workflow a tag starts to publish the packages, if there is one. |
| `package[].registry` | `crates` or `npm`. |
| `package[].name` | The name the registry knows the package by; it has to match the manifest. |
| `package[].manifest` | The manifest that describes the package. |
| `package[].wraps` | The package of another registry this one ships the binary of - an npm wrapper around a crate's CLI, which may share its name. The two must describe the product the same way. |
| `page.assets` | The files the tag's release page has to carry, `{tag}` and `{version}` filled in. `verify` checks the page has them; `installers` checks every target an installer asks for is among them. |
| `updates.config` | The Tauri configuration the product is built with: `plugins.updater.pubkey` in it is the key every bundle is held to. An empty one sends `latest.json` out unsigned. |
| `updates.bundles` | The file that updates each system, by the updater's name for it: `windows-x86_64`, `linux-x86_64`, `darwin-aarch64`. Each has to be one of `page.assets`, and so has `latest.json`. |
| `post.install` | Install the release for the owner after the publish with `tools/install.ps1` and `tools/install.sh`, and prove it. The one for each system `page.assets` has files for must exist: a product for Windows alone needs no `install.sh`. |
| `post.install.bin` | The program the installers put on the `PATH`; the project's name when left out. Upper-cased, it prefixes the installers' variables: `FURCA_VERSION`. |
| `post.install.aliases` | Other names the installers make for it, such as `tn` for `turnout`; each must be the same build. |
| `post.install.files` | The file of the release page that holds the program for a target, by target, where the file's name does not say: a desktop release's `app_{version}_amd64.AppImage`. Written as `page.assets` writes it, and it has to be one of them. A file that is not an archive is the program itself. A target it does not name goes by an archive with the target in its name, as before. |
| `post.deploy` | Deploy with turnout after the install. It takes no keys: the stand is turnout's own configuration. |

The file is public and holds nothing private - no machine paths, no stand
names, no tokens. What belongs to the owner's machine is asked of the tool
that keeps it.

## The plan as JSON

```console
$ furca release plan --json
{
  "project": "furca",
  "released": "0.2.0",
  "proposed": { "version": "0.3.0", "tag": "v0.3.0", "source": "record", "bump": "minor" },
  "stage": { "version": "0.3.0", "title": "Release engine: plan" },
  "together": [],
  "changes": [
    { "id": "297fbea…", "subject": "chore(deps): update the toolchain and dependencies", "kind": "chore", "scope": "deps", "breaking": false }
  ],
  "tally": { "total": 1, "breaking": 0, "features": 0, "fixes": 0, "other": 1, "unconventional": 0 },
  "checks": [
    { "name": "number", "status": "pass", "summary": "v0.3.0 is free: a minor step after v0.2.0", "details": ["the commits alone would give v0.2.1"] }
  ],
  "steps": {
    "bump": [
      { "path": "Cargo.toml", "at": "workspace.package.version", "from": "0.2.0", "to": "0.3.0" },
      { "path": "README.md", "at": "line 50", "from": "v0.2.0", "to": "v0.3.0" }
    ],
    "after_bump": [],
    "new_files": [],
    "changelog": "CHANGELOG.md",
    "gate": ["cargo fmt --all --check"],
    "commit": "chore(release): v0.3.0",
    "ci": { "provider": "github", "workflow": "ci.yml", "one_pass": false, "publish": "publish.yml" },
    "tag": "v0.3.0",
    "mirrors": [],
    "publish": [
      { "registry": "crates", "name": "furca-release", "latest": null, "first": true }
    ],
    "verify": ["release page: furca-v0.3.0-x86_64-pc-windows-msvc.zip", "crates.io: furca-core", "the links the manifests show"],
    "post": { "install": { "bin": null, "aliases": [] }, "deploy": null }
  },
  "would": [
    { "step": "bump", "what": "Cargo.toml workspace.package.version: 0.2.0 -> 0.3.0" }
  ],
  "ready": true
}
```

Lists are shortened here to one entry each.

| Field | Meaning |
| --- | --- |
| `released` | The last version released, by tags and registries; `null` before the first release. |
| `proposed.source` | `record`, `commits`, `manifests` or `next` - where the number came from. |
| `proposed.bump` | `patch`, `minor` or `major` from `released`; `null` for a first release. |
| `stage` | The stage the record says goes out next; `null` without a record, and for an early build. |
| `together` | The other stages the record has as assembled: they go out in this release too. |
| `changes` | Commits since the last release tag, newest first. `kind` is `null` for a message outside the convention. |
| `steps.ci.one_pass` | The CI workflow sets the tag and puts the page out itself: see [A CI that releases in one pass](#a-ci-that-releases-in-one-pass). |
| `checks[].name` | `number`, `commits`, `stack`, `manifests`, `readme`, `descriptions`, `texts`, `changelog`, `registries`, `remote`, `trigger`, `installers`, `record` - stable identifiers. |
| `checks[].status` | `pass`, `warn`, `fail`, or `skip` for a source that was not asked. |
| `steps.bump` | Every edit the bump makes: a manifest key, or a line of a text. |
| `steps.after_bump` | The commands `bump.after` runs once the new number is written. |
| `steps.new_files` | The files those commands make for this release: `bump.new` with the tag and the version filled in. |
| `steps.mirrors` | The remotes of `project.mirrors` this clone has. |
| `steps.publish[].first` | `true` when the registry has never seen the package. |
| `steps.verify` | What the `verify` step looks at. |
| `steps.post` | `install` and `deploy` as `release.toml` has them; `null` for one it does not ask for. |
| `ready` | `true` when no check fails. |

## Exit status

`plan`: `0` when the release is ready, `1` when something stands in its way.
`run` and `resume`: `0` when the release is out, `1` when the run stopped -
the report says where and why. `verify`: `0` when every check passes, `1`
when one fails. `due`: `0` whatever it answers, since most commits are no
release. `channels`: `0`, or `1` when there is no stable release to
`--publish` it on. `feed`: `0`, or `1` when a product would not take the release. Every one of them: `2` when there is no answer at all - no
`release.toml`, a problem in it, no repository, no forge behind the remote,
or a forge or registry that could not be asked.

## Options

| Option | Meaning |
| --- | --- |
| `-C, --repo <PATH>` | A path inside the repository. Defaults to `.`. |
| `--json` | Print JSON instead of text. |

## Related

- [ADR 0006](https://github.com/lacodda/furca/blob/main/docs/adr/0006-the-release-engine-is-a-crate-of-its-own.md) - why the engine is a crate of its own.
- [ADR 0007](https://github.com/lacodda/furca/blob/main/docs/adr/0007-a-release-run-is-redone-before-its-commit-and-resumed-after.md) - why a run is redone before its commit and resumed after it.
- [ADR 0008](https://github.com/lacodda/furca/blob/main/docs/adr/0008-after-the-tag-the-run-proves-what-went-out.md) - why the steps after the tag prove what they did.
- [push](/furca/reference/push/) - how the forge is asked and with which token.
- [ADR 0003](https://github.com/lacodda/furca/blob/main/docs/adr/0003-release-engine-inside-the-client.md) - the pipeline and the invariants it holds.
