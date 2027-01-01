import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const said = vi.hoisted(() => ({ stages: [] as [string, string[]][] }))
vi.mock('./api', () => ({
  api: {
    measured: (stage: string, steps: readonly (readonly [string, number])[]) => {
      said.stages.push([stage, steps.map(([step]) => step)])
      return Promise.resolve(null)
    },
  },
}))

/** The module as a page would load it, told to `open` something or nothing. */
async function told(open: string | undefined) {
  vi.resetModules()
  vi.stubGlobal('window', { __FURCA_MEASURE__: open })
  return import('./measured')
}

/** A diff asked for, drawn and on the screen. */
function shows(lib: typeof import('./measured')) {
  lib.markAsked()
  lib.markStep('drawn')
  lib.markShown()
}

describe('what a measurement is told', () => {
  beforeEach(() => {
    said.stages = []
  })
  afterEach(() => vi.unstubAllGlobals())

  it('is nothing in a run nobody measures', async () => {
    const lib = await told(undefined)
    lib.measured('first-frame')
    shows(lib)
    expect(said.stages).toEqual([])
    expect(lib.timesSaves).toBe(false)
  })

  it('is the first diff, and not the ones after it', async () => {
    const lib = await told('history')
    lib.markShown()
    shows(lib)
    shows(lib)
    expect(said.stages).toEqual([
      ['diff-asked', []],
      ['diff-shown', ['drawn']],
    ])
  })

  it('is every save after the first diff when saves are timed', async () => {
    const lib = await told('changes')
    shows(lib)
    lib.markStep('save-heard')
    shows(lib)
    shows(lib)
    expect(lib.timesSaves).toBe(true)
    expect(said.stages.slice(2)).toEqual([
      ['save-shown', ['save-heard', 'save-asked', 'drawn']],
      ['save-shown', ['save-asked', 'drawn']],
    ])
  })
})
