import { useEffect, useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  ConfirmDialog,
  ConfirmDialogActions,
  ConfirmDialogBody,
  ConfirmDialogClose,
  ConfirmDialogDescription,
  ConfirmDialogHeader,
  ConfirmDialogPopup,
  ConfirmDialogTitle,
} from '@/components/ui/confirm-dialog'
import { Dialog, DialogActions, DialogBody, DialogClose, DialogDescription, DialogHeader, DialogPopup, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldGroup } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/list-row'
import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Spinner } from '@/components/ui/spinner'
import { api, failure } from '@/lib/api'
import { useAsked } from '@/lib/asked'
import type { Adrift } from '@/lib/generated/Adrift'
import type { Beginning } from '@/lib/generated/Beginning'
import type { Sidebar } from '@/lib/generated/Sidebar'
import type { Task } from '@/lib/generated/Task'
import type { Tasks } from '@/lib/generated/Tasks'
import type { Worktree } from '@/lib/generated/Worktree'
import type { WorktreeLosses } from '@/lib/generated/WorktreeLosses'
import { removeWorktree, updateSubmodules } from '@/lib/remote'
import { openInTab } from '@/lib/tabs'
import { branchOf, cardsFor, worktreeName } from '@/lib/worktrees'

/*
 * Worktrees and submodules from the window: work begun on a branch or a task
 * card in a worktree of its own, a worktree removed, and submodules brought to
 * the commits recorded for them. What each means - where a branch starts,
 * where its worktree goes, what removing one loses - is furca-core's (ADR
 * 0027); the dialogs say it before it is done.
 */

/** A question about worktrees or submodules: which dialog is open. */
export type Working =
  | { kind: 'start' }
  | { kind: 'remove-worktree'; worktree: Worktree }
  /** An update of the submodules at `paths` that would leave commits behind
   * on no branch. */
  | { kind: 'adrift'; paths: string[]; adrift: Adrift[] }

/** The dialog `asking` names, over the repository at `path`. */
export function WorktreeDialogs({
  path,
  sidebar,
  asking,
  onAsk,
  onDone,
}: {
  path: string
  sidebar: Sidebar
  asking: Working | null
  /** Asks what an answer leads to: an update that would leave more behind
   * than was said. */
  onAsk: (asking: Working) => void
  onDone: () => void
}) {
  const shut = (open: boolean) => {
    if (!open) onDone()
  }
  const asked = useAsked(asking?.kind)
  return (
    <>
      {asked('start') && (
        <Dialog open={asking?.kind === 'start'} onOpenChange={shut}>
          <DialogPopup size="lg">
            {asking?.kind === 'start' && <StartForm path={path} sidebar={sidebar} onDone={onDone} />}
          </DialogPopup>
        </Dialog>
      )}
      {/* Drawn afresh for each worktree: what was counted the last time one
          was asked about is not what it holds now. */}
      {asked('remove-worktree') && (
        <RemoveWorktree
          key={asking?.kind === 'remove-worktree' ? asking.worktree.path : ''}
          path={path}
          worktree={asking?.kind === 'remove-worktree' ? asking.worktree : null}
          onOpenChange={shut}
        />
      )}
      {asked('adrift') && <LeaveAdrift path={path} asking={asking?.kind === 'adrift' ? asking : null} onAsk={onAsk} onOpenChange={shut} />}
    </>
  )
}

/** Brings the submodules at `paths` - every one for none - to the commits
 * recorded for them, and asks first when that would leave behind commits that
 * `left` does not name. */
export async function bringSubmodules(path: string, paths: string[], ask: (asking: Working) => void, left: Adrift[] = []) {
  const outcome = await updateSubmodules(path, paths, left)
  if (!outcome.ok || outcome.doing !== 'submodules') return
  const { adrift } = outcome.updated
  if (adrift.length > 0) ask({ kind: 'adrift', paths, adrift })
}

/** How long typing rests before the window asks what the name would do. */
const REST = 150

/** The start of a new branch when none is chosen: the main branch. */
const TRUNK = ''

/**
 * Work begun: a branch's name, or a task card that gives one, and under them
 * what will be done with it and where - a branch that is here, one a remote
 * has, or a new one. The cards are rigger's: without it the dialog is the
 * name alone, and nothing is said of what is missing.
 */
