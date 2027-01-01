<p align="center"><img src="https://raw.githubusercontent.com/lacodda/furca/main/assets/banner.svg" alt="furca" width="720"></p>

> A fast git client that stays out of your way: reads in-process through gitoxide, mutations through your own git - so hooks, credentials and LFS behave exactly as they do in a terminal.

<p align="center">
  <a href="https://github.com/lacodda/furca/actions"><img src="https://img.shields.io/github/actions/workflow/status/lacodda/furca/ci.yml?style=flat-square" alt="CI"></a>
  <a href="https://crates.io/crates/furca-core"><img src="https://img.shields.io/crates/v/furca-core?style=flat-square&label=furca-core" alt="furca-core on crates.io"></a>
  <a href="https://lacodda.github.io/furca/"><img src="https://img.shields.io/badge/docs-lacodda.github.io-blue?style=flat-square" alt="Docs"></a>
  <a href="https://github.com/lacodda/furca/blob/main/LICENSE"><img src="https://img.shields.io/github/license/lacodda/furca?style=flat-square" alt="License"></a>
</p>

## Why

Most git clients either reimplement git badly (breaking hooks, credential helpers, LFS, signing) or shell out to `git` for everything (paying a process-spawn cost on every read). Furca does neither: reads run through [gitoxide](https://github.com/GitoxideLabs/gitoxide) in-process, while mutations go through the system `git` CLI, so your config, hooks and credentials work exactly as they do in a terminal. See [ADR 0001](https://github.com/lacodda/furca/blob/main/docs/adr/0001-hybrid-git-engine.md).

## In a window

<p align="center"><img src="https://raw.githubusercontent.com/lacodda/furca/main/assets/window.png" alt="furca's window: repositories in tabs, branches in folders on the left, the graph of the history, and under it the chosen commit - its files, a binary and a git LFS file named with their sizes, and a change side by side" width="860"></p>

## In a terminal

```console
$ furca status
On main at 171154d, tracking origin/main

$ furca log --all -n 3
171154d 2026-09-17 Ada Author  docs: fill the readme out as a shopfront
d402e85 2026-09-17 Ada Author  chore: point components.json at the dowel registry
c8292c5 2026-09-04 Ada Author  build: raise the MSRV to 1.88
... more history; raise --limit (now 3)

$ furca refs --json | jq '.branches[0].upstream'
{ "name": "origin/main", "ahead": 1, "behind": 0 }
```

<!-- The tags below are other repositories' own: the release bump leaves them. -->
<!-- historical versions -->
```console
$ furca line "$HOME/src/*"
REPOSITORY  BRANCH  UPSTREAM    TAG     TAGGED      SINCE  ONLY HERE
api         main    up to date  v1.4.0  2026-10-02      0  -
notes       main    3 ahead     v0.2.1  2026-09-28      5  2 changed, 1 untracked, 3 unpushed

2 repositories: 1 settled, 1 with work only here.
```
<!-- /historical versions -->

- **Fast, and it says so.** Opening a 100 000-commit repository and reading the first 500 rows of its graph takes about 25 ms against a budget of 100 ms. The budgets are part of the gate, and every release publishes what it measured on [the budgets page](https://lacodda.github.io/furca/concepts/budgets/).
- **Parents after children, always.** `furca log` orders by the graph and uses time only to break ties, so a machine with a slow clock cannot put a parent above its child - the list draws as a graph top to bottom.
- **Every repository at a glance.** `furca line` reads a whole set of repositories at once - the ones your [rigger](https://lacodda.github.io/rigger/) record keeps, or a pattern - and says what each holds that is nowhere else yet: uncommitted, unpushed, stashed, and what has not been released since the last tag. See [line](https://lacodda.github.io/furca/reference/line/).
- **JSON for scripts and assistants.** Every command takes `--json`; the output is the engine's own types, not a second format kept in step by hand.
- **A release that runs itself.** `furca release plan` proposes the next free version and checks every shop window before a tag; `furca release run` carries it out - bump, changelog, gate, commit, push, CI, tag, publish - then verifies the page, registries and links, and proves the installed binary is its own build. It stops at the first red step; `resume` picks up after the fix. The window has the same run in a panel. See [release](https://lacodda.github.io/furca/reference/release/).
- **Green means every workflow.** `furca checks` and `furca push --wait-ci` answer for the whole commit: a workflow that was not started on it counts by its last run below, so a commit that touched only the docs does not pass for green over code that fails. See [checks](https://lacodda.github.io/furca/reference/checks/).
- **What a commit changed, binaries named.** `furca show` lists a commit's files with their lines, and says which are binaries or git LFS files and how large - before anyone opens a diff. `furca diff` prints the lines as `git diff` does. See [show](https://lacodda.github.io/furca/reference/show/).
- **Commits your hook has already read.** The window stages files, hunks and the lines you pick, and writes a Conventional Commit from its parts. What you do not want is discarded after a question; what is not ready goes to the stash. Your own `commit-msg` hook is asked as you type, and says what it says in its own words; line endings that changed, large files and an assistant's files are named before they go in. Every command it runs shows in a console. See [the window](https://lacodda.github.io/furca/guides/changes-and-commits/#committing).
- **Remotes as your git reaches them.** Fetch, pull and push - to one remote or to every one, a mirror included - run your own `git`, so its credential helper and ssh-agent answer and furca keeps no password. A first push sets the upstream, annotated tags go with the branch, and a force push is always a lease. See [push](https://lacodda.github.io/furca/reference/push/).
- **Conflicts in three panes.** A merge, a cherry-pick or a revert that meets a conflict stops halfway, and a bar says what is left and goes on or aborts. Ours and theirs sit level above the result, each conflict between git's markers with Ours, Theirs, Both or Base over it, and the result is an editor. The CLI gives an assistant the same blocks in JSON. See [the window](https://lacodda.github.io/furca/guides/merging-and-rebasing/#merging-and-conflicts).
- **History rewritten without an editor.** Rebase onto a branch, or by a plan: drag commits to another place, reword, squash, fix up, drop. Squash the last commits into one in a step that cannot conflict. Absorb a hunk into the commit it belongs to - fixup and autosquash under the hood - or change nothing if it does not fit. The CLI takes the same plan as JSON, and a commit left out of it is refused, not dropped. See [rebase](https://lacodda.github.io/furca/reference/rebase/).
- **A task in a worktree of its own.** `furca start` takes a branch, or the key of a [rigger](https://lacodda.github.io/rigger/) task card, and checks it out beside the repository, so what is open stays as it is; the window does the same and opens it in a tab. Removing a worktree first counts what is there and nowhere else. Submodules are brought to their recorded commits, and commits that would be left on no branch are named before anything moves. See [start](https://lacodda.github.io/furca/reference/start/).
- **Repositories in tabs, history as a graph.** The window opens a folder, a session, or every repository your rigger record keeps. The graph is drawn on a canvas a screen at a time, so 100 000 commits open like 100; under it, the chosen commit's files and a file's change, side by side or inline. See [the window](https://lacodda.github.io/furca/guides/the-window/).
- **The keyboard, as in Fork.** <kbd>Ctrl</kbd>+<kbd>K</kbd> opens a palette that runs any command and finds a branch, a tag, a commit or a changed file; the keys are Fork's where Fork has one, and <kbd>?</kbd> lists them all. A commit is read, and made, without a pointer: the hunks of a change are walked from the graph and the lists, and its lines picked and staged. See [the keyboard](https://lacodda.github.io/furca/guides/the-keyboard/).
- **Who changed a line, and what it was before.** A file opens in a view of its own: the commits that changed it, through its renames, and its blame - each line beside the commit that last changed it, heated by how long ago, so the code nobody has touched in a year reads as such. From a line, one key opens the change that made it, another the file before that change; Back returns. `furca blame` prints the same, read in-process, as `git blame` names it. See [blame](https://lacodda.github.io/furca/reference/blame/).
- **One engine, three doors.** `furca-core` is a plain Rust library; the CLI, the desktop window and the [MCP server](https://lacodda.github.io/furca/reference/mcp/) a coding assistant reads your repositories by are thin wrappers around it. See [ADR 0002](https://github.com/lacodda/furca/blob/main/docs/adr/0002-one-core-three-doors.md).

## Install

```powershell
irm https://raw.githubusercontent.com/lacodda/furca/main/tools/install.ps1 | iex   # Windows
```

```bash
curl -fsSL https://raw.githubusercontent.com/lacodda/furca/main/tools/install.sh | sh   # macOS, Linux
```

And the window, which says when there is a newer one and puts it in when you press the button:

```powershell
irm https://raw.githubusercontent.com/lacodda/furca/main/tools/install-window.ps1 | iex   # Windows
```

```bash
curl -fsSL https://raw.githubusercontent.com/lacodda/furca/main/tools/install-window.sh | sh   # macOS, Linux
```

## Status

**v0.24.0**, before 1.0: a command or a key may still change between minor versions. The command and the window - history, staging, commits, remotes, merges, rebases, releases - both install from the release. See the [CHANGELOG](https://github.com/lacodda/furca/blob/main/CHANGELOG.md).

## Documentation

Full documentation: [lacodda.github.io/furca](https://lacodda.github.io/furca/). Architecture decisions live in [docs/adr](https://github.com/lacodda/furca/tree/main/docs/adr).

## License

MIT (c) [Kirill Lakhtachev](https://lacodda.com)
