import type { Hunk } from './generated/Hunk'
import type { Picks, Side } from './picks'

/*
 * The keyboard's cursor over the lines of a change, for picking them without
 * a pointer.
 *
 * It walks only the lines that can be picked - the changed ones - in the order
 * a reader meets them in one column: each hunk's removed lines, then its added
 * ones. Two columns show the same lines side by side, and the cursor walks
 * them in the same order, crossing from one column to the other inside a
 * hunk: one order for both layouts, so a key does the same thing in either.
 *
 * The cursor is where it stands and where its range began: Shift and an arrow
 * stretch the range, a plain arrow folds it back onto the cursor, and a jump to
 * a hunk takes the whole hunk, which is how a hunk is picked from the
 * keyboard.
 */

/** A changed line: the side it is on and its place there, from 0. */
export interface Place {
  side: Side
  line: number
}

/** Places in `changedLines` order: where the cursor is, and where its range
 * began. */
export interface Cursor {
  at: number
  anchor: number
  /** Put here, not brought by a key: on the first line as the focus came in, or
   * on what is next once the lines before it were staged. The hunk it stands
   * in has not been taken yet, so a jump forward takes that one and does not
   * pass over it. */
  landed?: true
}

/** The cursor a change just gone into has: on its first line. */
export const ENTERED: Cursor = { at: 0, anchor: 0, landed: true }

/** Every changed line of `hunks`, in the order the cursor walks them, with the
 * hunk each is in. */
export function changedLines(hunks: readonly Hunk[]): { places: Place[]; hunkOf: number[] } {
  const places: Place[] = []
  const hunkOf: number[] = []
  hunks.forEach((hunk, index) => {
    for (const side of ['before', 'after'] as const) {
      const { start, count } = hunk[side]
      for (let line = start; line < start + count; line++) {
        places.push({ side, line })
        hunkOf.push(index)
      }
    }
  })
  return { places, hunkOf }
}

const clamp = (value: number, count: number) => Math.min(Math.max(value, 0), count - 1)

/** The cursor a line down (`step` 1) or up (-1); with `extend`, the range
 * stretches with it. From no cursor, the first line. `null` with no lines. */
export function moved(cursor: Cursor | null, count: number, step: 1 | -1, extend: boolean): Cursor | null {
  if (count === 0) return null
  if (cursor === null) return { at: 0, anchor: 0 }
  const at = clamp(cursor.at + step, count)
  return { at, anchor: extend ? cursor.anchor : at }
}

/** The cursor on the whole of the next hunk (`step` 1) or the one before
 * (-1): the cursor at its first line, the range to its last. From no cursor,
 * the first hunk; from one that landed in a hunk, that hunk. */
export function toHunk(cursor: Cursor | null, hunkOf: readonly number[], step: 1 | -1): Cursor | null {
  if (hunkOf.length === 0) return null
  const hunks = hunkOf[hunkOf.length - 1]! + 1
  const from = cursor === null ? (step === 1 ? -1 : hunks) : hunkOf[cursor.at]!
  const next = cursor?.landed === true && step === 1 ? from : from + step
  const hunk = Math.min(Math.max(next, 0), hunks - 1)
  const first = hunkOf.indexOf(hunk)
  const last = hunkOf.lastIndexOf(hunk)
  return { at: first, anchor: last }
}

/** The lines the cursor covers, as picks. */
export function covered(cursor: Cursor | null, places: readonly Place[]): Picks {
  const before = new Set<number>()
  const after = new Set<number>()
  if (cursor !== null) {
    for (let index = Math.min(cursor.at, cursor.anchor); index <= Math.max(cursor.at, cursor.anchor); index++) {
      const place = places[index]
      if (place === undefined) continue
      ;(place.side === 'before' ? before : after).add(place.line)
    }
  }
  return { before, after }
}

/** `picks` with `range` picked - or let go, when every line of it is picked
 * already: the one key picks and lets go, as a press on a number does. */
export function toggled(picks: Picks, range: Picks): Picks {
  const all = [...range.before].every((line) => picks.before.has(line)) && [...range.after].every((line) => picks.after.has(line))
  const set = (side: Side) => {
    const lines = new Set(picks[side])
    for (const line of range[side]) {
      if (all) lines.delete(line)
      else lines.add(line)
    }
    return lines
  }
  return { before: set('before'), after: set('after') }
}

/** The cursor on `place`, folded onto it; `null` when it is not a changed
 * line. */
export function cursorAt(places: readonly Place[], place: Place): Cursor | null {
  const index = places.findIndex((each) => each.side === place.side && each.line === place.line)
  return index === -1 ? null : { at: index, anchor: index }
}

/** The cursor kept over a change read again - after its lines were staged,
 * say - which has `count` changed lines now: at the same place in the walk as
 * near as there is one, folded onto it, so the next line is the one under it. */
export function keptOver(cursor: Cursor | null, count: number): Cursor | null {
  if (cursor === null || count === 0) return null
  const at = clamp(Math.min(cursor.at, cursor.anchor), count)
  return { at, anchor: at, landed: true }
}

/** Where a reader on `line` of `side` goes for the next hunk (`step` 1) or the
 * one before (-1), in a change that is only read: the line the hunk begins at
 * on that side. Read from where the reader is, not from the hunk gone to
 * last, so a scroll or a press in between is not forgotten. `null` with none
 * further that way. */
export function hunkFrom(hunks: readonly Hunk[], side: Side, line: number, step: 1 | -1): number | null {
  const starts = hunks.map((hunk) => hunk[side].start)
  const found = step === 1 ? starts.find((start) => start > line) : starts.findLast((start) => start < line)
  return found ?? null
}
