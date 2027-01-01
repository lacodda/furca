import { describe, expect, it } from 'vitest'
import { EMPTY } from './composer'
import { keep, kept } from './unsent'

/** A page's storage, for a test that has no page. */
function storage(items: Record<string, string> = {}): Storage {
  const held = new Map(Object.entries(items))
  return {
    get length() {
      return held.size
    },
    key: (at) => [...held.keys()][at] ?? null,
    getItem: (key) => held.get(key) ?? null,
    setItem: (key, value) => void held.set(key, value),
    removeItem: (key) => void held.delete(key),
    clear: () => held.clear(),
  }
}

const typed = (description: string) => ({ ...EMPTY, kind: 'fix', description })

describe('a message typed and not committed', () => {
  it('is there when the window opens again, in its own repository', () => {
    const page = storage()
    keep('/one', typed('count the lines'), page)
    keep('/two', typed('draw them'), page)
    expect(kept(page).get('/one')).toEqual(typed('count the lines'))
    expect(kept(page).get('/two')?.description).toBe('draw them')
  })

  it('goes once it is committed or taken back', () => {
    const page = storage()
    keep('/one', typed('count the lines'), page)
    // A kind alone is no message: the form keeps it for the next commit.
    keep('/one', typed(' '), page)
    expect(kept(page).size).toBe(0)
  })

  it('never stops the window over what it cannot read', () => {
    for (const text of ['', 'no', 'null', '[]', '{"/one":{"kind":1}}', '{"/one":null}']) {
      expect(kept(storage({ 'furca.unsent': text })).size, text).toBe(0)
    }
    expect(kept(null).size).toBe(0)
    const full = { ...storage(), getItem: () => null, setItem: () => { throw new Error('full') } }
    expect(() => keep('/one', typed('x'), full)).not.toThrow()
  })
})
