import { useSyncExternalStore } from 'react'
import { api, failure } from './api'
import { afterCommit, compose, EMPTY, fromParts, type Draft } from './composer'
import { pushTo } from './remote'
import { keep, kept } from './unsent'

/*
 * What each repository's commit form holds, and the commit being made from it.
 *
 * It is kept here and not in the form, because the form is taken down whenever
 * another view or another tab comes forward - and git goes on. A commit takes
 * as long as its hooks do: one that ends while the history is on show has to
 * empty the form it was made from, or the same message waits there to be
 * committed again; and one the hook refuses has to say so when the person is
 * back. A draft asked of Claude Code is the same: it arrives when it arrives.
 */

export interface Form {
  draft: Draft
  amend: boolean
  /** The form as it was before an amend filled it, for when the amend is
   * called off. */
  before: Draft | null
  /** Whether the commit to amend is on a remote already. */
  pushed: boolean
  /** A commit is being made. */
  busy: boolean
  /** A draft was asked for and has not come. */
  asking: boolean
  /** Why the last commit, or the last thing asked, did not work. */
  failed: string | null
  /** The commit made last, until the form says something else. */
  made: string | null
}

const CLEAR: Form = {
  draft: EMPTY,
  amend: false,
  before: null,
  pushed: false,
  busy: false,
  asking: false,
  failed: null,
  made: null,
}

// Begun with what was typed before the window closed.
const forms = new Map<string, Form>([...kept()].map(([path, draft]) => [path, { ...CLEAR, draft }]))
const listeners = new Set<() => void>()

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** The form of the repository at `path` as it is now. */
export function formOf(path: string): Form {
  return forms.get(path) ?? CLEAR
}

/** What would be lost of a form: an amend stands over what was being written
 * for the next commit, and it is the next commit's that is kept. */
const unsent = ({ draft, amend, before }: Form): Draft => (amend && before !== null ? before : draft)

/** The repositories whose last commit is being rewritten: words that are kept
 * nowhere but in the form. */
export function amending(): string[] {
  return [...forms].filter(([, form]) => form.amend && !form.busy).map(([path]) => path)
}

/** The repositories a commit is being made in now. */
export function committing(): string[] {
  return [...forms].filter(([, form]) => form.busy).map(([path]) => path)
}

export function useForm(path: string): Form {
  return useSyncExternalStore(subscribe, () => formOf(path))
}

/** Changes a part of the form, from what it holds when it is changed. */
export function changeForm(path: string, change: Partial<Form> | ((now: Form) => Partial<Form>)): void {
  const now = formOf(path)
  const next = { ...now, ...(typeof change === 'function' ? change(now) : change) }
  forms.set(path, next)
  if (unsent(next) !== unsent(now)) keep(path, unsent(next))
  for (const listener of listeners) listener()
}

/** Makes the commit the form describes - and, with `push`, pushes the branch
 * it went on as the Push button does, once it is made. */
export async function makeCommit(path: string, push: boolean): Promise<void> {
  const { draft, amend, busy } = formOf(path)
  if (busy) return
  const message = compose(draft)
  changeForm(path, { busy: true, failed: null, made: null })
  let id: string
  try {
    id = await api.commit(path, message, amend)
  } catch (cause) {
    changeForm(path, { busy: false, failed: failure(cause) })
    return
  }
  changeForm(path, (now) => ({
    busy: false,
    made: id,
    amend: false,
    before: null,
    pushed: false,
    // An amend hands the form back as it was: what was being written for the
    // next commit is still being written. And what was typed while git worked
    // is not this commit's.
    draft: amend && now.before !== null ? now.before : compose(now.draft) === message ? afterCommit(draft) : now.draft,
  }))
  if (push) void pushTo(path, { to: 'default' })
}

/** Fills the form with the last commit, to amend it - or puts back what the
 * form said before. */
export async function setAmend(path: string, next: boolean): Promise<void> {
  if (!next) {
    changeForm(path, (now) => ({ amend: false, pushed: false, before: null, draft: now.before ?? EMPTY, failed: null, made: null }))
    return
  }
  changeForm(path, (now) => ({ amend: true, before: now.draft, failed: null, made: null }))
  try {
    const last = await api.lastCommit(path)
    // Called off while the commit was being read.
    changeForm(path, (now) => (now.amend ? { draft: fromParts(last.parts), pushed: last.pushed } : {}))
  } catch (cause) {
    changeForm(path, { failed: failure(cause), amend: false, before: null })
  }
}

/** Asks Claude Code for a message of what is staged. */
export async function askForDraft(path: string): Promise<void> {
  changeForm(path, { asking: true, failed: null })
  try {
    const parts = await api.draftMessage(path)
    changeForm(path, { asking: false, draft: fromParts(parts) })
  } catch (cause) {
    changeForm(path, { asking: false, failed: failure(cause) })
  }
}
