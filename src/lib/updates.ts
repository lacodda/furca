import { useSyncExternalStore } from 'react'
import { Channel } from '@tauri-apps/api/core'
import { api, failure } from './api'
import { goingOn, type GoingOn } from './going-on'
import type { UpdateChannel } from './generated/UpdateChannel'
import type { UpdateOffer } from './generated/UpdateOffer'
import type { UpdateProgress } from './generated/UpdateProgress'
import type { UpdateStanding } from './generated/UpdateStanding'

/*
 * What the window knows of a newer furca, the looks it takes, and which of the
 * update screens is open.
 *
 * furca-desktop asks and remembers (`src-tauri/src/updates.rs`); the window
 * decides when, because it is the one that knows the repository is on the
 * screen. Nothing here installs anything: that is a press in the dialog
 * (`src/shell/Updates.tsx`).
 */

/** How long after the shell is drawn the first look may be: past the first
 * frame, the line, the graphs and the working copy. None of them waits on a
 * question to the network, and the question can wait on all of them. */
const FIRST_LOOK = 15_000

/** How often a window that stays open for days asks whether a day has passed.
 * furca-desktop holds the day, so most of these ask nobody anything. */
const NEXT_LOOK = 60 * 60 * 1000

/** What the press in the offer has come to. */
export type Stage = { at: 'offered' } | { at: 'bringing'; progress: UpdateProgress | null } | { at: 'restarting' }

/** Why there was no update: in furca-desktop's words, or what it would have cut
 * short. */
export type Refusal = { why: 'failed'; reason: string } | { why: 'going-on'; what: GoingOn[] }

/** The screens: where this version stands, and what the newer one brings. */
export type UpdateScreen = 'standing' | 'offer'

export interface Updates {
  /** `null` until furca-desktop has said what is known. */
  standing: UpdateStanding | null
  /** A look somebody asked for is on its way. */
  asking: boolean
  /** Why the last one got no answer. */
  problem: string | null
  screen: UpdateScreen | null
  /** What the newer version brings, once it was asked. */
  offer: UpdateOffer | null
  stage: Stage
  refused: Refusal | null
}

const OFFERED: Stage = { at: 'offered' }

let state: Updates = {
  standing: null,
  asking: false,
  problem: null,
  screen: null,
  offer: null,
  stage: OFFERED,
  refused: null,
}
const listeners = new Set<() => void>()

function change(next: Partial<Updates>) {
  state = { ...state, ...next }
  for (const listener of listeners) listener()
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export const updatesNow = (): Updates => state

export function useUpdates(): Updates {
  return useSyncExternalStore(subscribe, updatesNow)
}

/** Opens the screen where this version stands. */
export function showUpdates(): void {
  change({ screen: 'standing' })
}

/** Closes whichever is open. Not the offer once it was taken: that would hide
 * the restart and not prevent it. */
export function closeUpdates(): void {
  if (state.stage.at === 'offered') change({ screen: null })
}

/** Opens what the newer version brings. */
export async function showOffer(): Promise<void> {
  change({ screen: 'offer', offer: null, refused: null })
  try {
    change({ offer: await api.updateOffer() })
  } catch (cause) {
    change({ refused: { why: 'failed', reason: failure(cause) } })
  }
}

/** Says what an update would cut short, and whether there is anything. */
function heldUp(): boolean {
  const what = goingOn()
  if (what.length === 0) return false
  change({ stage: OFFERED, refused: { why: 'going-on', what } })
  return true
}

/** Brings the newer version down, puts it in this one's place and starts it.
 * Done only on a press: on success the window is gone at the end of it. */
export async function takeUpdate(): Promise<void> {
  if (state.stage.at !== 'offered' || heldUp()) return
  change({ stage: { at: 'bringing', progress: null }, refused: null })
  const heard = new Channel<UpdateProgress>()
  heard.onmessage = (progress) => {
    if (state.stage.at === 'bringing') change({ stage: { at: 'bringing', progress } })
  }
  try {
    await api.updateBring(heard)
    // That took as long as the network did, and something may have begun since.
    if (heldUp()) return
    change({ stage: { at: 'restarting' } })
    await api.updateInstall()
  } catch (cause) {
    change({ stage: OFFERED, refused: { why: 'failed', reason: failure(cause) } })
  }
}

/** Asks now, because somebody wants to know. */
export async function lookForUpdates(): Promise<void> {
  if (state.asking) return
  change({ asking: true, problem: null })
  try {
    change({ standing: await api.updateLook(true), asking: false })
  } catch (cause) {
    change({ asking: false, problem: failure(cause) })
  }
}

/** Follows the other channel, and asks what it offers. */
export async function followChannel(channel: UpdateChannel): Promise<void> {
  change({ standing: await api.updateFollow(channel), problem: null })
  await lookForUpdates()
}

export async function lookDaily(daily: boolean): Promise<void> {
  change({ standing: await api.updateDaily(daily) })
}

/** Says what is known already, and looks once a day for as long as the window
 * is open. Returns what stops it. */
export function keepLooking(): () => void {
  api.updateStanding().then(
    (standing) => change({ standing: state.standing ?? standing }),
    () => undefined,
  )
  const look = () => {
    api.updateLook(false).then(
      (standing) => change({ standing }),
      // The daily look has nobody to answer to.
      () => undefined,
    )
  }
  let next: ReturnType<typeof setInterval> | undefined
  const first = setTimeout(() => {
    look()
    next = setInterval(look, NEXT_LOOK)
  }, FIRST_LOOK)
  return () => {
    clearTimeout(first)
    clearInterval(next)
  }
}
