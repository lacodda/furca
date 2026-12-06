import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { normalizeKeys, parseKeys, strokeParts } from '@/components/ui/shortcut'
import en from '@/i18n/locales/en.json'
import { GROUPS, KEYS, type CommandId, type Group, type Place } from './keys'

const rows = Object.entries(KEYS) as [CommandId, { group: Group; keys: readonly string[]; place: Place }][]

/** A key as the docs write it: off a Mac, where `Mod` is Ctrl. */
const DOC_NAMES: Record<string, string> = {
  Mod: 'Ctrl',
  ArrowDown: '↓',
  ArrowUp: '↑',
  ArrowLeft: '←',
  ArrowRight: '→',
  Escape: 'Esc',
}
const spelled = (keys: string) =>
  parseKeys(keys, false)
    .map((stroke) =>
      strokeParts(stroke)
        .map((part) => `<kbd>${DOC_NAMES[part] ?? part}</kbd>`)
        .join('+'),
    )
    .join(' ')

const labels = en.keys as unknown as Record<string, string>

describe('the one table of keys', () => {
  it('writes every key in a notation dowel reads, on a Mac and off one', () => {
    for (const [, row] of rows) {
      for (const keys of row.keys) {
        expect(() => parseKeys(keys, false)).not.toThrow()
        expect(() => parseKeys(keys, true)).not.toThrow()
      }
    }
  })

  it('gives no two commands the same key, wherever the focus is', () => {
    for (const apple of [false, true]) {
      const seen = new Map<string, CommandId>()
      for (const [id, row] of rows) {
        for (const keys of row.keys) {
          const one = normalizeKeys(keys, apple)
          expect(seen.get(one), `${keys} is ${seen.get(one)}'s and ${id}'s`).toBeUndefined()
          seen.set(one, id)
        }
      }
    }
  })

  it('lists every command under a heading that has words, and gives each words', () => {
    for (const [id, row] of rows) {
      expect(GROUPS).toContain(row.group)
      expect(labels[id], id).toBeTypeOf('string')
    }
    for (const group of GROUPS) expect((en.keys.group as Record<string, string>)[group], group).toBeTypeOf('string')
  })

  it('is the table the keyboard guide prints, row for row', () => {
    const guide = readFileSync(new URL('../../docs/src/content/docs/guides/the-keyboard.md', import.meta.url), 'utf8')
    // Its last part, the reference: the parts before it talk about keys too.
    const reference = guide.slice(guide.indexOf('\n## Every key'))
    const printed = reference.split('\n').filter((line) => line.startsWith('| <kbd>'))
    const expected = GROUPS.flatMap((group) =>
      rows
        .filter(([, row]) => row.group === group && row.keys.length > 0)
        .map(([id, row]) => `| ${row.keys.map(spelled).join(', ')} | ${labels[id]} |`),
    )
    expect(printed).toEqual(expected)
  })
})
