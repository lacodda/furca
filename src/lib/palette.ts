import { useLayoutEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react'
import { matchCommands } from '@/components/ui/commands'

/*
 * What the palette lists besides the commands, and whether it is open.
 *
 * The commands come from dowel's list (`commands.tsx`), the one the keyboard
 * and the sheet of shortcuts read. Everything else the palette finds - the
 * branches and tags of the repository in front, the commits its history
 * search finds, the files that changed - is a source, declared by the view
 * that knows it for as long as that view is mounted, the way a command is. The
 * palette itself is the shell's and knows no repository.
 *
 * A prompt is the palette asked one question - "check out which branch?" -
 * with the entries that answer it and nothing else. A command that needs a
 * branch to act on opens one, so choosing the branch is the same box, keys and
 * matching as choosing the command was.
 */

/** One row of the palette. */
export interface Entry {
  /** Unique among the rows shown together: what the highlight compares. */
  id: string
  /** What the row says, and what the query is matched against. */
  label: string
  /** Small and faint at the end of the row: where it lives, a short id. */
  hint?: string
  icon?: ReactNode
  run: () => void
}

/** Rows under one heading. */
export interface Section {
  id: string
  label: string
  entries: Entry[]
}

/** The most rows one source shows: a palette is for something recognised, and
 * a hundred branches under the query helps nobody. */
export const MOST = 30

/** What a view offers the palette. */
export interface Source {
  id: string
  label: string
  /** The rows for a query. An empty query asks for what is worth showing
   * before anything is typed - the local branches, the files that changed -
   * or nothing. */
  find?: (query: string) => Entry[]
  /** Rows that take a moment - a search of the history. Called with the
   * query once typing pauses; hands over all the rows found so far each time
   * it finds more, saying when it is `done`, and returns what stops it. Not
   * called for an empty query. */
  search?: (query: string, found: (entries: Entry[], done: boolean) => void) => () => void
}

/** The palette asked one question. */
export interface Prompt {
  id: string
  /** What the field says before anything is typed: the question. */
  placeholder: string
  /** What is said when nothing answers it. */
  empty: string
  entries: Entry[]
}

/** The rows that answer a query, best first and at most `most` of them: every
 * word of the query in the label, in any order, as the palette matches
 * commands. */
export function matching(query: string, entries: readonly Entry[], most = MOST): Entry[] {
  return matchCommands(query, entries).slice(0, most)
}

interface State {
  open: boolean
  prompt: Prompt | null
  /** Counts the times it was opened, so each opening starts afresh. */
  opening: number
}

let state: State = { open: false, prompt: null, opening: 0 }
const listeners = new Set<() => void>()
const sources = new Map<number, readonly Source[]>()
let sourceList: Source[] = []
let nextToken = 0

function changed(): void {
  for (const listener of listeners) listener()
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** Opens the palette on everything, or on one question. */
export function openPalette(prompt: Prompt | null = null): void {
  state = { open: true, prompt, opening: state.opening + 1 }
  changed()
}

export function closePalette(): void {
  if (!state.open) return
  state = { ...state, open: false }
  changed()
}

/** Whether the palette is open, and on what. */
export function usePalette(): State {
  return useSyncExternalStore(subscribe, () => state)
}

/** Every source declared now, in the order of the tree they were declared in. */
export function usePaletteSources(): readonly Source[] {
  return useSyncExternalStore(subscribe, () => sourceList)
}

function relist(): void {
  sourceList = [...sources].sort(([left], [right]) => left - right).flatMap(([, list]) => list)
  changed()
}

/**
 * Offers the palette these sources for as long as the calling component is
 * mounted. The functions may be written inline: the palette calls whichever
 * are newest when it asks.
 */
export function useSources(list: readonly Source[]): void {
  const latest = useRef(list)
  // Taken at the first render, so a parent's sources come before a child's.
  const [token] = useState(() => nextToken++)
  const ids = list.map((source) => `${source.id}\u0000${source.label}`).join('\u0001')

  useLayoutEffect(() => {
    latest.current = list
  })

  useLayoutEffect(() => {
    // The palette reads through these, so the newest functions answer.
    const live = latest.current.map(
      (source, index): Source => ({
        id: source.id,
        label: source.label,
        find: source.find && ((query) => latest.current[index]?.find?.(query) ?? []),
        search:
          source.search &&
          ((query, found) =>
            latest.current[index]?.search?.(query, found) ??
            (() => {
              /* nothing to stop */
            })),
      }),
    )
    sources.set(token, live)
    relist()
    return () => {
      sources.delete(token)
      relist()
    }
    // What a source is called is what makes it another source; its functions
    // are read through `latest`.
  }, [token, ids])
}