function StartForm({ path, sidebar, onDone }: { path: string; sidebar: Sidebar; onDone: () => void }) {
  const { t } = useTranslation()
  const [name, setName] = useState('')
  const [from, setFrom] = useState(TRUNK)
  const [card, setCard] = useState<Task | null>(null)
  const [tasks, setTasks] = useState<Tasks | null>(null)
  const [look, setLook] = useState<{ name: string; from: string; will: Beginning } | null>(null)
  const [busy, setBusy] = useState(false)
  const [said, setSaid] = useState<string | null>(null)

  useEffect(() => {
    let current = true
    api.tasks(path).then(
      (read) => {
        if (current) setTasks(read)
      },
      (cause: unknown) => {
        if (current) setTasks({ state: 'unavailable', reason: failure(cause) })
      },
    )
    return () => {
      current = false
    }
  }, [path])

  const named = name.trim()
  useEffect(() => {
    if (named === '') return
    let current = true
    const rest = setTimeout(() => {
      api
        .startLook(path, named, from === TRUNK ? null : from)
        .catch((cause: unknown): Beginning => ({ kind: 'refused', reason: failure(cause) }))
        .then((will) => {
          if (current) setLook({ name: named, from, will })
        })
    }, REST)
    return () => {
      current = false
      clearTimeout(rest)
    }
  }, [path, named, from])

  // What was answered last stays while the next answer is on its way, so the
  // dialog does not jump under the typing; the button waits for the answer to
  // what is in the field.
  const will = named === '' ? null : (look?.will ?? null)
  const settled = look !== null && look.name === named && look.from === from
  const cards = tasks?.state === 'kept' ? cardsFor(tasks.tasks, card === null ? name : '') : []
  const starts = [...sidebar.refs.branches, ...sidebar.refs.remote_branches].map((branch) => branch.name)

  function submit(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    setSaid(null)
    const task = card !== null && card.branch === null ? card.key : null
    api.start(path, named, from === TRUNK ? null : from, task).then(
      (begun) => {
        onDone()
        openInTab(
          begun.started.worktree.path,
          begun.unrecorded === null ? null : t('worktrees.unrecorded', { key: task ?? '', reason: begun.unrecorded }),
        )
      },
      (cause: unknown) => {
        setBusy(false)
        setSaid(failure(cause))
      },
    )
  }

  return (
    <form onSubmit={submit}>
      <DialogHeader>
        <DialogTitle>{t('worktrees.startTitle')}</DialogTitle>
        <DialogDescription>{t('worktrees.startBody')}</DialogDescription>
      </DialogHeader>
      <DialogBody className="flex flex-col gap-3">
        <Field label={t('worktrees.branch')} help={t('worktrees.branchHelp')}>
          <Input
            autoFocus
            value={name}
            spellCheck={false}
            onChange={(event) => {
              setName(event.target.value)
              // A card chosen stays chosen while its branch is given another
              // name, and goes with an emptied field.
              if (event.target.value.trim() === '') setCard(null)
            }}
          />
        </Field>
        {tasks === null && (
          <p className="flex items-center gap-2 text-xs text-dim">
            <Spinner size="sm" label={t('worktrees.readingCards')} />
            {t('worktrees.readingCards')}
          </p>
        )}
        {cards.length > 0 && (
          <FieldGroup label={t('worktrees.cards')}>
            <div className="flex max-h-52 flex-col gap-0.5 overflow-y-auto rounded-md border border-line p-1">
              {cards.map((task) => (
                <RowButton
                  key={task.key}
                  className="shrink-0"
                  selected={card?.key === task.key}
                  title={task.title}
                  start={<span className="font-mono text-2xs">{task.key}</span>}
                  end={task.status}
                  onClick={() => {
                    // Chosen already, it is let go.
                    const letGo = card?.key === task.key
                    setCard(letGo ? null : task)
                    setName(letGo ? '' : branchOf(task))
                  }}
                >
                  {task.title}
                </RowButton>
              ))}
            </div>
          </FieldGroup>
        )}
        {will?.kind === 'new' && (
          <Field label={t('worktrees.from')}>
            <Select value={from} onValueChange={(value) => setFrom(String(value))}>
              <SelectTrigger size="sm" aria-label={t('worktrees.from')}>
                <SelectValue>{(value: unknown) => (value === TRUNK ? t('worktrees.trunk') : String(value))}</SelectValue>
              </SelectTrigger>
              <SelectPopup>
                <SelectItem value={TRUNK}>{t('worktrees.trunk')}</SelectItem>
                {starts.map((start) => (
                  <SelectItem key={start} value={start}>
                    {start}
                  </SelectItem>
                ))}
              </SelectPopup>
            </Select>
          </Field>
        )}
        {will !== null && (
          <p role="status" className={will.kind === 'refused' ? 'text-xs break-words text-bad' : 'text-xs break-words text-dim'}>
            {will.kind === 'refused' ? will.reason : t(`worktrees.will.${will.kind}`, { ...will, name: look?.name ?? '' })}
          </p>
        )}
        {said !== null && (
          <Alert role="alert" tone="bad" title={t('reach.failed.start')}>
            <span className="whitespace-pre-wrap">{said}</span>
          </Alert>
        )}
      </DialogBody>
      <DialogActions>
        <DialogClose render={<Button variant="ghost" />}>{t('refs.cancel')}</DialogClose>
        <Button type="submit" variant="primary" disabled={busy || named === '' || !settled || will?.kind === 'refused'}>
          {will?.kind === 'begun' ? t('worktrees.open') : t('worktrees.start')}
        </Button>
      </DialogActions>
    </form>
  )
}

