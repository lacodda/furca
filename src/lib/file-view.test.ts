import { describe, expect, it } from 'vitest'
import type { Blame } from './generated/Blame'
import type { Commit } from './generated/Commit'
import type { FileLog } from './generated/FileLog'
import type { FileRevision } from './generated/FileRevision'
import {
  backToHead,
  beforeChange,
  chosenIn,
  current,
  heatOf,
  hunkAt,
  jumped,
  missing,
  originOf,
  stepped,
  toChange,
  type FileState,
  type Position,
} from './file-view'

const commit = (id: string, seconds = 0): Commit => {
  const person = { name: 'Ada', email: 'ada@example.com', time: '', seconds }
  return { id, parents: [], author: person, committer: person, subject: id }
}

const revision = (id: string, path = 'a.md'): FileRevision => ({
  commit: commit(id),
  change: { path, status: 'modified', from: null, similarity: null, before: null, after: null, lines: null },
})

const log = (...revisions: FileRevision[]): FileLog => ({ commits: revisions, truncated: false })

const blame: Blame = {
  commit: 'c3',
  path: 'a.md',
  content: { kind: 'text', endings: 'lf' },
  text: 'one\ntwo\nthree\nfour\n',
  hunks: [
    { lines: { start: 0, count: 1 }, commit: 'c3', path: 'a.md', origin: 0, previous: 'a.md' },
    { lines: { start: 1, count: 2 }, commit: 'c1', path: 'old.md', origin: 4, previous: null },
    { lines: { start: 3, count: 1 }, commit: 'c2', path: 'a.md', origin: 2, previous: 'old.md' },
  ],
  commits: [commit('c3'), commit('c2'), commit('c1')],
}

const at = (root: string, chosen: string | null = null, line: number | null = null): Position => ({ root, path: 'a.md', chosen, line })

describe('the view of one file', () => {
  it('finds the hunk of every line, and none past the last', () => {
    expect(hunkAt(blame, 0)?.commit).toBe('c3')
    expect(hunkAt(blame, 1)?.commit).toBe('c1')
    expect(hunkAt(blame, 2)?.commit).toBe('c1')
    expect(hunkAt(blame, 3)?.commit).toBe('c2')
    expect(hunkAt(blame, 4)).toBeNull()
  })

  it('says where a line came from: the commit, its path there and the line', () => {
    expect(originOf(blame, 2)).toEqual({ commit: 'c1', path: 'old.md', line: 5, before: null })
    expect(originOf(blame, 3)).toEqual({ commit: 'c2', path: 'a.md', line: 2, before: 'old.md' })
    expect(originOf(blame, 9)).toBeNull()
  })

  it('chooses a change in the history on show, or starts again from it', () => {
    const history = log(revision('c3'), revision('c2'), revision('c1', 'old.md'))
    expect(toChange(history, at('HEAD'), { commit: 'c2', path: 'a.md', line: 2, before: 'old.md' })).toEqual(at('HEAD', 'c2', 2))
    // The history has the commit under the old path: the same revision.
    expect(toChange(history, at('HEAD'), { commit: 'c1', path: 'old.md', line: 4, before: null })).toEqual(at('HEAD', 'c1', 4))
    // A commit the first parents never came by: its own history.
    expect(toChange(history, at('HEAD'), { commit: 'side', path: 'a.md', line: 1, before: 'a.md' })).toEqual(at('side', 'side', 1))
    expect(toChange(null, at('HEAD'), { commit: 'c2', path: 'a.md', line: 0, before: 'old.md' })).toEqual(at('c2', 'c2', 0))
  })

  it('reads the history from HEAD again under the path the view was opened with', () => {
    const opened: FileState = { stack: [at('HEAD', 'c3')], at: 0, pane: 'blame', opened: 1 }
    const walked = jumped(opened, { root: 'c2^', path: 'old.md', chosen: null, line: 4 })
    expect(backToHead(walked, 'c1')).toEqual({ root: 'HEAD', path: 'a.md', chosen: 'c1', line: null })
    // Opened from a commit HEAD never came by: the path on show.
    const elsewhere: FileState = { stack: [{ root: 'side', path: 'b.md', chosen: 'side', line: null }], at: 0, pane: 'change', opened: 1 }
    expect(backToHead(elsewhere, 'side')).toEqual({ root: 'HEAD', path: 'b.md', chosen: 'side', line: null })
  })

  it('reads the file before a change from that commit’s first parent, under its path there', () => {
    expect(beforeChange({ commit: 'c2', path: 'a.md', line: 5, before: 'a.md' })).toEqual({ root: 'c2^', path: 'a.md', chosen: null, line: 5 })
    // The change moved the file: before it, the file had its old path.
    expect(beforeChange({ commit: 'c2', path: 'a.md', line: 5, before: 'old.md' })).toEqual({ root: 'c2^', path: 'old.md', chosen: null, line: 5 })
    // The change added the file: there is nothing before it.
    expect(beforeChange({ commit: 'c1', path: 'old.md', line: 5, before: null })).toBeNull()
  })

  it('chooses the revision asked for, the newest when it is not there, and nothing in an empty history', () => {
    const history = log(revision('c3'), revision('c2'))
    expect(chosenIn(history, at('HEAD', 'c2'))).toBe(1)
    expect(chosenIn(history, at('HEAD', 'gone'))).toBe(0)
    expect(chosenIn(history, at('HEAD'))).toBe(0)
    expect(chosenIn(log(), at('HEAD', 'c2'))).toBe(-1)
  })

  it('starts again from a commit the history does not have, only when told to', () => {
    const history = log(revision('c3'))
    expect(missing(history, { ...at('HEAD', 'side'), otherwise: 'side' })).toBe(true)
    expect(missing(history, { ...at('HEAD', 'c3'), otherwise: 'c3' })).toBe(false)
    expect(missing(history, at('HEAD', 'side'))).toBe(false)
  })

  it('keeps the positions as a browser keeps pages', () => {
    let state: FileState = { stack: [at('HEAD')], at: 0, pane: 'blame', opened: 1 }
    state = jumped(state, at('c2', 'c2'), 7)
    expect(state.stack).toEqual([at('HEAD', null, 7), at('c2', 'c2')])
    expect(current(state)).toEqual(at('c2', 'c2'))
    state = jumped(state, at('c1^'))
    state = stepped(state, -1)
    expect(current(state)).toEqual(at('c2', 'c2'))
    state = stepped(state, -5)
    expect(current(state)).toEqual(at('HEAD', null, 7))
    // A jump from the past forgets what was ahead of it.
    state = jumped(state, at('c9'))
    expect(state.stack.map((position) => position.root)).toEqual(['HEAD', 'c9'])
    expect(stepped(state, 1)).toBe(state)
  })

  it('heats a line by how long ago it was changed, in five steps', () => {
    const day = 24 * 60 * 60
    const now = 1_000 * day
    expect(heatOf(now, now)).toBe(5)
    expect(heatOf(now + day, now)).toBe(5)
    expect(heatOf(now - 6 * day, now)).toBe(5)
    expect(heatOf(now - 7 * day, now)).toBe(4)
    expect(heatOf(now - 29 * day, now)).toBe(4)
    expect(heatOf(now - 30 * day, now)).toBe(3)
    expect(heatOf(now - 90 * day, now)).toBe(2)
    expect(heatOf(now - 364 * day, now)).toBe(2)
    expect(heatOf(now - 365 * day, now)).toBe(1)
    expect(heatOf(0, now)).toBe(1)
  })
})
