import { beforeEach, describe, expect, it, vi } from 'vitest'

describe('work that waits for the first frame', () => {
  let lib: typeof import('./first-frame')
  beforeEach(async () => {
    vi.resetModules()
    lib = await import('./first-frame')
  })

  it('begins in its order once the frame is out, and at once after that', () => {
    const begun: string[] = []
    lib.afterFirstFrame(() => void begun.push('one'))
    lib.afterFirstFrame(() => void begun.push('two'))
    expect(begun).toEqual([])
    lib.firstFrameOut()
    lib.firstFrameOut()
    expect(begun).toEqual(['one', 'two'])
    lib.afterFirstFrame(() => void begun.push('three'))
    expect(begun).toEqual(['one', 'two', 'three'])
  })

  it('never begins what ended before the frame, and ends what began', () => {
    const work = vi.fn()
    lib.afterFirstFrame(work)()
    const stop = vi.fn()
    const end = lib.afterFirstFrame(() => stop)
    const later = vi.fn()
    lib.firstFrameOut()
    expect(work).not.toHaveBeenCalled()
    end()
    expect(stop).toHaveBeenCalledOnce()
    lib.afterFirstFrame(() => later)()
    expect(later).toHaveBeenCalledOnce()
  })
})
