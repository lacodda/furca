import { useSyncExternalStore } from 'react'
import type { Blame } from './generated/Blame'
import type { BlameHunk } from './generated/BlameHunk'
import type { FileLog } from './generated/FileLog'

/*
 * The view of one file: the commits that changed it, and the chosen one's
 * change or its blame.
 *
 * Where the view stands is a position - the commit its history is read from,
 * the file's path there, the revision chosen in that history and the line to
 * show - and a jump is a new position: to the change that made a line, to the
 * file before that change. The positions are kept as a browser keeps pages,
 * so Back returns to where the reader was before the jump, scrolled to the
 * line they jumped from.
 *
 * Kept per repository while the window is: going back to a tab finds its file
 * where it was left. Nothing here talks to the app - the sums are tested on
 * their own, and `FileView.tsx` reads through them.
 */

/** Which side of the chosen revision the right of the view shows. */
export type Pane = 'change' | 'blame'

/** Where the view of a file stands. */
export interface Position {
  /** The commit the history is read from: an id, or `HEAD`. */
  root: string
  /** The file's path in that commit. */
  path: string
  /** The revision chosen in the history, by its commit; `null` for the
   * newest. */
  chosen: string | null
  /** The line to show, counted from 0, once the blame is drawn. */
  line: number | null
  /** The commit to start again from when `chosen` is not in the history of
   * `root`: a commit of another branch, opened from its details. */
  otherwise?: string
}

export interface FileState {
  /** The positions visited, oldest first. */
  stack: Position[]
  /** The one on show. */
  at: number
  pane: Pane
  /** Counts the times it was opened from elsewhere, so the repository's view
   * can turn to it each time. */
  opened: number
}

const states = new Map<string, FileState>()
const listeners = new Set<() => void>()

