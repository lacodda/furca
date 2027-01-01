import { useSyncExternalStore } from 'react'
import { Channel } from '@tauri-apps/api/core'
import { api, failure } from './api'
import type { Adrift } from './generated/Adrift'
import type { Begun } from './generated/Begun'
import type { FastForward } from './generated/FastForward'
import type { Fetched } from './generated/Fetched'
import type { FileChange } from './generated/FileChange'
import type { Picked } from './generated/Picked'
import type { Progress } from './generated/Progress'
import type { Proceed } from './generated/Proceed'
import type { Pulled } from './generated/Pulled'
import type { Pushes } from './generated/Pushes'
import type { Reaching } from './generated/Reaching'
import type { RebaseTodo } from './generated/RebaseTodo'
import type { Reconcile } from './generated/Reconcile'
import type { Remotes } from './generated/Remotes'
import type { Deleted } from './generated/Deleted'
import type { Stepped } from './generated/Stepped'
import type { SubmodulesUpdated } from './generated/SubmodulesUpdated'
import type { Switched } from './generated/Switched'
import type { TagDeletes } from './generated/TagDeletes'
import type { TagPushes } from './generated/TagPushes'
import type { Worktree } from './generated/Worktree'
import type { WorktreeLosses } from './generated/WorktreeLosses'
import { openInTab, tabGone } from './tabs'
import { worktreeName } from './worktrees'

/*
 * The runs the window makes on a repository's remotes and refs - fetch, pull,
 * push, prune; a checkout, a branch or a tag deleted, a tag pushed; a worktree
 * made or removed, submodules updated; a merge, a pick, a revert, a rebase, a
 * squash, an absorb and the steps of one halfway - one repository at a time,
 * kept per repository while the window is: the toolbar
 * draws which one is going and how far it has got, the foot of the window says
 * it in words, and what came of the last one stays until the next, or, when
 * it went well, for a few seconds.
 *
 * furca-desktop runs one of each kind at a time (src-tauri/src/remote.rs,
 * src-tauri/src/refs.rs); the window holds the buttons back while one goes, so
 * a second click is not queued behind the first without a word. What is made
 * in a dialog - a branch, a tag, a rename - says how it went in the dialog.
 */

export type Doing =
  | 'fetch'
  | 'pull'
  | 'push'
  | 'prune'
  | 'remove'
  | 'checkout'
  | 'delete-branch'
  | 'unfollow'
  | 'push-tag'
  | 'delete-tag'
  | 'start'
  | 'remove-worktree'
  | 'submodules'
  | Stepping

/** What brings commits together or rewrites them, and what goes on with it
 * once halfway. */
export type Stepping = 'merge' | 'cherry-pick' | 'revert' | 'rebase' | 'squash' | 'absorb' | Proceed

/** A run going now. */
export interface Run {
  doing: Doing
  /** The remote being reached, when they are reached one at a time. */
  remote: string | null
  /** How far its current phase has got, once git has said. */
  progress: Progress | null
}

/** What came of the last run. */
export type Outcome =
  | { ok: true; doing: 'fetch' | 'prune'; fetched: Fetched }
  | { ok: true; doing: 'pull'; pulled: Pulled }
  | { ok: true; doing: 'push'; pushes: Pushes }
  | { ok: true; doing: 'remove'; remote: string }
  | { ok: true; doing: 'checkout'; switched: Switched }
  | { ok: true; doing: 'delete-branch'; deleted: Deleted }
  | { ok: true; doing: 'unfollow'; branch: string }
  | { ok: true; doing: 'push-tag'; tag: string; pushes: TagPushes }
  | { ok: true; doing: 'delete-tag'; tag: string; deletes: TagDeletes }
  | { ok: true; doing: 'start'; begun: Begun }
  | { ok: true; doing: 'remove-worktree'; worktree: Worktree }
  | { ok: true; doing: 'submodules'; updated: SubmodulesUpdated }
  | { ok: true; doing: Stepping; stepped: Stepped }
  /** `reached` are the remotes that took it, when some did and some did not. */
  | { ok: false; doing: Doing; reason: string; reached?: string[] }

export interface Reach {
  run: Run | null
  outcome: Outcome | null
}

/** How long what went well stays on the screen. */
const SHOWN_FOR = 6000

