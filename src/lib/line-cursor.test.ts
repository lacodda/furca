import { describe, expect, it } from 'vitest'
import type { Hunk } from './generated/Hunk'
import { changedLines, covered, cursorAt, ENTERED, hunkFrom, keptOver, moved, toggled, toHunk } from './line-cursor'
import { NO_PICKS, pickedOf } from './picks'

/** Lines 2 and 3 replaced by two new ones, and one line added after line 9. */
const hunks: Hunk[] = [
  { before: { start: 2, count: 2 }, after: { start: 2, count: 2 } },
  { before: { start: 9, count: 0 }, after: { start: 9, count: 1 } },
]
const { places, hunkOf } = changedLines(hunks)

const sorted = (lines: ReadonlySet<number>) => [...lines].sort((a, b) => a - b)

describe('the cursor over the changed lines', () => {
  it('walks each hunk removed lines first, then added, and nothing else', () => {
    expect(places).toEqual([
      { side: 'before', line: 2 },
      { side: 'before', line: 3 },
      { side: 'after', line: 2 },
      { side: 'after', line: 3 },
      { side: 'after', line: 9 },
    ])
    expect(hunkOf).toEqual([0, 0, 0, 0, 1])
  })

  it('starts on the first line, stops at either end, and folds the range back on a plain step', () => {
    let cursor = moved(null, places.length, 1, false)
    expect(cursor).toEqual({ at: 0, anchor: 0 })
    cursor = moved(cursor, places.length, -1, false)
    expect(cursor).toEqual({ at: 0, anchor: 0 })
    cursor = moved(cursor, places.length, 1, true)
    cursor = moved(cursor, places.length, 1, true)
    expect(cursor).toEqual({ at: 2, anchor: 0 })
    cursor = moved(cursor, places.length, 1, false)
    expect(cursor).toEqual({ at: 3, anchor: 3 })
    for (let step = 0; step < 5; step++) cursor = moved(cursor, places.length, 1, false)
    expect(cursor).toEqual({ at: 4, anchor: 4 })
    expect(moved(null, 0, 1, false)).toBeNull()
  })

  it('takes a whole hunk on a jump, so one key picks it', () => {
    let cursor = toHunk(null, hunkOf, 1)
    expect(cursor).toEqual({ at: 0, anchor: 3 })
    const range = covered(cursor, places)
    expect(sorted(range.before)).toEqual([2, 3])
    expect(sorted(range.after)).toEqual([2, 3])
    cursor = toHunk(cursor, hunkOf, 1)
    expect(cursor).toEqual({ at: 4, anchor: 4 })
    // Past the last hunk it stays on it; back from the first it stays too.
    expect(toHunk(cursor, hunkOf, 1)).toEqual({ at: 4, anchor: 4 })
    expect(toHunk(toHunk(cursor, hunkOf, -1), hunkOf, -1)).toEqual({ at: 0, anchor: 3 })
    expect(toHunk(null, hunkOf, -1)).toEqual({ at: 4, anchor: 4 })
  })

  it('picks the range and lets it go with the same key, and the core gets exactly those lines', () => {
    const range = covered({ at: 1, anchor: 2 }, places)
    const picked = toggled(NO_PICKS, range)
    expect(pickedOf(picked, hunks)).toEqual([{ hunk: hunks[0], removed: [3], added: [2] }])
    // Part of the range picked: the key picks the rest rather than letting go.
    const more = toggled(picked, covered({ at: 1, anchor: 4 }, places))
    expect(sorted(more.after)).toEqual([2, 3, 9])
    expect(sorted(more.before)).toEqual([3])
    // All of it picked: the key lets it go, and leaves the rest alone.
    const less = toggled(more, covered({ at: 3, anchor: 4 }, places))
    expect(sorted(less.after)).toEqual([2])
    expect(sorted(less.before)).toEqual([3])
  })

  it('lands where a pointer pressed, on a changed line only', () => {
    expect(cursorAt(places, { side: 'after', line: 9 })).toEqual({ at: 4, anchor: 4 })
    expect(cursorAt(places, { side: 'after', line: 5 })).toBeNull()
  })

  it('keeps its place in the walk when the change is read again with fewer lines', () => {
    expect(keptOver({ at: 3, anchor: 1 }, 3)).toEqual({ at: 1, anchor: 1, landed: true })
    expect(keptOver({ at: 4, anchor: 4 }, 2)).toEqual({ at: 1, anchor: 1, landed: true })
    expect(keptOver({ at: 0, anchor: 0 }, 0)).toBeNull()
  })
})

describe('staging a change hunk by hunk', () => {
  /** Three hunks of one added line each, and what is left once the first went. */
  const added = (...lines: number[]): Hunk[] => lines.map((start) => ({ before: { start, count: 0 }, after: { start, count: 1 } }))
  const before = changedLines(added(1, 5, 9))
  const left = changedLines(added(5, 9))

  it('takes each hunk in turn, none passed over once the one before it is gone', () => {
    const first = toHunk(null, before.hunkOf, 1)
    expect(first).toEqual({ at: 0, anchor: 0 })
    // It is staged, and the file read again: the cursor is on the next one.
    const kept = keptOver(first, left.places.length)
    expect(covered(kept, left.places).after).toEqual(new Set([5]))
    const second = toHunk(kept, left.hunkOf, 1)
    expect(covered(second, left.places).after).toEqual(new Set([5]))
    // Taken and left where it is, it is passed by the next jump.
    expect(covered(toHunk(second, left.hunkOf, 1), left.places).after).toEqual(new Set([9]))
  })

  it('takes the first hunk of a change just gone into, and a step of a line counts as moving', () => {
    expect(toHunk(ENTERED, before.hunkOf, 1)).toEqual({ at: 0, anchor: 0 })
    const stepped = moved(ENTERED, before.places.length, 1, false)
    expect(toHunk(stepped, before.hunkOf, 1)).toEqual({ at: 2, anchor: 2 })
    expect(toHunk({ at: 2, anchor: 2, landed: true }, before.hunkOf, -1)).toEqual({ at: 1, anchor: 1 })
  })
})

describe('the way from hunk to hunk in a change that is only read', () => {
  const walk = (from: number, step: 1 | -1) => {
    const seen: number[] = []
    for (let at = hunkFrom(hunks, 'after', from, step); at !== null; at = hunkFrom(hunks, 'after', at, step)) seen.push(at)
    return seen
  }

  it('goes through each hunk from either end, and stops there', () => {
    expect(walk(0, 1)).toEqual([2, 9])
    expect(walk(12, -1)).toEqual([9, 2])
  })

  it('goes on from where the reader is, not from the hunk gone to last', () => {
    expect(hunkFrom(hunks, 'after', 5, 1)).toBe(9)
    expect(hunkFrom(hunks, 'after', 5, -1)).toBe(2)
    expect(hunkFrom(hunks, 'after', 3, -1), 'to the top of the hunk one is in').toBe(2)
  })

  it('goes nowhere in a change of no lines', () => {
    expect(hunkFrom([], 'before', 0, 1)).toBeNull()
    expect(hunkFrom([], 'before', 0, -1)).toBeNull()
  })
})
