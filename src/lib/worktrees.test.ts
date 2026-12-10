import { describe, expect, it } from 'vitest'
import type { Sidebar } from './generated/Sidebar'
import type { Task } from './generated/Task'
import type { Worktree } from './generated/Worktree'
import { behind, branchOf, cardsFor, directory, elsewhere, fixed, listed, worktreeName } from './worktrees'

const tree = (over: Partial<Worktree>): Worktree => ({
  path: '/src/app',
  branch: 'main',
  commit: 'c1c1c1c1c1',
  main: false,
  current: false,
  locked: null,
  missing: false,
  ...over,
})

const main = tree({ main: true, current: true })
const login = tree({ path: '/src/app.worktrees/feature-login', branch: 'feature/login' })

const sidebar = (worktrees: Worktree[]): Sidebar => ({
  head: { branch: 'main', commit: 'c1c1c1c1c1', detached: false, upstream: null },
  refs: {
    branches: ['feature/login', 'main'].map((name) => ({ name, target: 'c1', upstream: null, head: name === 'main' })),
    remote_branches: [{ name: 'origin/feature/login', remote: 'origin', target: 'c1' }],
    tags: [],
  },
  remotes: [],
  stashes: [],
  submodules: [],
  worktrees,
})

describe('worktrees', () => {
  it('finds the other worktree a branch is checked out in, and by its remote branch too', () => {
    const data = sidebar([main, login])
    expect(elsewhere(data, 'feature/login')).toBe(login)
    expect(elsewhere(data, 'origin/feature/login')).toBe(login)
    expect(elsewhere(data, 'main'), 'the one on show is not elsewhere').toBeUndefined()
    const gone = sidebar([main, { ...login, missing: true }])
    expect(elsewhere(gone, 'feature/login'), 'nothing to open').toBeUndefined()
  })

  it('lists them once there is more than the one on show', () => {
    expect(listed(sidebar([main]))).toEqual([])
    expect(listed(sidebar([main, login]))).toEqual([main, login])
  })

  it('calls one by its branch, or by the commit it is on', () => {
    expect(worktreeName(login)).toBe('feature/login')
    expect(worktreeName(tree({ branch: null }))).toBe('c1c1c1c')
    expect(worktreeName(tree({ branch: null, commit: null, path: 'C:\\src\\app.worktrees\\empty' }))).toBe('empty')
    expect(directory('/src/app/')).toBe('app')
  })

  it('says why one cannot be removed', () => {
    expect(fixed(main)).toBe('main')
    expect(fixed(tree({ current: true }))).toBe('current')
    expect(fixed(tree({ locked: '' }))).toBe('locked')
    expect(fixed(tree({ missing: true }))).toBeNull()
  })
})

describe('submodules', () => {
  it('are behind when an update would move them', () => {
    const module = { name: 'lib', path: 'lib', url: null, recorded: 'a', checked_out: 'a' }
    expect(behind(module)).toBe(false)
    expect(behind({ ...module, checked_out: 'b' })).toBe(true)
    expect(behind({ ...module, checked_out: null })).toBe(true)
    expect(behind({ ...module, recorded: null }), 'nothing to bring it to').toBe(false)
  })
})

describe('task cards', () => {
  const card = (key: string, title: string, branch: string | null): Task => ({
    key,
    title,
    status: 'active',
    branch,
    proposed: `${key}-proposed`,
    here: true,
  })
  const footer = card('ACME-7310', 'Export drops the footer', 'fix/footer')
  const rows = card('ACME-7342', 'Import skips empty rows', null)

  it('are begun on the branch they name, or on the one proposed', () => {
    expect(branchOf(footer)).toBe('fix/footer')
    expect(branchOf(rows)).toBe('ACME-7342-proposed')
  })

  it('are found by every word typed, in the key, the title or the branch', () => {
    expect(cardsFor([footer, rows], '')).toEqual([footer, rows])
    expect(cardsFor([footer, rows], 'acme import')).toEqual([rows])
    expect(cardsFor([footer, rows], 'fix/foot')).toEqual([footer])
    expect(cardsFor([footer, rows], 'feature/login')).toEqual([])
  })
})
