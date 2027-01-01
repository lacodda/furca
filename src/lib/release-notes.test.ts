import { describe, expect, it } from 'vitest'
import { blocksOf, piecesOf } from './release-notes'

describe('the notes of a release', () => {
  it('are the headings, lists and sentences of the changelog', () => {
    expect(blocksOf('### Features\n- **graph**: One row\n- A long one\n  that goes on\n\n### Bug Fixes\n- Mended\n')).toEqual([
      { kind: 'heading', text: 'Features' },
      { kind: 'list', items: ['**graph**: One row', 'A long one that goes on'] },
      { kind: 'heading', text: 'Bug Fixes' },
      { kind: 'list', items: ['Mended'] },
    ])
    expect(blocksOf('Repairs inside,\nnothing you would see.\n\nAnother.')).toEqual([
      { kind: 'text', text: 'Repairs inside, nothing you would see.' },
      { kind: 'text', text: 'Another.' },
    ])
    expect(blocksOf('')).toEqual([])
  })

  it('show code, bold words and links, and nothing else of markdown', () => {
    expect(piecesOf('**git**: Read `a b` as [the docs](https://example.com/x) say <b>')).toEqual([
      { kind: 'bold', text: 'git' },
      { kind: 'text', text: ': Read ' },
      { kind: 'code', text: 'a b' },
      { kind: 'text', text: ' as ' },
      { kind: 'link', text: 'the docs', url: 'https://example.com/x' },
      { kind: 'text', text: ' say <b>' },
    ])
  })

  it('open no address but a page of the web', () => {
    expect(piecesOf('[a](javascript:alert)')).toEqual([{ kind: 'text', text: '[a](javascript:alert)' }])
  })
})
