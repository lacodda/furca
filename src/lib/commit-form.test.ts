import { afterEach, describe, expect, it, vi } from 'vitest'
import { api } from './api'
import { askForDraft, changeForm, formOf, makeCommit, setAmend } from './commit-form'
import { EMPTY } from './composer'
import type { LastCommit } from './generated/LastCommit'
import { pushTo } from './remote'

vi.mock('./remote', () => ({ pushTo: vi.fn(() => Promise.resolve()) }))

/** An answer of git's that comes when the test says so. */
function pending<T>() {
  let give!: (value: T) => void
  let refuse!: (cause: unknown) => void
  const answer = new Promise<T>((resolve, reject) => {
    give = resolve
    refuse = reject
  })
  return { answer, give, refuse }
}

const typed = (description: string) => ({ ...EMPTY, kind: 'fix', description })

afterEach(() => {
  vi.restoreAllMocks()
  vi.mocked(pushTo).mockClear()
})

describe('a commit made from the form', () => {
  it('empties the form it was made from, whether or not the form is on show', async () => {
    const git = pending<string>()
    vi.spyOn(api, 'commit').mockReturnValue(git.answer)
    changeForm('/made', { draft: typed('count the lines') })
    const made = makeCommit('/made', false)
    expect(formOf('/made').busy).toBe(true)
    git.give('abc')
    await made
    expect(formOf('/made')).toMatchObject({ busy: false, made: 'abc', failed: null })
    expect(formOf('/made').draft.description).toBe('')
  })

  it('leaves what was typed for the next one while git worked', async () => {
    const git = pending<string>()
    vi.spyOn(api, 'commit').mockReturnValue(git.answer)
    changeForm('/typed', { draft: typed('the first') })
    const made = makeCommit('/typed', false)
    changeForm('/typed', { draft: typed('the second') })
    git.give('abc')
    await made
    expect(formOf('/typed').draft.description).toBe('the second')
  })

  it('keeps the message and says why when it is refused, and is not pushed', async () => {
    vi.spyOn(api, 'commit').mockRejectedValue('the hook refused it')
    changeForm('/refused', { draft: typed('no') })
    await makeCommit('/refused', true)
    expect(formOf('/refused')).toMatchObject({ busy: false, made: null, failed: 'the hook refused it' })
    expect(formOf('/refused').draft.description).toBe('no')
    expect(pushTo).not.toHaveBeenCalled()
  })

  it('is not made twice while the first is still being made', async () => {
    const git = pending<string>()
    const commit = vi.spyOn(api, 'commit').mockReturnValue(git.answer)
    changeForm('/twice', { draft: typed('once') })
    const first = makeCommit('/twice', true)
    await makeCommit('/twice', true)
    git.give('abc')
    await first
    expect(commit).toHaveBeenCalledTimes(1)
    expect(pushTo).toHaveBeenCalledTimes(1)
  })
})

describe('amending from the form', () => {
  const last = { parts: { ...EMPTY, kind: 'feat', description: 'the last one' }, pushed: true } as unknown as LastCommit

  it('hands back what was being written, once it is made or called off', async () => {
    vi.spyOn(api, 'lastCommit').mockResolvedValue(last)
    vi.spyOn(api, 'commit').mockResolvedValue('abc')
    changeForm('/amend', { draft: typed('half written') })

    await setAmend('/amend', true)
    expect(formOf('/amend')).toMatchObject({ amend: true, pushed: true })
    expect(formOf('/amend').draft.description).toBe('the last one')
    await setAmend('/amend', false)
    expect(formOf('/amend').draft.description).toBe('half written')

    await setAmend('/amend', true)
    await makeCommit('/amend', false)
    expect(formOf('/amend')).toMatchObject({ amend: false, pushed: false })
    expect(formOf('/amend').draft.description).toBe('half written')
  })

  it('does not fill a form whose amend was called off while the commit was read', async () => {
    const read = pending<LastCommit>()
    vi.spyOn(api, 'lastCommit').mockReturnValue(read.answer)
    changeForm('/off', { draft: typed('mine') })
    const filling = setAmend('/off', true)
    await setAmend('/off', false)
    read.give(last)
    await filling
    expect(formOf('/off').draft.description).toBe('mine')
  })
})

it('a draft asked for arrives in the form, or says why it did not', async () => {
  const ask = vi.spyOn(api, 'draftMessage')
  ask.mockResolvedValueOnce({ ...EMPTY, description: 'what it does' } as never)
  await askForDraft('/draft')
  expect(formOf('/draft')).toMatchObject({ asking: false, failed: null })
  expect(formOf('/draft').draft.description).toBe('what it does')
  ask.mockRejectedValueOnce('no answer')
  await askForDraft('/draft')
  expect(formOf('/draft')).toMatchObject({ asking: false, failed: 'no answer' })
})
