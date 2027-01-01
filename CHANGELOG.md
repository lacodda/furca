# Changelog

All notable changes to this project are documented here. The file is
written by [git-cliff](https://git-cliff.org) from the commits since the
last release, which follow [Conventional Commits](https://www.conventionalcommits.org):

```console
$ git cliff --unreleased --tag vX.Y.Z --prepend CHANGELOG.md
```

## [0.24.0] - 2027-01-01

### Bug Fixes
- Go down a list of files as it is drawn
- Keep the keyboard when a view or a file changes
- Keep the branch's name in the smallest window

### CI
- Update an installed window to a newer one, for real
- Let a crate's tests name a neighbour by its path alone
- Build the Linux window on Ubuntu 22.04
- Put lacodda-update out at its own version
- Keep the 22.04 window's cache apart

### Documentation
- Divide the window's guide by what one does
- Take the pictures of the history again

### Features
- Add lacodda-update, one updater for the line's windows
- Write what an installed product reads of a release
- Serve what furca reads to an assistant, over MCP
- Keep a message typed and not committed when it closes
- Say when a newer version is out, and put it in
- Put the window out with every release

### Performance
- Bring the first frame out in two thirds of the time
- Show a saved file once, and hold the window to it
- Promise a saved file in 300 ms

### Testing
- Know a commit has begun by its hook, not by a lock
- Let the page of what commands share stand with theirs

## [0.23.0] - 2027-01-01

### Bug Fixes
- Go on from the commit that mends another workflow
- Keep a commit's outcome while its form is away
- Pass over no hunk when staging hunk by hunk

### Documentation
- Say the status in a paragraph, and name what an agent reads

### Features
- Name the workflows a commit has no run of
- Take the files each version makes for the first time
- Draw a stash entry as one row
- Walk a commit's change and reach the commit by keys
- Open a terminal, zoom, and hide the details
- Reach hunks from the lists, and the list by a key

### Testing
- Know the webview for no type on the wire

## [0.22.0] - 2026-12-31

### Bug Fixes
- Let the arrows reach every row of the palette
- Read the last commit of a shallow clone
- Count the stack's age in whole days
- Announce a refusal to a screen reader

### Features
- Tell an update of the stack by the lockfiles
- Prove the install past other copies on the PATH
- See a release pinned by its variable
- Let a newer push answer for the run it cancelled
- Delete a branch on its remote

### Performance
- Draw the first diff once, with its language

### Testing
- Say where the first diff spends its time

## [0.21.0] - 2026-12-29

### CI
- Release furca in the run that checked it

### Documentation
- Say what a release does for CI, `next` and updaters

### Features
- Wait through what says nothing of the commit
- Move JSON pins with a release and name every group
- Release the commit that was pushed, and give one up
- Ask what a repository holds that is nowhere else
- Add early builds, update channels and free numbers

## [0.20.0] - 2026-12-10

### Bug Fixes
- End a version in a text at the target after it
- Count build(deps) as an update of the stack
- Start Windows PowerShell without another's modules
- Ask only for the installers the page has files for
- Judge a tagged release by what is out
- Open the left column's menus again

### Documentation
- Show a release run with every step it has now

### Features
- Leave a member with a version of its own alone
- Take a release to its mirrors, and refuse to follow one
- Add worktrees, a start on a task, and submodule updates
- Worktrees, tasks and submodules in the window

## [0.19.0] - 2026-12-06

### Build
- Raise the MSRV to 1.95

### Features
- Blame a file and read its history from any commit
- A file's history and blame, with jumps and heat by age

### Breaking Changes
- Blame a file and read its history from any commit

## [0.18.0] - 2026-12-02

### Bug Fixes
- Keep the change focused while it is read again

### Features
- Command palette, Fork's keys and lines picked from the keyboard

## [0.17.0] - 2026-11-26

### Features
- Rebase by a plan, squash and absorb
- Rebase, squash and absorb
- Rebase by dragging, squash and absorb from the menus

## [0.16.0] - 2026-11-20

### Build
- Move to dowel-ui 1.0

### Features
- Merge, cherry-pick and revert, and resolve what they leave
- Merge, cherry-pick and revert, and resolve their conflicts
- Resolve conflicts in three panes, merge from the menus

### Testing
- Look for the editors' CSP nonce where they share it

## [0.15.0] - 2026-11-12

### Bug Fixes
- Name what a new branch follows, and a lone lost commit in the singular

### Features
- Check out, make, rename and delete branches and tags
- Branch, checkout and tag
- Branches and tags from the column and the graph

### Breaking Changes
- Git::tag takes (name, target, message: Option<&str>)
in place of (name, message, target), and makes a plain tag without one.

## [0.14.0] - 2026-11-09

### Bug Fixes
- Keep a list's grab zone off the line numbers beside it

### Documentation
- Fetch, pull, push and the remotes, in the window and the CLI

### Features
- Fetch, pull and push with progress, and keep the remotes
- Fetch, pull, push to every remote with a lease, and remote
- Fetch, pull and push from the window, and edit remotes

### Performance
- Give macOS its menu bar once the window is on the screen

### Testing
- Mark where a measured start spends its time before setup

### Breaking Changes
- Git::fetch takes Remotes, prune and a progress
listener, and returns what moved, in place of a remote and refspecs.
- `furca push --json` reports `pushed` and `failed`
remote by remote in place of `commit` and `remote`.

## [0.13.0] - 2026-11-09

### Bug Fixes
- Compare a stash entry's commit without a string per entry

### Documentation
- Describe picking lines, discarding and the stash in the window

### Features
- Take lines of a hunk, discard them, and keep a stash
- Run commands after the bump and commit what they change
- Pick lines to stage or discard, and stash from the window

### Breaking Changes
- Repository::stage_hunk and unstage_hunk are gone;
pass Picked::whole(hunk) to stage_lines and unstage_lines.

## [0.12.0] - 2026-11-07

### Bug Fixes
- Hold a release to one run at a time
- Hand the form back after an amend, and build the draft everywhere

### Documentation
- Describe committing and the console in the window
- Say what a git run keeps, and the git the window needs

### Features
- Tell the record of an install and a deploy by flag
- Stage files and hunks, commit and amend through git
- Say what is staged that would cost more later, and read a message
- Stage and commit from the window, with a console of what git ran

### Breaking Changes
- `Shipped` has `installed` and `deployed`, and

## [0.11.0] - 2026-11-06

### Bug Fixes
- Stop reading a week and a Friday the record no longer gives
- Wait for the publish workflow with no registries
- Draw a long list of files a screenful at a time
- Watch each folder on Linux, and leave out what git ignores

### CI
- Leave the full gate to CI, with the site's build in it

### Features
- Draw scrollbars that take no width
- Name the file that holds a target's program
- Tell a run as it goes, and print to whoever shows it
- Release a repository from a panel in the window

### Breaking Changes
- `Runner` takes `tell` in place of `say` and
`gate_to_stderr`; `Local` takes `output: Output` in place of
`to_stderr`; `Machine` gains `shell`.

## [0.10.0] - 2026-11-04

### Bug Fixes
- Take the fixed pulldown-cmark, leave a yanked async-executor
- Read the changelog headings the line's cliff.toml writes
- Take a new project's stack as the stack of its day

### Documentation
- Describe the working copy and show it in the window
- Keep the example of tag order out of the version bump

### Features
- List the working copy and hear it change
- List the working copy and diff either side of the index
- Show the working copy as files are saved
- Tick what a run proved on the release page

### Performance
- Open the first diff without waiting out Suspense

### Testing
- Hold a save to 50 ms and the first diff to 300 ms

## [0.9.0] - 2026-10-29

### Bug Fixes
- Keep a tab another start handed over before the window listened

### Build
- Give reverts a heading of their own

### Documentation
- Describe a commit's details, its change and the binaries named
- Show the window with a commit's details open

### Features
- Read what a commit changed, a file's lines, and a file's history
- Show a commit, its patches, and the history of one file
- Show a commit's details and a file's change under the graph

### Performance
- Read a commit's changes through one diff cache

### Testing
- Hold a 5 000-line diff to its 30 ms budget
- Time the first diff the window opens

## [0.8.0] - 2026-10-23

### Bug Fixes
- Let the window's IPC use Tauri's own protocol
- Keep every stage a measured start reports

### Documentation
- Describe the graph, its search and the history of one branch
- Show the graph as a library and list the gate as it runs

### Features
- Lay out the graph of a history in lanes
- Draw the graph, search it and show one branch's history

### Performance
- Send a new graph's first page with it
- Keep the window's IPC on messages on macOS

### Testing
- Print what each of the window's processes holds
- Hold the graph to holes, merges right of a commit and every row alone
- Measure the window's memory on Linux without promising it

### Reverts
- Keep the window's IPC on Tauri's own protocol on macOS too

### Breaking Changes
- Tips is no longer Copy and has a third variant.

## [0.7.0] - 2026-10-23

### CI
- Bundle and measure the window on three platforms

### Documentation
- Document the window, its sessions and its budgets

### Features
- Read what the window's left column shows
- Open repositories in tabs, in the line's own window

### Performance
- Put the window on the screen before its webview

### Testing
- Hold the tab in front when another moves past it

### Breaking Changes
- `branches[].upstream` in `furca refs --json` is an
object with `name`, `ahead` and `behind`, not the branch name.

## [0.6.0] - 2026-10-19

### Features
- Read where a repository stands, find repos by a pattern
- Show where every repository of the line stands

## [0.5.0] - 2026-10-14

### Bug Fixes
- Wait for the tag's other workflows once the registries hold the version

### Build
- Let a running furca be replaced and leave the PATH alone

### CI
- Check the action by the release it installs, not by a plan

### Documentation
- Document verify, the install proof and the tag trigger

### Features
- Verify, install and deploy what a release put out
- Put a held publish tag trigger back in the release commit
- Refuse installers that ask for a target never built

### Breaking Changes
- `[[post]] kind = "install"` in release.toml is now
`[post.install]` (with `bin` and `aliases`) and `[post.deploy]`; the
report loses `after`, and `Runner` asks for a `web` and a `machine`.

## [0.4.0] - 2026-10-11

### Build
- Install the CLI by the scripts only and stop publishing its crate

### CI
- Install the CLI in a workflow with the repository's own action

### Documentation
- Document running a release, push and checks

### Features
- Read a commit by any revision that names it
- Change a repository through git and read its upstream
- Run a release from the bump to the record, and resume it
- Read the address of a remote
- Run and resume a release, push and wait for CI, show checks

### Testing
- Format the read-a-commit test

### Breaking Changes
- `Error` is `#[non_exhaustive]` and has new variants for a failed or missing git; a match on it needs a wildcard arm.
- `Record` asks implementors for `shipped`, and `Error` is `#[non_exhaustive]` with new variants for the run.
- The furca crate gets no new versions on crates.io; install the CLI with tools/install.ps1 or tools/install.sh, or build it with `cargo install --git https://github.com/lacodda/furca furca`.

## [0.3.0] - 2026-10-05

### Bug Fixes
- Take the new changelog section as the release's own once bumped

### CI
- Publish the release engine and skip what crates.io holds
- Give jq its filter in the msrv job

### Documentation
- Write the example tag as vX.Y.Z

### Features
- Read the history since a revision, whole messages and the index
- Plan the next release from release.toml
- Plan a release and tell a no from an error

### Testing
- Hold furca to the release engine's checks

### Breaking Changes
- An error now exits 2 instead of 1, so a script can tell "could not answer" from the answer "no".

## [0.2.0] - 2026-09-26

### Performance
- Walk the graph lazily over generation numbers

### Testing
- Gate the speed budgets with a benchmark

### Documentation
- Publish the budgets and what each release measured
- Build the budgets page locally without the releases API

### Build
- Update the toolchain and dependencies

### CI
- Publish both crates on a tag again

### Breaking Changes
- `furca-core`'s `Error::Open` carries a boxed source instead of `gix::discover::Error`, which gix 0.88 removed.

## [0.1.0] - 2026-09-23

### Build
- Raise the MSRV to 1.88

### CI
- Ship the CLI archives only, with installers that unpack them

### Documentation
- Fill the readme out as a shopfront
- Document status, refs and log and install from the release

### Features
- Read refs and walk the history in topological date order
- Add refs and log, text by default and --json on request

### Testing
- Gate the docs address, the command pages and the installers