/** The question before a worktree is removed, with what is in it that is
 * nowhere else: counted when the question opens, and said in the answer. */
function RemoveWorktree({
  path,
  worktree,
  onOpenChange,
}: {
  path: string
  worktree: Worktree | null
  onOpenChange: (open: boolean) => void
}) {
  const { t } = useTranslation()
  const [known, setKnown] = useState<{ losses: WorktreeLosses } | { failed: string } | null>(null)
  const at = worktree?.path ?? null

  useEffect(() => {
    if (at === null) return
    let current = true
    api.worktreeLosses(path, at).then(
      (losses) => {
        if (current) setKnown({ losses })
      },
      (cause: unknown) => {
        if (current) setKnown({ failed: failure(cause) })
      },
    )
    return () => {
      current = false
    }
  }, [path, at])

  const losses = known !== null && 'losses' in known ? known.losses : null
  const lost =
    losses === null ? [] : (['changes', 'commits', 'submodules'] as const).filter((what) => losses[what] > 0)
  const body =
    known === null
      ? t('worktrees.counting')
      : 'failed' in known
        ? known.failed
        : worktree?.missing === true
          ? t('worktrees.removeMissing')
          : worktree?.branch == null
            ? t('worktrees.removeBody', { path: at ?? '' })
            : t('worktrees.removeBodyBranch', { path: at ?? '', branch: worktree.branch })

  return (
    <ConfirmDialog open={worktree !== null} onOpenChange={onOpenChange}>
      <ConfirmDialogPopup size="md">
        <ConfirmDialogHeader>
          <ConfirmDialogTitle className="break-words">
            {t('worktrees.removeTitle', { name: worktree === null ? '' : worktreeName(worktree) })}
          </ConfirmDialogTitle>
          <ConfirmDialogDescription className="break-words">{body}</ConfirmDialogDescription>
        </ConfirmDialogHeader>
        {losses !== null && lost.length > 0 && (
          <ConfirmDialogBody>
            <Alert tone="warn" title={t('worktrees.lost')}>
              <ul className="list-disc pl-4">
                {lost.map((what) => (
                  <li key={what}>{t(`worktrees.loses.${what}`, { count: losses[what] })}</li>
                ))}
              </ul>
            </Alert>
          </ConfirmDialogBody>
        )}
        <ConfirmDialogActions>
          <ConfirmDialogClose render={<Button variant="ghost" />}>{t('changes.keep')}</ConfirmDialogClose>
          <Button
            variant="primary"
            className="bg-bad text-on-bad not-data-disabled:hover:bg-bad/85"
            disabled={losses === null}
            onClick={() => {
              if (worktree === null || losses === null) return
              onOpenChange(false)
              void removeWorktree(path, worktree, losses)
            }}
          >
            {t('worktrees.remove')}
          </Button>
        </ConfirmDialogActions>
      </ConfirmDialogPopup>
    </ConfirmDialog>
  )
}

/** The question before an update leaves commits made in a submodule with
 * nothing naming them. */
function LeaveAdrift({
  path,
  asking,
  onAsk,
  onOpenChange,
}: {
  path: string
  asking: (Working & { kind: 'adrift' }) | null
  onAsk: (asking: Working) => void
  onOpenChange: (open: boolean) => void
}) {
  const { t } = useTranslation()
  return (
    <ConfirmDialog open={asking !== null} onOpenChange={onOpenChange}>
      <ConfirmDialogPopup size="md">
        <ConfirmDialogHeader>
          <ConfirmDialogTitle>{t('worktrees.adriftTitle')}</ConfirmDialogTitle>
          <ConfirmDialogDescription>{t('worktrees.adriftBody')}</ConfirmDialogDescription>
        </ConfirmDialogHeader>
        <ConfirmDialogBody>
          <ul className="list-disc pl-4 text-sm">
            {asking?.adrift.map((adrift) => (
              <li key={adrift.path}>{t('worktrees.adriftIn', { path: adrift.path, count: adrift.commits })}</li>
            ))}
          </ul>
        </ConfirmDialogBody>
        <ConfirmDialogActions>
          <ConfirmDialogClose render={<Button variant="ghost" />}>{t('changes.keep')}</ConfirmDialogClose>
          <Button
            variant="primary"
            className="bg-bad text-on-bad not-data-disabled:hover:bg-bad/85"
            onClick={() => {
              if (asking === null) return
              onOpenChange(false)
              void bringSubmodules(path, asking.paths, onAsk, asking.adrift)
            }}
          >
            {t('worktrees.adriftConfirm')}
          </Button>
        </ConfirmDialogActions>
      </ConfirmDialogPopup>
    </ConfirmDialog>
  )
}
