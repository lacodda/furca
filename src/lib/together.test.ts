import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { together } from './together'

const never = new Promise<void>(() => undefined)
const after = <T>(ms: number, value: T) => new Promise<T>((resolve) => setTimeout(() => resolve(value), ms))

/** The milliseconds until `promise` settles, and how it did. */
async function took<T>(promise: Promise<T>): Promise<[number, T | string]> {
  const started = Date.now()
  const settled = promise.then(
    (value): [number, T | string] => [Date.now() - started, value],
    (cause: unknown): [number, T | string] => [Date.now() - started, String(cause)],
  )
  await vi.advanceTimersByTimeAsync(10_000)
  return settled
}

describe('together', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('waits for what is loading beside the read', async () => {
    expect(await took(together(after(20, 'diff'), after(60, null), 100))).toEqual([60, 'diff'])
  })

  it('adds nothing when that came first', async () => {
    expect(await took(together(after(20, 'diff'), after(5, null), 100))).toEqual([20, 'diff'])
  })

  it('gives the read up to the most it may be held', async () => {
    expect(await took(together(after(20, 'diff'), never, 100))).toEqual([120, 'diff'])
  })

  it('takes a failure beside the read for its end', async () => {
    expect(await took(together(after(20, 'diff'), Promise.reject(new Error('no chunk')), 100))).toEqual([20, 'diff'])
  })

  it('fails with the read at once', async () => {
    expect(await took(together(Promise.reject(new Error('no file')), never, 100))).toEqual([0, 'Error: no file'])
  })

  it('leaves no timer behind', async () => {
    await took(together(after(20, 'diff'), after(5, null), 100))
    expect(vi.getTimerCount()).toBe(0)
  })
})