const NOTHING: Reach = { run: null, outcome: null }
const entries = new Map<string, Reach>()
const timers = new Map<string, ReturnType<typeof setTimeout>>()
const listeners = new Set<() => void>()

function set(path: string, reach: Reach) {
  entries.set(path, reach)
  for (const listener of listeners) listener()
}

const subscribe = (listener: () => void) => {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** The run going on the repository at `path`, and what came of the last one. */
export function useReach(path: string): Reach {
  return useSyncExternalStore(subscribe, () => entries.get(path) ?? NOTHING)
}

/** Whether a run is going on the repository at `path` now. */
export function reaching(path: string): boolean {
  return (entries.get(path) ?? NOTHING).run !== null
}

/** Every run going on now. */
export function runsNow(): { path: string; doing: Doing }[] {
  return [...entries].flatMap(([path, { run }]) => (run === null ? [] : [{ path, doing: run.doing }]))
}

/** Takes away what came of the last run. */
export function dismiss(path: string) {
  clearTimeout(timers.get(path))
  set(path, { run: entries.get(path)?.run ?? null, outcome: null })
}

/** Runs `start` as `doing`, hearing how far it gets, and keeps what came of
 * it. Resolves with the outcome, whichever way it went. */
async function go(
  path: string,
  doing: Doing,
  start: (heard: Channel<Reaching>) => Promise<Outcome>,
  remote: string | null = null,
): Promise<Outcome> {
  clearTimeout(timers.get(path))
  set(path, { run: { doing, remote, progress: null }, outcome: null })
  const heard = new Channel<Reaching>()
  heard.onmessage = ({ remote: from, progress }) => {
    const now = entries.get(path)
    if (now?.run?.doing !== doing) return
    set(path, { ...now, run: { doing, remote: from ?? now.run.remote, progress } })
  }
  const outcome = await start(heard).catch((cause: unknown): Outcome => ({ ok: false, doing, reason: failure(cause) }))
  set(path, { run: null, outcome })
  if (outcome.ok) {
    timers.set(
      path,
      setTimeout(() => {
        if (entries.get(path)?.outcome === outcome) set(path, { run: null, outcome: null })
      }, SHOWN_FOR),
    )
  }
  return outcome
}

export function fetchFrom(path: string, from: Remotes, prune = false): Promise<Outcome> {
  const remote = from.to === 'named' ? from.name : null
  return go(path, 'fetch', (heard) => api.fetch(path, from, prune, heard).then((fetched): Outcome => ({ ok: true, doing: 'fetch', fetched })), remote)
}

export function pullInto(path: string, how: Reconcile): Promise<Outcome> {
  return go(path, 'pull', (heard) => api.pull(path, how, heard).then((pulled): Outcome => ({ ok: true, doing: 'pull', pulled })))
}

export function pushTo(path: string, to: Remotes, force = false): Promise<Outcome> {
  const remote = to.to === 'named' ? to.name : null
  return go(
    path,
    'push',
    (heard) =>
      api.push(path, to, force, heard).then((pushes): Outcome => {
        if (pushes.failed.length === 0) return { ok: true, doing: 'push', pushes }
        return { ok: false, doing: 'push', reason: refusals(pushes), reached: pushes.pushed.map((each) => each.remote) }
      }),
    remote,
  )
}

export function pruneRemote(path: string, name: string): Promise<Outcome> {
  return go(path, 'prune', () => api.remotePrune(path, name).then((fetched): Outcome => ({ ok: true, doing: 'prune', fetched })), name)
}

/** Removes the remote `name`; the window has asked first. */
export function removeRemote(path: string, name: string): Promise<Outcome> {
  return go(path, 'remove', () => api.remoteRemove(path, name).then((): Outcome => ({ ok: true, doing: 'remove', remote: name })), name)
}

/** Checks out the branch `name`: a local one, or a remote-tracking one as the
 * local branch that follows it. */
export function checkoutBranch(path: string, name: string): Promise<Outcome> {
  return go(path, 'checkout', () => api.checkout(path, name).then((switched): Outcome => ({ ok: true, doing: 'checkout', switched })))
}

/** Checks out the commit `revision` names, on no branch. */
export function checkoutCommit(path: string, revision: string): Promise<Outcome> {
  return go(path, 'checkout', () =>
    api.checkoutDetached(path, revision).then((switched): Outcome => ({ ok: true, doing: 'checkout', switched })),
  )
}

/** Deletes the branch `name`, which the window said holds `lost` commits
 * nothing else has. */
export function deleteBranch(path: string, name: string, lost: number): Promise<Outcome> {
  return go(path, 'delete-branch', () =>
    api.branchDelete(path, name, lost).then((deleted): Outcome => ({ ok: true, doing: 'delete-branch', deleted })),
  )
}

/** Deletes the remote branch `name` on `remote`, where the window said it
 * holds `lost` commits nothing else here has. */
export function deleteRemoteBranch(path: string, remote: string, name: string, lost: number): Promise<Outcome> {
  return go(
    path,
    'delete-branch',
    (heard) =>
      api.remoteBranchDelete(path, name, lost, heard).then((deleted): Outcome => ({ ok: true, doing: 'delete-branch', deleted })),
    remote,
  )
}

/** Has the branch `name` follow nothing. */
export function unfollow(path: string, name: string): Promise<Outcome> {
  return go(path, 'unfollow', () => api.branchFollow(path, name, null).then((): Outcome => ({ ok: true, doing: 'unfollow', branch: name })))
}

/** Pushes the tag `name` to the remotes `to` names. */
export function pushTag(path: string, name: string, to: Remotes): Promise<Outcome> {
  return go(
    path,
    'push-tag',
    (heard) =>
      api.tagPush(path, name, to, heard).then((pushes): Outcome => {
        if (pushes.failed.length === 0) return { ok: true, doing: 'push-tag', tag: name, pushes }
        return { ok: false, doing: 'push-tag', reason: refusals(pushes), reached: pushes.pushed.map((each) => each.remote) }
      }),
    to.to === 'named' ? to.name : null,
  )
}

/** Deletes the tag `name` here, and takes it away from `remotes` first; the
 * window has asked. */
export function deleteTag(path: string, name: string, remotes: string[]): Promise<Outcome> {
  return go(
    path,
    'delete-tag',
    (heard) =>
      api.tagDelete(path, name, remotes, heard).then((deletes): Outcome => {
        if (deletes.failed.length === 0) return { ok: true, doing: 'delete-tag', tag: name, deletes }
        return { ok: false, doing: 'delete-tag', reason: refusals(deletes), reached: deletes.remotes.map((each) => each.remote) }
      }),
    remotes.length === 1 ? (remotes[0] ?? null) : null,
  )
}

/** Checks the branch `name` out in a worktree of its own, and opens that in a
 * tab: the one it is in already, or a new one. */
export async function startOn(path: string, name: string): Promise<Outcome> {
  const outcome = await go(path, 'start', () =>
    api.start(path, name, null, null).then((begun): Outcome => ({ ok: true, doing: 'start', begun })),
  )
  if (outcome.ok && outcome.doing === 'start') openInTab(outcome.begun.started.worktree.path)
  return outcome
}

/** Removes `worktree`, which the window said loses `losses`, and its tab. */
export function removeWorktree(path: string, worktree: Worktree, losses: WorktreeLosses): Promise<Outcome> {
  return go(path, 'remove-worktree', () =>
    api.worktreeRemove(path, worktree.path, losses).then((state): Outcome => {
      tabGone(worktree.path, state)
      return { ok: true, doing: 'remove-worktree', worktree }
    }),
  )
}

/** Brings the submodules at `paths` - every one for none - to the commits
 * recorded for them. When that would leave commits behind that `left` does not
 * name, nothing moves, and the outcome says which: the window asks. */
export function updateSubmodules(path: string, paths: string[], left: Adrift[] = []): Promise<Outcome> {
  return go(path, 'submodules', (heard) =>
    api.submoduleUpdate(path, paths, left, heard).then((updated): Outcome => ({ ok: true, doing: 'submodules', updated })),
  )
}

/** Merges `name` into the branch `HEAD` is on. A merge that meets a conflict
 * went well: it stopped halfway, which the window shows. */
export function mergeInto(path: string, name: string, ff: FastForward): Promise<Outcome> {
  return go(path, 'merge', () => api.merge(path, name, ff).then((stepped): Outcome => ({ ok: true, doing: 'merge', stepped })))
}

/** Applies the change `commit` made onto `HEAD`. */
export function cherryPick(path: string, commit: string): Promise<Outcome> {
  return go(path, 'cherry-pick', () =>
    api.cherryPick(path, commit).then((stepped): Outcome => ({ ok: true, doing: 'cherry-pick', stepped })),
  )
}

/** Undoes the change `commit` made, with a new commit. */
export function revertCommit(path: string, commit: string): Promise<Outcome> {
  return go(path, 'revert', () => api.revert(path, commit).then((stepped): Outcome => ({ ok: true, doing: 'revert', stepped })))
}

/** Replays the current branch's commits on `onto`. One that meets a
 * conflict went well: it stopped halfway, which the window shows. */
export function rebaseOnto(path: string, onto: string): Promise<Outcome> {
  return go(path, 'rebase', () => api.rebase(path, onto).then((stepped): Outcome => ({ ok: true, doing: 'rebase', stepped })))
}

/** Replays the commits of the plan for `onto` as `todo` says. */
export function rebaseBy(path: string, onto: string | null, todo: RebaseTodo[]): Promise<Outcome> {
  return go(path, 'rebase', () =>
    api.rebaseInteractive(path, onto, todo).then((stepped): Outcome => ({ ok: true, doing: 'rebase', stepped })),
  )
}

/** Makes one commit of `commit` and every commit after it. */
export function squashTo(path: string, commit: string, message: string | null): Promise<Outcome> {
  return go(path, 'squash', () => api.squash(path, commit, message).then((stepped): Outcome => ({ ok: true, doing: 'squash', stepped })))
}

/** Puts what is staged into `commit`. */
export function absorbInto(path: string, commit: string): Promise<Outcome> {
  return go(path, 'absorb', () => api.absorb(path, commit).then((stepped): Outcome => ({ ok: true, doing: 'absorb', stepped })))
}

/** Puts lines of a file that is not staged into `commit`. */
export function absorbLinesInto(path: string, file: FileChange, picks: Picked[], commit: string): Promise<Outcome> {
  return go(path, 'absorb', () =>
    api.absorbLines(path, file, picks, commit).then((stepped): Outcome => ({ ok: true, doing: 'absorb', stepped })),
  )
}

/** Continues, skips or aborts the operation halfway. */
export function proceed(path: string, how: Proceed): Promise<Outcome> {
  return go(path, how, () => api.proceed(path, how).then((stepped): Outcome => ({ ok: true, doing: how, stepped })))
}

/** The commit `HEAD` is on after `outcome`, when it is a step that moved it:
 * what the graph goes to, so the commit just made is the one on show. */
export function movedHead(outcome: Outcome | null): string | null {
  if (outcome === null || !outcome.ok || !('stepped' in outcome)) return null
  const { from, to } = outcome.stepped
  return to !== null && to !== from ? to : null
}

/** What each remote that refused a push said, a remote at a time; git's own
 * words, as the console has them. */
export function refusals(pushes: { failed: { remote: string; error: string }[] }): string {
  return pushes.failed.map((failed) => `${failed.remote}: ${failed.error}`).join('\n\n')
}

/** A phase of progress in a few words: `Receiving objects 45%`, or the count
 * while git is still counting. */
export function progressWords(progress: Progress): string {
  const known = progress.total !== null && progress.total > 0
  const count = known
    ? `${String(Math.floor((Math.min(progress.done, progress.total ?? 0) * 100) / (progress.total ?? 1)))}%`
    : String(progress.done)
  return `${progress.phase} ${count}`
}

/** How a summary of an outcome that went well is said: the key of its words
 * and what goes in them. */
export interface Said {
  key: string
  values: Record<string, string | number>
}

export function summary(outcome: Outcome & { ok: true }): Said {
  switch (outcome.doing) {
    case 'fetch': {
      const remotes = outcome.fetched.remotes.join(', ')
      const count = outcome.fetched.moved.length
      return count === 0 ? { key: 'reach.fetchedNothing', values: { remotes } } : { key: 'reach.fetched', values: { remotes, count } }
    }
    case 'prune': {
      const remote = outcome.fetched.remotes.join(', ')
      const count = outcome.fetched.moved.length
      return count === 0 ? { key: 'reach.prunedNothing', values: { remote } } : { key: 'reach.pruned', values: { remote, count } }
    }
    case 'pull': {
      const { branch, upstream, from, to } = outcome.pulled
      return from === to ? { key: 'reach.upToDate', values: { branch, upstream } } : { key: 'reach.pulled', values: { branch, upstream } }
    }
    case 'remove':
      return { key: 'reach.removed', values: { remote: outcome.remote } }
    case 'checkout': {
      const { branch, commit, created, upstream } = outcome.switched
      if (branch === null) return { key: 'refs.checkedOutDetached', values: { at: commit === null ? '' : commit.slice(0, 7) } }
      if (created && upstream !== null) return { key: 'refs.checkedOutFollowing', values: { branch, upstream } }
      return { key: 'refs.checkedOut', values: { branch } }
    }
    case 'delete-branch': {
      const { name, target, lost } = outcome.deleted
      return { key: 'refs.deletedBranch', values: { name, at: target.slice(0, 7), count: lost } }
    }
    case 'unfollow':
      return { key: 'refs.unfollowed', values: { branch: outcome.branch } }
    case 'push-tag':
      return { key: 'refs.pushedTag', values: { tag: outcome.tag, remotes: outcome.pushes.pushed.map((each) => each.remote).join(', ') } }
    case 'delete-tag': {
      const remotes = outcome.deletes.remotes.map((each) => each.remote).join(', ')
      return remotes === ''
        ? { key: 'refs.deletedTag', values: { tag: outcome.tag } }
        : { key: 'refs.deletedTagThere', values: { tag: outcome.tag, remotes } }
    }
    case 'start': {
      const { branch, made, worktree } = outcome.begun.started
      return { key: made ? 'worktrees.started' : 'worktrees.already', values: { branch, path: worktree.path } }
    }
    case 'remove-worktree':
      return { key: 'worktrees.removed', values: { name: worktreeName(outcome.worktree) } }
    case 'submodules': {
      const { moved, adrift } = outcome.updated
      if (adrift.length > 0) return { key: 'worktrees.adriftTitle', values: {} }
      return moved.length === 0 ? { key: 'worktrees.inStep', values: {} } : { key: 'worktrees.updated', values: { count: moved.length } }
    }
    case 'merge':
    case 'cherry-pick':
    case 'revert':
    case 'rebase':
    case 'squash':
    case 'absorb':
    case 'continue':
    case 'skip':
    case 'abort':
      return stepped(outcome.doing, outcome.stepped)
    case 'push': {
      const pushed = outcome.pushes.pushed
      const branch = pushed[0]?.branch ?? ''
      const remotes = pushed.map((each) => each.remote).join(', ')
      const followed = pushed.find((each) => each.upstream_set)
      return followed
        ? { key: 'reach.pushedFollowing', values: { branch, remotes, remote: followed.remote } }
        : { key: pushed.some((each) => each.forced) ? 'reach.pushedForced' : 'reach.pushed', values: { branch, remotes } }
    }
  }
}

/** How a step of an operation is said: where it stopped, or where it left
 * `HEAD`. */
function stepped(doing: Stepping, step: Stepped): Said {
  const branch = step.branch ?? 'HEAD'
  const at = step.to === null ? '' : step.to.slice(0, 7)
  if (step.operation !== null) {
    const count = step.conflicts.length
    return count > 0
      ? { key: `merge.stoppedAt.${step.operation}`, values: { count } }
      : { key: `merge.stopped.${step.operation}`, values: {} }
  }
  if (doing === 'abort') return { key: 'merge.aborted', values: { branch, at } }
  if (doing === 'merge') {
    return step.made === 0 ? { key: 'merge.upToDate', values: { branch } } : { key: 'merge.merged', values: { branch, at, count: step.made } }
  }
  if (doing === 'cherry-pick') return { key: 'merge.picked', values: { branch, at } }
  if (doing === 'revert') return { key: 'merge.reverted', values: { branch, at } }
  if (doing === 'rebase') {
    return step.from === step.to ? { key: 'rebase.nothing', values: { branch } } : { key: 'rebase.rebased', values: { branch, at, count: step.made } }
  }
  if (doing === 'squash') return { key: 'rebase.squashed', values: { branch, at } }
  if (doing === 'absorb') return { key: 'rebase.absorbed', values: { branch, at, count: step.made } }
  return { key: 'merge.done', values: { branch, at } }
}
