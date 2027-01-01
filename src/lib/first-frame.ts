/*
 * What the first frame does not need waits for it.
 *
 * A window shows its first frame once everything the shell asked for on the way
 * has been asked: a listener, a read of something nobody can see yet, each costs
 * the page a message to furca-desktop, and a dozen of them were a tenth of the
 * time between the repository being read and being on the screen.
 */

type Stop = () => void

let out = false
const waiting: Stop[] = []

/** Says that the first frame is on the screen, and begins what waited. */
export function firstFrameOut(): void {
  if (out) return
  out = true
  for (const begin of waiting.splice(0)) begin()
}

/** Begins `work` once the first frame is out - now, when it is - and returns
 * what ends it, as an effect wants it. Ended before it began, it never does. */
export function afterFirstFrame(work: () => Stop | void): Stop {
  if (out) return work() ?? (() => undefined)
  let ended = false
  let stop: Stop | void
  waiting.push(() => {
    if (!ended) stop = work()
  })
  return () => {
    ended = true
    stop?.()
  }
}
