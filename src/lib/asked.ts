import { useState } from 'react'

/*
 * A dialog nobody has asked for is not made.
 *
 * A closed dialog draws nothing and still costs what making it costs, again at
 * every render of what holds it: the questions about a branch or a commit are a
 * score, and three parts of the window can ask them. Asked once, a dialog stays,
 * so that it closes the way it opened.
 */

/** Whether the question `of` has ever been the one open. */
export function useAsked<T>(now: T | null | undefined): (of: T) => boolean {
  const [asked, setAsked] = useState<ReadonlySet<T>>(() => new Set())
  let seen = asked
  if (now != null && !asked.has(now)) {
    seen = new Set(asked).add(now)
    setAsked(seen)
  }
  return (of) => seen.has(of)
}

/** Whether a dialog has ever been open. */
export function useOpened(open: boolean): boolean {
  const [opened, setOpened] = useState(open)
  if (open && !opened) setOpened(true)
  return opened || open
}
