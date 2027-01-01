---
title: Branches and remotes
description: Fetch, pull and push from the window; make, check out, rename and delete branches and tags; start a task in a worktree of its own; and bring submodules where the repository records them.
---

What moves between this machine and a remote, and the names the work goes under. Each
of these runs your own `git`, so its credentials, hooks and configuration are the
ones the terminal has.

## Fetching, pulling and pushing

Above the history, beside **Stash**, are **Fetch**, **Pull** and **Push**, each with
a menu of the other ways to do it - from the keyboard <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>,
<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> and <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>,
the way each button does it. Each is a run of your own git: its credential
helper and ssh-agent answer for it, as in a terminal, and furca never asks for a
password and keeps none. **Pull** says how far the branch is behind its upstream
(`↓2`), **Push** how far ahead (`↑1`), as of the last fetch. Where the bar is short,
with the history's search beside them, the buttons go down to their icons and keep
their names for a pointer and a screen reader.

![The push menu open over the history: Push to every remote, Push to mirror, Push to origin, and Force push with a lease; the left column shows the two remotes, mirror and origin](../../../assets/window-remotes.png)

| Button | What it does | In its menu |
| --- | --- | --- |
| **Fetch** | Fetches every remote: their branches and tags as they are now. | Fetch and prune, which also takes away remote-tracking branches whose branch is gone; fetch one remote; **Add remote…**. |
| **Pull** | Pulls the branch it follows into the current one, as your git is configured to - `pull.rebase`, `pull.ff`. A merge takes git's own message; no editor opens. | Pull, merging; pull, rebasing your commits on top; pull only if it fast-forwards. |
| **Push** | Pushes the current branch where it goes: its `pushRemote`, `remote.pushDefault` or the remote it follows, or the only remote, or `origin`. A branch that follows nothing follows the one it is pushed to from then on. | Push to every remote, one after another; push to one remote; **Force push with a lease…**. |

The annotated tags on the history a push sends go with it, so a release tag reaches
a mirror as it reaches the main remote; a plain tag stays. **Force push with a
lease** asks first and says how many commits there the branch does not have: it
replaces the remote's branch only if that still holds what the last fetch saw, so
what someone pushed since makes git refuse, and nothing is lost. There is no force
without a lease.

While a run goes, the buttons wait for it, and the foot of the window says what it
is doing in git's own words - `Pushing to origin · Writing objects 45%` - and then
what came of it. What git refused is shown under the bar, in its words, until you
put it away or start the next run; every remote that refused a push to every remote
is said apart, after the ones that took it. Staging goes on while a fetch runs; a
pull waits for staging, and staging for a pull. While a release runs in the
repository, a push, a pull and a change to the remotes wait for it - the release
pushes and tags itself.

