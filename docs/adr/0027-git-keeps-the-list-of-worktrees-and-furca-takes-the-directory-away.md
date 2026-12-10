# 0027 — git keeps the list of worktrees and furca takes the directory away

Date: 2026-12-09
Status: Accepted.

## Context

v0.20 lists, makes, opens and removes worktrees, begins a task in one of its own, and brings submodules to the commits recorded for them - from the CLI and from the window.

ADR 0001 has every change go through the system `git`. For a worktree that is right on the way in and wrong on the way out. `git worktree remove`, as Git for Windows 2.42 does it, walks through a junction it meets: a worktree with an ignored `node_modules/pack` pointing outside it was removed with exit status 0, and the directory at the other end was left empty. A package manager fills `node_modules` with junctions, and a person makes one to share a build cache. `git clean -dx` does not do this; `git worktree remove` does. It also stops where it meets a file some program holds open, with half the directory gone and the worktree still listed.

Starting work has a question of its own: from where. `git worktree add ../topic` takes `HEAD`, which is wherever the person happened to be - on another task, as often as not.

## Decision

- **The list is read in-process; git makes and forgets.** `Repository::worktrees` reads the records in the common git directory and each `HEAD` file, without opening a repository per worktree. `git worktree add` makes one - with `-b`, `--track` or `--no-track`, as ADR 0022 decides what follows what - and `git worktree remove` forgets one.
- **furca takes the directory away.** It is renamed beside itself first. On Windows that fails at once while anything works in it, and nothing has changed: the worktree goes whole or not at all. Then git is told to remove a worktree that is not there, which only takes it off the list; if git refuses, the directory is put back. Then the standard library deletes it, which removes a link and does not follow it. This is the one change to a working tree that git does not make, and the reason is data outside the repository.
- **What would be lost is counted before, as for a branch** (ADR 0022): paths not committed, commits on no branch that no ref holds, and submodules checked out there, whose repositories live in the worktree's own git directory. None, and it goes; some, and it is refused with what they are - `Error::Unkept` in the core, a question in the window, `--force` in the CLI. Ignored files are not counted, and the window says they go. The main worktree, the one asked in and a locked one are refused either way.
- **Work starts from the main branch, not from `HEAD`** (`Repository::trunk`): the branch `origin/HEAD` names, or `main`, or `master` - the local one when it has everything the remote's has, and the remote's otherwise. A branch that is there, here or on one remote, is taken as it is.
- **A start said twice is said once.** A branch checked out in a worktree already is begun, and the answer is where. An assistant can ask for the directory of its task without knowing whether it was there before.
- **Worktrees go in one directory beside the repository**, `app.worktrees/feature-login`: not inside it, where a status would list them and a watcher walk them, and not among the person's projects. The directory goes when the last of them does.
- **A task's branch is rigger's to say.** `rigger task show --json` documents the branch a card is worked on; furca reads it, proposes one from the key and the title when there is none, and writes the one it began on back with `rigger task link`. Without rigger a branch's name is all it takes.
- **A submodule's update is git's, after one question.** `git submodule update --init --recursive` leaves commits made on a detached `HEAD` with nothing naming them, and says nothing. Those are counted first and refused, as a deletion is.

## Consequences

**Positive.** Removing a worktree cannot reach outside it on any system. A removal that cannot finish does not begin. Every door says the same of what would be lost.

**Negative.** A directory that is moved aside and then cannot be deleted - a permission, a disk gone - is left under another name, which the error gives. Counting the losses reads the worktree's status, which on a large one is a moment's wait before the question. If Git for Windows stops following junctions, the rename is still what makes a removal whole, so it stays.