function changed(): void {
  for (const listener of listeners) listener()
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

function set(repo: string, next: FileState | null): void {
  if (next === null) states.delete(repo)
  else states.set(repo, next)
  changed()
}

/** The file open in the repository at `repo`, or `null`. */
export function useFileView(repo: string): FileState | null {
  return useSyncExternalStore(subscribe, () => states.get(repo) ?? null)
}

/** Where the view of `state` stands now. */
export function current(state: FileState): Position {
  return state.stack[state.at] ?? state.stack[0]!
}

/** Opens a file on `pane`, as the only position: a file opened afresh does
 * not go back to the one before it. */
export function openFile(repo: string, position: Position, pane: Pane): void {
  set(repo, { stack: [position], at: 0, pane, opened: (states.get(repo)?.opened ?? 0) + 1 })
}

export function closeFile(repo: string): void {
  set(repo, null)
}

/** The positions after a jump to `next` from where `state` stands: what was
 * ahead of it is forgotten, as a browser forgets the pages ahead of a link
 * followed. `line` keeps the line the jump was made from on the position left,
 * so Back comes back to it. */
export function jumped(state: FileState, next: Position, line: number | null = null): FileState {
  const here = current(state)
  const kept = state.stack.slice(0, state.at)
  kept.push(line === null ? here : { ...here, line })
  return { ...state, stack: [...kept, next], at: kept.length }
}

/** Jumps to `next`. */
export function goTo(repo: string, next: Position, line: number | null = null): void {
  const state = states.get(repo)
  if (state !== undefined) set(repo, jumped(state, next, line))
}

/** Moves `by` positions back (negative) or forward, when there are any. */
export function stepped(state: FileState, by: number): FileState {
  const at = Math.min(Math.max(state.at + by, 0), state.stack.length - 1)
  return at === state.at ? state : { ...state, at }
}

export function step(repo: string, by: number): void {
  const state = states.get(repo)
  if (state !== undefined) set(repo, stepped(state, by))
}

/** Changes the position on show in place: another revision chosen in the same
 * history is not a jump. */
export function replace(repo: string, change: (position: Position) => Position): void {
  const state = states.get(repo)
  if (state === undefined) return
  const stack = [...state.stack]
  stack[state.at] = change(current(state))
  set(repo, { ...state, stack })
}

export function setPane(repo: string, pane: Pane): void {
  const state = states.get(repo)
  if (state !== undefined && state.pane !== pane) set(repo, { ...state, pane })
}

/** The revision chosen in `log`: the one `position` names when the history has
 * it, else the newest. */
export function chosenIn(log: FileLog, position: Position): number {
  if (log.commits.length === 0) return -1
  if (position.chosen === null) return 0
  const at = log.commits.findIndex((revision) => revision.commit.id === position.chosen)
  return at === -1 ? 0 : at
}

/** Whether the history read for `position` lacks the revision it asks for -
 * a commit that is not on the line `root` came by - so the view starts again
 * from that commit. */
export function missing(log: FileLog, position: Position): boolean {
  return (
    position.chosen !== null &&
    position.otherwise !== undefined &&
    !log.commits.some((revision) => revision.commit.id === position.chosen)
  )
}

/** The hunk of a blame a line is in. */
export function hunkAt(blame: Blame, line: number): BlameHunk | null {
  let low = 0
  let high = blame.hunks.length - 1
  while (low <= high) {
    const middle = (low + high) >> 1
    const hunk = blame.hunks[middle]!
    if (line < hunk.lines.start) high = middle - 1
    else if (line >= hunk.lines.start + hunk.lines.count) low = middle + 1
    else return hunk
  }
  return null
}

/** Where a line came from: the commit that made it, the file's path there,
 * the line in that file, and the path the file had before the commit - `null`
 * when the commit added it. */
export interface Origin {
  commit: string
  path: string
  line: number
  before: string | null
}

export function originOf(blame: Blame, line: number): Origin | null {
  const hunk = hunkAt(blame, line)
  if (hunk === null) return null
  return { commit: hunk.commit, path: hunk.path, line: hunk.origin + (line - hunk.lines.start), before: hunk.previous }
}

/**
 * The position that shows the change a line came from. In the history on
 * show, when that has the commit under the same path, the commit is chosen
 * there and the newer revisions stay above it; otherwise the history starts
 * again from the commit itself - one on a branch merged in, past the first
 * parents the history follows.
 */
export function toChange(log: FileLog | null, here: Position, origin: Origin): Position {
  const inHistory = log?.commits.some((revision) => revision.commit.id === origin.commit && revision.change.path === origin.path) === true
  return inHistory
    ? { root: here.root, path: here.path, chosen: origin.commit, line: origin.line }
    : { root: origin.commit, path: origin.path, chosen: origin.commit, line: origin.line }
}

/** The position that shows the file as it was before the change a line came
 * from: its history read from that commit's first parent, under the path the
 * file had there - the old one, when the change moved it. The line stays about
 * where it was; the change made it, so the file before has only what was
 * around it. `null` when the change added the file: there is no before. */
export function beforeChange(origin: Origin): Position | null {
  if (origin.before === null) return null
  return { root: `${origin.commit}^`, path: origin.before, chosen: null, line: origin.line }
}

/** The position that reads the history from HEAD again, with `chosen` - the
 * revision on show - still chosen. Its path is the one the view was opened
 * with, when that was read from HEAD: the file as it is now, whose history
 * takes in the old paths a walk back went to. Otherwise the path on show. */
export function backToHead(state: FileState, chosen: string | null): Position {
  const opened = state.stack[0]
  const path = opened !== undefined && opened.root === 'HEAD' ? opened.path : current(state).path
  return { root: 'HEAD', path, chosen, line: null }
}

/** When the blame drawn next should take the focus: a jump made from the
 * keyboard in one blame lands in the next, and the keys go on there. Asked
 * within a few seconds, so a blame drawn much later does not take the focus
 * from wherever the reader went in the meantime. */
let focusWanted = 0

export function wantBlameFocus(): void {
  focusWanted = Date.now()
}

export function takeBlameFocus(): boolean {
  const wanted = Date.now() - focusWanted < 5000
  focusWanted = 0
  return wanted
}

/** How recently a line was changed, as one of five steps: 5 within a week of
 * `now`, then a month, three months and a year, and 1 for anything older. The
 * steps are dowel's heat ramp, and the legend names the same bounds. */
export type Heat = 1 | 2 | 3 | 4 | 5

const DAY = 24 * 60 * 60
/** The ages, in seconds, under which a line is in steps 5, 4, 3 and 2. */
export const HEAT_BOUNDS = [7 * DAY, 30 * DAY, 90 * DAY, 365 * DAY] as const

export function heatOf(seconds: number, now: number): Heat {
  const age = Math.max(0, now - seconds)
  const under = HEAT_BOUNDS.findIndex((bound) => age < bound)
  return (under === -1 ? 1 : 5 - under) as Heat
}
