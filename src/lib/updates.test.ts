import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { api } from './api'
import { changeForm } from './commit-form'
import type { UpdateProgress } from './generated/UpdateProgress'
import { closeUpdates, followChannel, lookForUpdates, showOffer, takeUpdate, updatesNow } from './updates'

/** furca-desktop's end of the wire, which the page has only inside the app. */
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: class {
    onmessage: (message: unknown) => void = () => undefined
  },
}))

const standing = (newer: string | null, channel: 'stable' | 'alpha' = 'stable') => ({
  version: '0.24.0',
  channel,
  daily: true,
  answered: 1_800_000_000,
  newer,
  early: false,
})

const offer = { version: '0.25.0', sections: [], page: 'https://example.com', by_hand: null }

beforeEach(() => {
  vi.spyOn(api, 'updateOffer').mockResolvedValue(offer)
})

afterEach(() => {
  vi.restoreAllMocks()
  changeForm('/one', { busy: false, amend: false })
  closeUpdates()
})

describe('a look for a newer furca', () => {
  it('that got no answer says so, and does not say this is the newest', async () => {
    vi.spyOn(api, 'updateLook').mockRejectedValue('The releases could not be read: no route')
    await lookForUpdates()
    expect(updatesNow()).toMatchObject({ asking: false, problem: 'The releases could not be read: no route' })
  })

  it('is taken again when the channel changes, and forgets the last refusal', async () => {
    vi.spyOn(api, 'updateFollow').mockResolvedValue(standing(null, 'alpha'))
    const look = vi.spyOn(api, 'updateLook').mockResolvedValue(standing('1.0.0-alpha.1', 'alpha'))
    await followChannel('alpha')
    expect(look).toHaveBeenCalledExactlyOnceWith(true)
    expect(updatesNow()).toMatchObject({ problem: null, standing: { newer: '1.0.0-alpha.1', channel: 'alpha' } })
  })
})

describe('an update', () => {
  it('is brought down first and put in place after, and the offer cannot be closed meanwhile', async () => {
    const order: string[] = []
    vi.spyOn(api, 'updateBring').mockImplementation(async (progress) => {
      const at = (done: number): UpdateProgress => ({ done, whole: 10 })
      progress.onmessage(at(4))
      expect(updatesNow().stage).toEqual({ at: 'bringing', progress: at(4) })
      closeUpdates()
      expect(updatesNow().screen).toBe('offer')
      order.push('brought')
      return null
    })
    vi.spyOn(api, 'updateInstall').mockImplementation(async () => {
      expect(updatesNow().stage).toEqual({ at: 'restarting' })
      order.push('installed')
      throw 'the installer did not start'
    })
    await showOffer()
    await takeUpdate()
    expect(order).toEqual(['brought', 'installed'])
    // And a refusal at the last step leaves the button there to press again.
    expect(updatesNow()).toMatchObject({
      stage: { at: 'offered' },
      refused: { why: 'failed', reason: 'the installer did not start' },
    })
  })

  it('does not begin while the window is having something done', async () => {
    const bring = vi.spyOn(api, 'updateBring')
    changeForm('/one', { busy: true })
    await takeUpdate()
    expect(bring).not.toHaveBeenCalled()
    expect(updatesNow().refused).toEqual({ why: 'going-on', what: [{ path: '/one', doing: 'commit' }] })
  })

  it('waits before the restart for what began while it was being brought', async () => {
    vi.spyOn(api, 'updateBring').mockImplementation(async () => {
      changeForm('/one', { amend: true })
      return null
    })
    const install = vi.spyOn(api, 'updateInstall')
    await takeUpdate()
    expect(install).not.toHaveBeenCalled()
    expect(updatesNow()).toMatchObject({
      stage: { at: 'offered' },
      refused: { why: 'going-on', what: [{ path: '/one', doing: 'amend' }] },
    })
  })
})
