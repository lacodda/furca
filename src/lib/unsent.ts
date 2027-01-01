import { EMPTY, type Draft } from './composer'

/*
 * The commit messages typed and not committed yet, kept outside the page so that
 * the window closing - by the cross, or to come back as a newer version - does
 * not lose them.
 *
 * Only the words are kept. That they were an amend is not: by the time the
 * window is open again the last commit may be another one.
 */

const KEY = 'furca.unsent'

/** The page's own storage; none outside a page, as in a test. */
const storage = (): Storage | null => (typeof window === 'undefined' ? null : window.localStorage)

const isDraft = (value: unknown): value is Draft =>
  typeof value === 'object' &&
  value !== null &&
  Object.entries(EMPTY).every(([key, example]) => typeof (value as Record<string, unknown>)[key] === typeof example)

/** What was kept, by repository. Anything that does not read is let go: it is a
 * convenience, and nothing may stop the window from opening. */
export function kept(from: Storage | null = storage()): Map<string, Draft> {
  try {
    const read: unknown = JSON.parse(from?.getItem(KEY) ?? '{}')
    if (typeof read !== 'object' || read === null) return new Map()
    return new Map(Object.entries(read).filter((entry): entry is [string, Draft] => isDraft(entry[1])))
  } catch {
    return new Map()
  }
}

/** Whether there are words in it to lose. */
const says = (draft: Draft) => draft.description.trim() !== '' || draft.body.trim() !== ''

/** Keeps what `path` has typed now, or lets it go once there is nothing. */
export function keep(path: string, draft: Draft, to: Storage | null = storage()): void {
  const all = kept(to)
  if (says(draft)) all.set(path, draft)
  else if (!all.delete(path)) return
  try {
    to?.setItem(KEY, JSON.stringify(Object.fromEntries(all)))
  } catch {
    // A full or a forbidden storage keeps nothing, and the form goes on.
  }
}
