import { api } from './api'

/*
 * What the speed budgets time the window by. A benchmark starts the window,
 * tells its page so before the page's own code runs
 * (`src-tauri/src/measure.rs`), and waits for the stages told here. In every
 * other run the page says nothing: each word would be a message to
 * furca-desktop on the way to the first frame.
 */

declare global {
  interface Window {
    /** Set in a measured run: what to open of the repository in front. */
    __FURCA_MEASURE__?: 'history' | 'changes'
  }
}

/** The moments a measurement waits for. Those between the start and the first
 * frame say where a slow start spent its time; the two diff stages time the
 * first diff opened; the last is a saved file's new change on the screen. */
export type Stage = 'script' | 'state' | 'read' | 'first-frame' | 'settled' | 'diff-asked' | 'diff-shown' | 'save-shown'

const open = typeof window === 'undefined' ? undefined : window.__FURCA_MEASURE__

/** Whether this run times saves: the window then opens on the working copy. */
export const timesSaves = open === 'changes'

/** Tells a measurement the window reached `stage`; nothing in any other run. */
export function measured(stage: Stage, steps: readonly (readonly [string, number])[] = []): void {
  if (open !== undefined) void api.measured(stage, steps)
}

/* The first diff the window opens is the one a measurement times, from the
 * moment it is asked for to the frame that shows it. In a run that times saves
 * every one after it is a save on its way to the screen. */
let first: 'none' | 'asked' | 'shown' = 'none'
let steps: [string, number][] = []

/** Notes that a diff was asked for. */
export function markAsked() {
  if (first === 'none') {
    first = 'asked'
    measured('diff-asked')
  } else if (first === 'shown') {
    markStep('save-asked')
  }
}

/** Notes a step on the way to the diff being timed. The steps are told with
 * the last one: telling each as it comes would be work inside what is timed. */
export function markStep(step: string) {
  if (first === 'asked' || (timesSaves && first === 'shown')) steps.push([step, performance.now()])
}

/** Tells a measurement a diff is on the screen: the first one, and each after
 * it in a run that times saves. */
export function markShown() {
  if (first === 'none' || (first === 'shown' && !timesSaves)) return
  const now = performance.now()
  measured(
    first === 'asked' ? 'diff-shown' : 'save-shown',
    steps.map(([step, at]) => [step, now - at] as const),
  )
  first = 'shown'
  steps = []
}