A right click on a remote in the left column - or the menu key with the column's
cursor on it - fetches it, prunes it, edits its name and address, or removes it, once
you have said so. On **Remotes** itself it fetches them all or adds one; a remote
added is fetched at once. Renaming moves its remote-tracking branches, and the
branches that follow it follow it under the new name; removing one leaves the remote
itself untouched. The address is shown without a password written into it, and one
kept there stays unless you change the address. See
[ADR 0021](https://github.com/lacodda/furca/blob/main/docs/adr/0021-a-remote-is-reached-by-git-and-heard-as-it-goes.md).

A key with a passphrase that is not in ssh-agent, or a server ssh has never met,
cannot be answered from the window: git's words say so, with where to do it once -
`ssh-add`, or `ssh` to the host in a terminal.

## Branches and tags

A right click on a branch, a remote branch or a tag in the left column - or the
menu key with the column's cursor on it - says what can be done to it, and so does
a right click on a commit of the graph. Each is a run of your own git, so a
`post-checkout` hook runs as in a terminal. The palette does the same from the
keyboard: <kbd>Ctrl</kbd>+<kbd>B</kbd> asks which branch to check out,
<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd> and <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd>
make a branch or a tag at the commit chosen, and <kbd>F2</kbd> renames the current
branch - see [the keyboard](/furca/guides/the-keyboard/).

![The menu of a branch in the left column: Check out, Check out in a worktree of its own, New branch from it, New tag on it, Merge it into main, Rebase main onto it, Rename, Follow a remote branch, Stop following origin/feature/orbit-view, and Delete](../../../assets/window-branches.png)

| Over | In its menu |
| --- | --- |
| **A branch** | Check it out, here or in a worktree of its own - or open the worktree it is checked out in already; a new branch or a new tag on it; merge it into the current branch; rename it; have it follow a remote branch, or stop following one; delete it. |
| **A remote branch** | Check it out as the local branch of its name - made to follow it when there is none, the one there when it follows it already - here or in a worktree of its own; a new branch from it; merge it into the current branch; delete it on its remote. |
| **A tag** | Check it out on no branch; a new branch from it; merge it into the current branch; push it to a remote, or to every one; delete it. |
| **A commit of the graph** | Check out a branch that is on it; check the commit out on no branch; a new branch or a new tag on it; merge it into the current branch; cherry-pick it onto the current branch; revert it. |
| **Branches**, **Tags** | A new branch, or a new tag, on the commit `HEAD` is on. |

A new branch is checked out once it is made, unless you clear the box. It follows
nothing until its first push, and then its own name on the remote it went to - only
one made from a remote branch under that branch's own name follows it from the
start, whatever `branch.autoSetupMerge` says. A checkout carries your changes along
where they do not meet the files it checks out; where they do, git refuses in its
own words under the bar, and nothing moves. A commit or a tag is checked out on no
branch only when the menu says so; the bar then says **Detached HEAD**, and the graph
marks the commit `HEAD`.

Deleting a branch counts first what only it holds: the commits no other branch,
remote branch or tag has. The question says how many go with it and where it was,
and the foot of the window says it again once it is gone - which is what it takes to
make it again. The branch `HEAD` is on cannot be deleted, nor one checked out in another
worktree: the menu says which directory holds it.

**Delete on origin…**, in the menu of a remote branch, deletes the branch there, for
everyone who works with that remote. The question counts the same way, over what is
here, and names the branch here that follows it, which stays. When somebody has
pushed to the branch since your last fetch it is not deleted: the bar says to fetch
and look again.

A new tag with a message is an annotated tag: a push of its branch takes it along.
Without one it is a bookmark that stays on this machine until it is pushed by name -
from its menu, or from the box under the message as it is made. Deleting a tag asks
which remotes to take it away from too, since a remote that keeps it gives it back
on the next fetch. Pushing a tag and taking it away from a remote are runs on a
remote like a push: the foot of the window says how far they have got. See
[ADR 0022](https://github.com/lacodda/furca/blob/main/docs/adr/0022-a-checkout-is-decided-by-the-core-and-made-by-git.md).

## Starting a task

A task begun in a worktree of its own leaves what is open here as it is: the files,
the index, the running build. **Start a task** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd>,
or the menu of **Worktrees**) asks for a branch, checks it out in a second working tree
beside the repository - `app.worktrees/fix-footer` - and opens it in a tab. It is
[`furca start`](/furca/reference/start/) in a window, and the same engine decides.

![The dialog that starts a task: the branch ACME-7364-tail-crosses-the-sun-at-perihelion, filled in from the first of three open task cards, starting at the main branch, and under them where it will be checked out](../../../assets/window-start.png)

| Field | |
| --- | --- |
| **Branch** | A new name, or a branch that is there already - here, or on one remote, which the new branch then follows. |
| **Open task cards** | The cards of [rigger](https://lacodda.github.io/rigger/) worked in this repository, then the ones worked nowhere yet. Choosing one fills in its branch; choosing it again lets it go. Without rigger, or with no open card, they are not there. |
| **Starts at** | Where a new branch begins: the main branch - the remote's when the one here is behind it - or any other branch. |

The line under them says what **Start** will do as you type: a new branch and from
where, a branch that is here already, or that the work is begun - and then the button
says **Open** and only opens its tab. A card that named no branch is told which one it
was begun on.

**Check out … in a worktree of its own** in the menu of a branch or a remote branch
does it without the dialog. git lets a branch be checked out in one worktree at a time,
so for a branch that is in another one already the menu says **Open the worktree with …**
in place of **Check out**.

**Remove…** in a worktree's menu takes its directory away, with everything in it, and
git's record of it. The branch stays. It asks first, and counts what is there and
nowhere else: changes that are not committed, commits made on no branch, submodules
checked out there. What has grown since the question is not taken: the window refuses
and you are asked again. A directory some program works in is refused whole, with nothing
removed. The repository itself, the worktree on show, a locked one and one a release is
running in stay. What a link or a junction in the directory points at - a shared
`node_modules` - is left alone. See
[ADR 0027](https://github.com/lacodda/furca/blob/main/docs/adr/0027-git-keeps-the-list-of-worktrees-and-furca-takes-the-directory-away.md)
and [worktree](/furca/reference/worktree/).

## Submodules

The menu of a submodule opens it in a tab, as the repository it is, and checks out the
commit the repository records for it: **Check out** when it is not checked out yet,
which clones it first, **Update to** when it stands at another commit. **Update every
submodule**, in the menu of **Submodules** and in the palette, does it for all of them.
Nothing is updated behind your back: a checkout or a pull that moves a recorded commit
leaves the submodule marked `moved`.

An update puts a submodule on no branch. When the commits it stands on were made on no
branch either, nothing would name them afterwards, so the window says how many there are
and in which submodule, and moves nothing until you answer. Changes that are not
committed there stay where they do not meet the files being checked out; where they do,
git refuses in its own words. See [submodule](/furca/reference/submodule/).
