import { useEffect, useRef, useState } from 'react'
import { api, failure } from './api'
import type { Blame } from './generated/Blame'
import type { Details } from './generated/Details'
import type { FileChange } from './generated/FileChange'
import type { FileDiff } from './generated/FileDiff'
import type { FileLog } from './generated/FileLog'
import type { Read } from './repos'
import { together } from './together'

/*
 * A commit's details and one file's change, read when the reader chooses
 * them.
 *
 * A commit never changes, so what was read of one is kept by its id - going
 * back to a commit shows it at once - up to a few dozen commits and files. A
 * file of the working copy is kept the same way, under a moment that moves on
 * when the file does.
 * Only the latest choice is answered: arrows held in the graph choose a row
 * every few milliseconds, and an answer for a row already left is dropped.
 * Until the new answer comes, the one before stays on the screen, marked as
 * the one before, rather than a spinner flashing between two commits.
 */

const KEPT = 64

/** The newest reads by key; the oldest goes when there are too many. */
class Kept<T> {
  private readonly values = new Map<string, T>()

  get(key: string): T | undefined {
    return this.values.get(key)
  }

  set(key: string, value: T) {
    this.values.delete(key)
    this.values.set(key, value)
    if (this.values.size > KEPT) {
      const oldest = this.values.keys().next().value
      if (oldest !== undefined) this.values.delete(oldest)
    }
  }
}

const details = new Kept<Details>()
const diffs = new Kept<FileDiff>()
const logs = new Kept<FileLog>()
/** `null` is a read too: the commit has no file there. */
const blames = new Kept<Blame | null>()

const READING = { state: 'reading' } as const

/** What a choice shows: its read, or - while that is on its way - the read
 * of the choice before, with `stale` set. */
export interface Shown<T> {
  read: Read<T>
  stale: boolean
}

function useLatest<T>(key: string | null, kept: Kept<T>, read: () => Promise<T>): Shown<T> | null {
  const [last, setLast] = useState<{ key: string; read: Read<T> } | null>(null)
  // The key says what to read; the function is only how, and a new one on
  // every render is not a reason to read again.
  const reader = useRef(read)
  useEffect(() => {
    reader.current = read
  })

  useEffect(() => {
    if (key === null || kept.get(key) !== undefined) return
    let current = true
    reader.current().then(
      (value) => {
        kept.set(key, value)
        if (current) setLast({ key, read: { state: 'read', value } })
      },
      (cause: unknown) => {
        if (current) setLast({ key, read: { state: 'failed', reason: failure(cause) } })
      },
    )
    return () => {
      current = false
    }
  }, [key, kept])

  if (key === null) return null
  const value = kept.get(key)
  if (value !== undefined) return { read: { state: 'read', value }, stale: false }
  if (last?.key === key) return { read: last.read, stale: false }
  return last === null ? { read: READING, stale: false } : { read: last.read, stale: true }
}

/** The commit `id` of the repository at `path`, as a reader opens it. */
export function useDetails(path: string, id: string | null): Shown<Details> | null {
  return useLatest(id === null ? null : `${path}\n${id}`, details, () => api.details(path, id ?? ''))
}

/** The commit `id` of the repository at `path` if it has been read already -
 * for the palette, which lists its files and must not read it again. */
export function detailsIfRead(path: string, id: string): Details | undefined {
  return details.get(`${path}\n${id}`)
}

/** How long a change already read waits for what it is drawn with. */
const DRAWN_WITH = 100

/** One file's change, in what `scope` says: a commit's id, which never
 * changes, or a moment of the working copy, which is read again at the next.
 *
 * `prepare` starts loading what the file at a path is drawn with - its
 * language - beside the read, and the change is shown once both are here:
 * shown before its language it is drawn twice, and the second drawing, not
 * the first, is the one the reader waits for. */
export function useFileDiff(
  path: string,
  scope: string,
  file: FileChange | null,
  prepare: (path: string) => Promise<unknown>,
): Shown<FileDiff> | null {
  return useLatest(file === null ? null : `${path}\n${scope}\n${file.path}`, diffs, () => {
    if (file === null) return Promise.reject(new Error('no file'))
    markAsked()
    const read = api.fileDiff(path, file).then((diff) => {
      markStep('diff-read')
      return diff
    })
    return together(read, prepare(file.path), DRAWN_WITH)
  })
}

/** The history of `file` from `revision`, at most `limit` revisions. A history
 * read from `HEAD` is kept under the commit `HEAD` was on, `head`: it is
 * another history once `HEAD` moves. */
export function useFileLog(
  path: string,
  revision: string | null,
  file: string,
  limit: number,
  head: string | null,
): Shown<FileLog> | null {
  const key = revision === null ? null : `${path}
${revision === 'HEAD' ? `HEAD@${head ?? ''}` : revision}
${file}
${String(limit)}`
  return useLatest(key, logs, () => api.fileLog(path, revision ?? 'HEAD', file, limit))
}

/** `file` as the commit `revision` left it, with the commit of each line;
 * `null` when there is no file there. A commit never changes, so neither does
 * its blame. */
export function useBlame(path: string, revision: string | null, file: string): Shown<Blame | null> | null {
  return useLatest(revision === null ? null : `${path}
${revision}
${file}`, blames, () => api.blame(path, revision ?? 'HEAD', file))
}

/* The first diff the window opens is the one a measurement times, from the
 * moment it is asked for to the frame that shows it. */
let first: 'none' | 'asked' | 'shown' = 'none'
const steps: [string, number][] = []

function markAsked() {
  if (first !== 'none') return
  first = 'asked'
  void api.measured('diff-asked')
}

/** Notes a step on the way to the first diff. The steps are told with the
 * last one: telling each as it comes would be work inside what is timed. */
export function markStep(step: string) {
  if (first === 'asked') steps.push([step, performance.now()])
}

/** Tells a measurement a diff is on the screen: the first one only. */
export function markShown() {
  if (first !== 'asked') return
  first = 'shown'
  const now = performance.now()
  void api.measured(
    'diff-shown',
    steps.map(([step, at]) => [step, now - at] as const),
  )
}
