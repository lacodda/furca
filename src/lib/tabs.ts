import type { WindowState } from './generated/WindowState'

/*
 * The open tabs, for what is drawn inside one of them.
 *
 * The tabs are the shell's: it holds the state the store answers with, and
 * draws it. A worktree opened from the left column, or removed, changes them
 * from deep inside a repository's view, so the shell says here how, and the
 * view asks.
 */

interface Tabs {
  /** Opens the repository at `path` in a tab, or brings its tab forward, and
   * says `note` above it. */
  open: (path: string, note: string | null) => void
  /** The repository at `path` is gone, and its tab with it: draws `state`. */
  gone: (path: string, state: WindowState) => void
}

let tabs: Tabs | null = null

/** The shell, saying how its tabs are opened; returns what takes it back. */
export function answerForTabs(answer: Tabs): () => void {
  tabs = answer
  return () => {
    if (tabs === answer) tabs = null
  }
}

export function openInTab(path: string, note: string | null = null): void {
  tabs?.open(path, note)
}

export function tabGone(path: string, state: WindowState): void {
  tabs?.gone(path, state)
}
