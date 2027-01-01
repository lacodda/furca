import { useEffect, useState, type FormEvent, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  ContextMenu,
  ContextMenuItem,
  ContextMenuPopup,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from '@/components/ui/context-menu'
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
import {
  Dialog,
  DialogActions,
  DialogBody,
  DialogClose,
  DialogDescription,
  DialogHeader,
  DialogPopup,
  DialogTitle,
} from '@/components/ui/dialog'
import { Field } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Textarea } from '@/components/ui/textarea'
import { api, failure } from '@/lib/api'
import { useAsked } from '@/lib/asked'
import type { Branch } from '@/lib/generated/Branch'
import type { Commit } from '@/lib/generated/Commit'
import type { Sidebar } from '@/lib/generated/Sidebar'
import { positionOf, rowAt } from '@/lib/graph'
import { short } from '@/lib/names'
import {
  checkoutBranch,
  checkoutCommit,
  cherryPick,
  deleteBranch,
  deleteRemoteBranch,
  deleteTag,
  mergeInto,
  pushTag,
  revertCommit,
  useReach,
} from '@/lib/remote'
import { useHalfway } from '@/lib/repos'
import { openInTab } from '@/lib/tabs'
import { useWorkingCopy } from '@/lib/working'
import { elsewhere } from '@/lib/worktrees'
import { ConfirmDiscard } from './ConfirmDiscard'
import { RemoteDialog, RemoveRemote } from './Reach'
import { RebaseDialogs, type Rewriting } from './Rebase'
import { WorktreeDialogs, type Working } from './Worktrees'

/*
 * Branches and tags from the window: the dialogs that make, rename and delete
 * them and set what a branch follows, opened from the left column's menu and
 * from the graph's. What each one means - which new branch follows what, what
 * a deletion loses - is furca-core's (ADR 0022); the dialogs say it before it
 * is done, and git's own words when it refuses. Merging one into the current
 * branch, and picking or reverting a commit, are asked here too (ADR 0023);
 * what rewrites commits - a rebase, a squash, an absorb - is asked in
 * `Rebase.tsx` (ADR 0024), and worktrees and submodules in `Worktrees.tsx`
 * (ADR 0027).
 */

/** A question the window is asking about a ref: which dialog is open. */
export type Asking =
  /** `label` is how `from` is shown - a branch's or a tag's name, a short
   * id - and `follows` the name that would follow it, for a remote branch. */
  | { kind: 'branch'; from: string; label: string; at: string; follows?: string }
  | { kind: 'rename'; branch: string }
  | { kind: 'follow'; branch: Branch }
  | { kind: 'delete-branch'; branch: Branch }
  /** `branch` is its name on `remote`. */
  | { kind: 'delete-remote-branch'; remote: string; branch: string; target: string }
  | { kind: 'tag'; target: string; at: string }
  | { kind: 'delete-tag'; tag: string }
  | { kind: 'add-remote' }
  | { kind: 'edit-remote'; remote: string }
  | { kind: 'remove-remote'; remote: string }
  /** `name` is what git is told - a branch, a remote branch, a tag, a
   * commit - and `label` how it is shown; `into` the branch it goes into. */
  | { kind: 'merge'; name: string; label: string; into: string }
  | { kind: 'pick'; commit: Commit; into: string }
  | { kind: 'revert'; commit: Commit; into: string }
  | Rewriting
  | Working

/** The dialog `asking` names, over the repository at `path`. */
export function RefDialogs({
  path,
  sidebar,
  asking,
  onAsk,
  onDone,
}: {
  path: string
  sidebar: Sidebar
  asking: Asking | null
  /** Opens the next question, for an answer that leads to one. */
  onAsk: (asking: Asking) => void
  onDone: () => void
}) {
  const shut = (open: boolean) => {
    if (!open) onDone()
  }
  const kind = asking?.kind
  const asked = useAsked(kind)
  const remotes = sidebar.remotes.map((remote) => remote.name)
  return (
    <>
      {asked('branch') && (
        <FormDialog open={kind === 'branch'} onOpenChange={shut}>
          {asking?.kind === 'branch' && <BranchForm path={path} asking={asking} onDone={onDone} />}
        </FormDialog>
      )}
      {asked('rename') && (
        <FormDialog open={kind === 'rename'} onOpenChange={shut}>
          {asking?.kind === 'rename' && <RenameForm path={path} branch={asking.branch} onDone={onDone} />}
        </FormDialog>
      )}
      {asked('follow') && (
        <FormDialog open={kind === 'follow'} onOpenChange={shut}>
          {asking?.kind === 'follow' && <FollowForm path={path} sidebar={sidebar} branch={asking.branch} onDone={onDone} />}
        </FormDialog>
      )}
      {(asked('delete-branch') || asked('delete-remote-branch')) && (
        <DeleteBranch path={path} sidebar={sidebar} doomed={doomedBy(asking)} onOpenChange={shut} />
      )}
      {asked('tag') && (
        <FormDialog open={kind === 'tag'} onOpenChange={shut}>
          {asking?.kind === 'tag' && <TagForm path={path} asking={asking} remotes={remotes} onDone={onDone} />}
        </FormDialog>
      )}
      {/* Drawn afresh for each tag, so no box ticked for the last one stays
          ticked. */}
      {asked('delete-tag') && (
        <DeleteTag
          key={asking?.kind === 'delete-tag' ? asking.tag : ''}
          path={path}
          tag={asking?.kind === 'delete-tag' ? asking.tag : null}
          remotes={remotes}
          onOpenChange={shut}
        />
      )}
      {asked('add-remote') && <RemoteDialog path={path} open={kind === 'add-remote'} onOpenChange={shut} />}
      {asked('edit-remote') && (
        <RemoteDialog
          path={path}
          remote={asking?.kind === 'edit-remote' ? sidebar.remotes.find((remote) => remote.name === asking.remote) : undefined}
          open={kind === 'edit-remote'}
          onOpenChange={shut}
        />
      )}
      {asked('remove-remote') && (
        <RemoveRemote
          path={path}
          name={asking?.kind === 'remove-remote' ? asking.remote : ''}
          open={kind === 'remove-remote'}
          onOpenChange={shut}
        />
      )}
      {asked('merge') && (
        <FormDialog open={kind === 'merge'} onOpenChange={shut}>
          {asking?.kind === 'merge' && <MergeForm path={path} asking={asking} onDone={onDone} />}
        </FormDialog>
      )}
      {(asked('pick') || asked('revert')) && (
        <PickOrRevert path={path} asking={asking?.kind === 'pick' || asking?.kind === 'revert' ? asking : null} onOpenChange={shut} />
      )}
      <RebaseDialogs
        path={path}
        asking={
          asking?.kind === 'rebase' || asking?.kind === 'plan' || asking?.kind === 'squash' || asking?.kind === 'absorb' ? asking : null
        }
        onDone={onDone}
      />
      <WorktreeDialogs
        path={path}
        sidebar={sidebar}
        asking={asking?.kind === 'start' || asking?.kind === 'remove-worktree' || asking?.kind === 'adrift' ? asking : null}
        onAsk={onAsk}
        onDone={onDone}
      />
    </>
  )
}

/** A merge of `name` into the current branch, with the one choice git leaves
 * open: a merge commit even where moving the branch along would do. */
function MergeForm({ path, asking, onDone }: { path: string; asking: Asking & { kind: 'merge' }; onDone: () => void }) {
  const { t } = useTranslation()
  const [always, setAlways] = useState(false)

  function submit(event: FormEvent) {
    event.preventDefault()
    onDone()
    void mergeInto(path, asking.name, always ? 'never' : 'as-configured')
  }

  return (
    <form onSubmit={submit}>
      <DialogHeader>
        <DialogTitle className="break-words">{t('merge.mergeTitle', { name: asking.label, into: asking.into })}</DialogTitle>
        <DialogDescription>{t('merge.mergeBody', { into: asking.into })}</DialogDescription>
      </DialogHeader>
      <DialogBody className="flex flex-col gap-3">
        <Checkbox checked={always} onCheckedChange={setAlways}>
          {t('merge.noFastForward')}
        </Checkbox>
      </DialogBody>
      <DialogActions>
        <DialogClose render={<Button variant="ghost" />}>{t('refs.cancel')}</DialogClose>
        <Button type="submit" variant="primary" autoFocus>
          {t('merge.merge')}
        </Button>
      </DialogActions>
    </form>
  )
}

/** The question before a commit is picked onto the current branch, or
 * reverted on it: what the new commit will be. */
function PickOrRevert({
  path,
  asking,
  onOpenChange,
}: {
  path: string
  asking: (Asking & { kind: 'pick' | 'revert' }) | null
  onOpenChange: (open: boolean) => void
}) {
  const { t } = useTranslation()
  const commit = asking?.commit
  const merge = (commit?.parents.length ?? 0) > 1
  const values = { at: commit === undefined ? '' : short(commit.id), into: asking?.into ?? '', subject: commit?.subject ?? '' }
  const pick = asking?.kind === 'pick'
  const body = pick ? (merge ? 'merge.pickMergeBody' : 'merge.pickBody') : merge ? 'merge.revertMergeBody' : 'merge.revertBody'
  return (
    <ConfirmDialog open={asking !== null} onOpenChange={onOpenChange}>
      <ConfirmDialogPopup size="md">
        <ConfirmDialogHeader>
          <ConfirmDialogTitle className="break-words">
            {pick ? t('merge.pickTitle', values) : t('merge.revertTitle', values)}
          </ConfirmDialogTitle>
          <ConfirmDialogDescription>{t(body, values)}</ConfirmDialogDescription>
        </ConfirmDialogHeader>
        <ConfirmDialogActions>
          <ConfirmDialogClose render={<Button variant="ghost" />}>{t('refs.cancel')}</ConfirmDialogClose>
          <Button
            variant="primary"
            onClick={() => {
              if (commit === undefined) return
              onOpenChange(false)
              void (pick ? cherryPick(path, commit.id) : revertCommit(path, commit.id))
            }}
          >
            {pick ? t('merge.pick') : t('merge.revert')}
          </Button>
        </ConfirmDialogActions>
      </ConfirmDialogPopup>
    </ConfirmDialog>
  )
}

/** A dialog drawn only while it is open, so each opening starts afresh. */
function FormDialog({
  open,
  onOpenChange,
  children,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  children: ReactNode
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogPopup size="sm">{children}</DialogPopup>
    </Dialog>
  )
}

/** How a form that runs git stands: going, and what git said if it refused. */
function useRun() {
  const [busy, setBusy] = useState(false)
  const [said, setSaid] = useState<string | null>(null)
  const run = (work: Promise<unknown>, done: () => void) => {
    setBusy(true)
    setSaid(null)
    work.then(
      () => {
        setBusy(false)
        done()
      },
      (cause: unknown) => {
        setBusy(false)
        setSaid(failure(cause))
      },
    )
  }
  return { busy, said, run }
}

function Refused({ said }: { said: string | null }) {
  const { t } = useTranslation()
  if (said === null) return null
  return (
    <Alert tone="bad" title={t('refs.failed')}>
      <span className="whitespace-pre-wrap">{said}</span>
    </Alert>
  )
}

/** A new branch at `from`, checked out unless the box is cleared. */
function BranchForm({ path, asking, onDone }: { path: string; asking: Asking & { kind: 'branch' }; onDone: () => void }) {
  const { t } = useTranslation()
  const [name, setName] = useState('')
  const [checkout, setCheckout] = useState(true)
  const { busy, said, run } = useRun()

  function submit(event: FormEvent) {
    event.preventDefault()
    run(api.branchCreate(path, name.trim(), asking.from, checkout), onDone)
  }

  return (
    <form onSubmit={submit}>
      <DialogHeader>
        <DialogTitle>{t('refs.branchTitle')}</DialogTitle>
        <DialogDescription>
          {asking.label === asking.at
            ? t('refs.branchAt', { at: asking.at })
            : t('refs.branchFrom', { from: asking.label, at: asking.at })}{' '}
          {asking.follows === undefined
            ? t('refs.branchAlone')
            : t('refs.branchFollows', { name: asking.follows, from: asking.label })}
        </DialogDescription>
      </DialogHeader>
      <DialogBody className="flex flex-col gap-3">
        <Field label={t('refs.name')} help={t('refs.nameHelp')}>
          <Input autoFocus value={name} spellCheck={false} onChange={(event) => setName(event.target.value)} />
        </Field>
        <Checkbox checked={checkout} onCheckedChange={setCheckout}>
          {t('refs.checkoutAfter')}
        </Checkbox>
        <Refused said={said} />
      </DialogBody>
      <DialogActions>
        <DialogClose render={<Button variant="ghost" />}>{t('refs.cancel')}</DialogClose>
        <Button type="submit" variant="primary" disabled={busy || name.trim() === ''}>
          {checkout ? t('refs.createAndCheckout') : t('refs.create')}
        </Button>
      </DialogActions>
    </form>
  )
}

function RenameForm({ path, branch, onDone }: { path: string; branch: string; onDone: () => void }) {
  const { t } = useTranslation()
  const [name, setName] = useState(branch)
  const { busy, said, run } = useRun()

  function submit(event: FormEvent) {
    event.preventDefault()
    run(api.branchRename(path, branch, name.trim()), onDone)
  }

  return (
    <form onSubmit={submit}>
      <DialogHeader>
        <DialogTitle>{t('refs.renameTitle', { name: branch })}</DialogTitle>
        <DialogDescription>{t('refs.renameBody')}</DialogDescription>
      </DialogHeader>
      <DialogBody className="flex flex-col gap-3">
        <Field label={t('refs.name')} help={t('refs.nameHelp')}>
          <Input autoFocus value={name} spellCheck={false} onChange={(event) => setName(event.target.value)} />
        </Field>
        <Refused said={said} />
      </DialogBody>
      <DialogActions>
        <DialogClose render={<Button variant="ghost" />}>{t('refs.cancel')}</DialogClose>
        <Button type="submit" variant="primary" disabled={busy || name.trim() === '' || name.trim() === branch}>
          {t('refs.rename')}
        </Button>
      </DialogActions>
    </form>
  )
}

/** Which remote branch `branch` follows. It starts on the one it follows, or
 * else the one of its own name, or else the first there is. */
function FollowForm({
  path,
  sidebar,
  branch,
  onDone,
}: {
  path: string
  sidebar: Sidebar
  branch: Branch
  onDone: () => void
}) {
  const { t } = useTranslation()
  const names = sidebar.refs.remote_branches.map((each) => each.name)
  const ownName = names.find((name) => name.endsWith(`/${branch.name}`))
  const [chosen, setChosen] = useState<string>(branch.upstream?.name ?? ownName ?? names[0] ?? '')
  const { busy, said, run } = useRun()

  function submit(event: FormEvent) {
    event.preventDefault()
    run(api.branchFollow(path, branch.name, chosen), onDone)
  }

  return (
    <form onSubmit={submit}>
      <DialogHeader>
        <DialogTitle>{t('refs.followTitle', { name: branch.name })}</DialogTitle>
        <DialogDescription>{names.length === 0 ? t('refs.noRemoteBranches') : t('refs.followBody')}</DialogDescription>
      </DialogHeader>
      <DialogBody className="flex flex-col gap-3">
        {names.length > 0 && (
          <Field label={t('refs.followField')}>
            <Select value={chosen} onValueChange={(value) => setChosen(String(value))}>
              <SelectTrigger size="sm" aria-label={t('refs.followField')}>
                <SelectValue>{(value: unknown) => String(value)}</SelectValue>
              </SelectTrigger>
              <SelectPopup>
                {names.map((name) => (
                  <SelectItem key={name} value={name}>
                    {name}
                  </SelectItem>
                ))}
              </SelectPopup>
            </Select>
          </Field>
        )}
        <Refused said={said} />
      </DialogBody>
      <DialogActions>
        <DialogClose render={<Button variant="ghost" />}>{t('refs.cancel')}</DialogClose>
        <Button type="submit" variant="primary" disabled={busy || chosen === ''}>
          {t('refs.follow')}
        </Button>
      </DialogActions>
    </form>
  )
}

/** A branch the window asks about deleting: one here, or one on `remote`. */
interface Doomed {
  /** Its name as listed here: `topic`, or `origin/topic`. */
  name: string
  /** Its name where it is. */
  branch: string
  remote: string | null
  target: string
}

function doomedBy(asking: Asking | null): Doomed | null {
  if (asking?.kind === 'delete-branch') {
    const { name, target } = asking.branch
    return { name, branch: name, remote: null, target }
  }
  if (asking?.kind === 'delete-remote-branch') {
    const { remote, branch, target } = asking
    return { name: `${remote}/${branch}`, branch, remote, target }
  }
  return null
}

/** The question before a branch is deleted, here or on its remote, with how
 * many commits only it holds: counted when the question opens, and said in
 * the answer. */
function DeleteBranch({
  path,
  sidebar,
  doomed,
  onOpenChange,
}: {
  path: string
  sidebar: Sidebar
  doomed: Doomed | null
  onOpenChange: (open: boolean) => void
}) {
  const { t } = useTranslation()
  const [lost, setLost] = useState<{ name: string; count: number } | { name: string; failed: string } | null>(null)
  const name = doomed?.name ?? null
  const remote = doomed?.remote ?? null

  useEffect(() => {
    if (name === null) return
    let current = true
    const counted = remote === null ? api.branchLost(path, name) : api.remoteBranchLost(path, name)
    counted.then(
      (count) => {
        if (current) setLost({ name, count })
      },
      (cause: unknown) => {
        if (current) setLost({ name, failed: failure(cause) })
      },
    )
    return () => {
      current = false
    }
  }, [path, name, remote])

  const following = remote === null ? [] : sidebar.refs.branches.filter((each) => each.upstream?.name === name).map((each) => each.name)
  const known = lost !== null && lost.name === name ? lost : null
  const count = known !== null && 'count' in known ? known.count : null
  const body =
    known === null
      ? t('refs.deleteCounting')
      : 'failed' in known
        ? known.failed
        : t(remote === null ? 'refs.deleteBody' : 'refs.deleteThereBody', {
            count: known.count,
            at: doomed ? short(doomed.target) : '',
          })

  return (
    <ConfirmDialog open={doomed !== null} onOpenChange={onOpenChange}>
      <ConfirmDialogPopup size="md">
        <ConfirmDialogHeader>
          <ConfirmDialogTitle className="break-words">
            {remote === null
              ? t('refs.deleteTitle', { name: name ?? '' })
              : t('refs.deleteThereTitle', { name: doomed?.branch ?? '', remote })}
          </ConfirmDialogTitle>
          <ConfirmDialogDescription>
            {body}
            {following.length > 0 && ` ${t('refs.deleteThereFollowed', { names: following.join(', '), count: following.length })}`}
          </ConfirmDialogDescription>
        </ConfirmDialogHeader>
        <ConfirmDialogActions>
          <ConfirmDialogClose render={<Button variant="ghost" />}>{t('changes.keep')}</ConfirmDialogClose>
          <Button
            variant="primary"
            className="bg-bad text-on-bad not-data-disabled:hover:bg-bad/85"
            disabled={count === null}
            onClick={() => {
              if (name === null || count === null) return
              onOpenChange(false)
              void (remote === null ? deleteBranch(path, name, count) : deleteRemoteBranch(path, remote, name, count))
            }}
          >
            {t('refs.deleteConfirm')}
          </Button>
        </ConfirmDialogActions>
      </ConfirmDialogPopup>
    </ConfirmDialog>
  )
}

/** A new tag on `target`: annotated when it has a message, and pushed once
 * it is made when the box is ticked. */
function TagForm({
  path,
  asking,
  remotes,
  onDone,
}: {
  path: string
  asking: Asking & { kind: 'tag' }
  remotes: string[]
  onDone: () => void
}) {
  const { t } = useTranslation()
  const [name, setName] = useState('')
  const [message, setMessage] = useState('')
  const [push, setPush] = useState(false)
  const { busy, said, run } = useRun()
  const only = remotes.length === 1 ? remotes[0] : undefined

  function submit(event: FormEvent) {
    event.preventDefault()
    const named = name.trim()
    run(api.tagCreate(path, named, asking.target, message.trim() === '' ? null : message), () => {
      onDone()
      if (push) void pushTag(path, named, only === undefined ? { to: 'all' } : { to: 'named', name: only })
    })
  }

  return (
    <form onSubmit={submit}>
      <DialogHeader>
        <DialogTitle>{t('refs.tagTitle')}</DialogTitle>
        <DialogDescription>{t('refs.tagBody', { at: asking.at })}</DialogDescription>
      </DialogHeader>
      <DialogBody className="flex flex-col gap-3">
        <Field label={t('refs.name')}>
          <Input autoFocus value={name} spellCheck={false} onChange={(event) => setName(event.target.value)} />
        </Field>
        <Field label={t('refs.tagMessage')} help={t('refs.tagMessageHelp')}>
          <Textarea rows={3} value={message} onChange={(event) => setMessage(event.target.value)} />
        </Field>
        {remotes.length > 0 && (
          <Checkbox checked={push} onCheckedChange={setPush}>
            {only === undefined ? t('refs.tagPushAll') : t('refs.tagPush', { remote: only })}
          </Checkbox>
        )}
        <Refused said={said} />
      </DialogBody>
      <DialogActions>
        <DialogClose render={<Button variant="ghost" />}>{t('refs.cancel')}</DialogClose>
        <Button type="submit" variant="primary" disabled={busy || name.trim() === ''}>
          {t('refs.tagCreate')}
        </Button>
      </DialogActions>
    </form>
  )
}

/** The question before a tag is deleted, with the remotes to take it away
 * from too: one that keeps it gives it back on the next fetch. */
function DeleteTag({
  path,
  tag,
  remotes,
  onOpenChange,
}: {
  path: string
  tag: string | null
  remotes: string[]
  onOpenChange: (open: boolean) => void
}) {
  const { t } = useTranslation()
  const [there, setThere] = useState<string[]>([])
  if (remotes.length === 0) {
    return (
      <ConfirmDiscard
        open={tag !== null}
        onOpenChange={onOpenChange}
        title={t('refs.deleteTagTitle', { name: tag ?? '' })}
        body={t('refs.deleteTagHere')}
        confirm={t('refs.deleteConfirm')}
        onConfirm={() => {
          if (tag === null) return
          onOpenChange(false)
          void deleteTag(path, tag, [])
        }}
      />
    )
  }
  return (
    <ConfirmDialog open={tag !== null} onOpenChange={onOpenChange}>
      <ConfirmDialogPopup size="md">
        <ConfirmDialogHeader>
          <ConfirmDialogTitle className="break-words">{t('refs.deleteTagTitle', { name: tag ?? '' })}</ConfirmDialogTitle>
          <ConfirmDialogDescription>{t('refs.deleteTagBody')}</ConfirmDialogDescription>
        </ConfirmDialogHeader>
        <ConfirmDialogBody className="flex flex-col gap-2">
          {remotes.map((remote) => (
            <Checkbox
              key={remote}
              checked={there.includes(remote)}
              onCheckedChange={(checked) =>
                setThere((now) => (checked ? [...now, remote] : now.filter((each) => each !== remote)))
              }
            >
              {t('refs.deleteTagOn', { remote })}
            </Checkbox>
          ))}
        </ConfirmDialogBody>
        <ConfirmDialogActions>
          <ConfirmDialogClose render={<Button variant="ghost" />}>{t('changes.keep')}</ConfirmDialogClose>
          <Button
            variant="primary"
            className="bg-bad text-on-bad not-data-disabled:hover:bg-bad/85"
            onClick={() => {
              if (tag === null) return
              onOpenChange(false)
              void deleteTag(path, tag, remotes.filter((remote) => there.includes(remote)))
            }}
          >
            {t('refs.deleteConfirm')}
          </Button>
        </ConfirmDialogActions>
      </ConfirmDialogPopup>
    </ConfirmDialog>
  )
}

/** The item that checks the local branch `name` out - or, for one checked out
 * in another worktree, where git keeps it to itself, opens that worktree. */
export function CheckOutItem({
  path,
  sidebar,
  name,
  disabled,
}: {
  path: string
  sidebar: Sidebar | null
  name: string
  disabled: boolean
}) {
  const { t } = useTranslation()
  const tree = sidebar === null ? undefined : elsewhere(sidebar, name)
  if (tree !== undefined) {
    return (
      <ContextMenuItem title={tree.path} onClick={() => openInTab(tree.path)}>
        {t('worktrees.openWith', { name })}
      </ContextMenuItem>
    )
  }
  return (
    <ContextMenuItem disabled={disabled} onClick={() => void checkoutBranch(path, name)}>
      {t('refs.checkout', { name })}
    </ContextMenuItem>
  )
}

/** The commit a context menu over the graph was asked for: the row under the
 * pointer, or - from the keyboard, where the event comes from the grid - the
 * row chosen in it. */
function commitOf(target: EventTarget | null): string | null {
  if (!(target instanceof Element)) return null
  const row = target.closest<HTMLElement>('[data-commit]')
  if (row) return row.dataset.commit ?? null
  const grid = target.closest('[role=grid]')
  const active = grid?.getAttribute('aria-activedescendant')
  const chosen = active ? document.getElementById(active) : null
  return chosen?.dataset.commit ?? null
}

/**
 * What can be done to a commit of the graph, on a right click or the menu key:
 * check out a branch that is on it, check the commit itself out on no branch,
 * make a branch or a tag on it, merge it into the current branch, pick or
 * revert its change there, rebase the current branch onto it - or, for a
 * commit of the current branch, rewrite from it on: by a plan, squashed into
 * one, or with what is staged absorbed into it.
 */
export function CommitMenu({ path, sidebar, children }: { path: string; sidebar: Sidebar | null; children: ReactNode }) {
  const { t } = useTranslation()
  const [commit, setCommit] = useState<string | null>(null)
  // The commit itself, once its row is found: what a pick or a revert says.
  const [read, setRead] = useState<Commit | null>(null)
  const [open, setOpen] = useState(false)
  const [asking, setAsking] = useState<Asking | null>(null)
  const busy = useReach(path).run !== null
  const halfway = useHalfway(path)
  const stopped = halfway.state === 'read' && halfway.value !== null
  const onIt = sidebar?.refs.branches.filter((branch) => branch.target === commit && !branch.head) ?? []
  const here = sidebar?.head.detached === true && sidebar.head.commit === commit
  const atHead = sidebar?.head.commit === commit
  const into = sidebar?.head.branch ?? 'HEAD'
  const known = read !== null && read.id === commit ? read : null
  const first = stopped ? t('merge.halfwayFirst') : undefined
  const copy = useWorkingCopy(path)
  const staged = copy.state === 'read' ? copy.counts.staged : 0

  return (
    <>
      <ContextMenu
        open={open}
        onOpenChange={(next, details) => {
          if (!next) {
            setOpen(false)
            return
          }
          const at = commitOf(details.event?.target ?? null)
          if (at !== null && sidebar !== null) {
            setCommit(at)
            setOpen(true)
            void positionOf(path, at).then((row) => {
              const found = row === null ? undefined : rowAt(path, row)?.commit
              if (found !== undefined) setRead(found)
            })
          }
        }}
      >
        <ContextMenuTrigger render={<div className="h-full min-h-0" />}>{children}</ContextMenuTrigger>
        <ContextMenuPopup size="lg">
          {commit !== null && (
            <>
              {onIt.map((branch) => (
                <CheckOutItem key={branch.name} path={path} sidebar={sidebar} name={branch.name} disabled={busy} />
              ))}
              <ContextMenuItem disabled={busy || here} onClick={() => void checkoutCommit(path, commit)}>
                {t('refs.checkoutCommit', { at: short(commit) })}
              </ContextMenuItem>
              <ContextMenuSeparator />
              <ContextMenuItem
                onClick={() => setAsking({ kind: 'branch', from: commit, label: short(commit), at: short(commit) })}
              >
                {t('refs.newBranchHere')}
              </ContextMenuItem>
              <ContextMenuItem onClick={() => setAsking({ kind: 'tag', target: commit, at: short(commit) })}>
                {t('refs.newTagHere')}
              </ContextMenuItem>
              <ContextMenuSeparator />
              <ContextMenuItem
                disabled={busy || stopped || atHead}
                title={first}
                onClick={() => setAsking({ kind: 'merge', name: commit, label: short(commit), into })}
              >
                {t('merge.mergeMenu', { name: short(commit), into })}
              </ContextMenuItem>
              <ContextMenuItem
                disabled={busy || stopped || atHead || known === null}
                title={first}
                onClick={() => {
                  if (known !== null) setAsking({ kind: 'pick', commit: known, into })
                }}
              >
                {t('merge.pickMenu', { at: short(commit), into })}
              </ContextMenuItem>
              <ContextMenuItem
                disabled={busy || stopped || known === null}
                title={first}
                onClick={() => {
                  if (known !== null) setAsking({ kind: 'revert', commit: known, into })
                }}
              >
                {t('merge.revertMenu', { at: short(commit) })}
              </ContextMenuItem>
              <ContextMenuSeparator />
              <ContextMenuItem
                disabled={busy || stopped || atHead}
                title={first}
                onClick={() => setAsking({ kind: 'rebase', name: commit, label: short(commit), into })}
              >
                {t('rebase.ontoMenu', { name: short(commit), into })}
              </ContextMenuItem>
              <ContextMenuItem
                disabled={busy || stopped || known === null}
                title={first}
                onClick={() => {
                  if (known !== null) setAsking({ kind: 'plan', commit: known, into })
                }}
              >
                {t('rebase.planMenu', { at: short(commit) })}
              </ContextMenuItem>
              <ContextMenuItem
                disabled={busy || stopped || atHead || known === null}
                title={first}
                onClick={() => {
                  if (known !== null) setAsking({ kind: 'squash', commit: known, into })
                }}
              >
                {t('rebase.squashMenu', { at: short(commit) })}
              </ContextMenuItem>
              <ContextMenuItem
                disabled={busy || stopped || known === null || staged === 0}
                title={first ?? (staged === 0 ? t('rebase.nothingStaged') : undefined)}
                onClick={() => {
                  if (known !== null) setAsking({ kind: 'absorb', commit: known })
                }}
              >
                {t('rebase.absorbMenu', { at: short(commit) })}
              </ContextMenuItem>
            </>
          )}
        </ContextMenuPopup>
      </ContextMenu>
      {sidebar && <RefDialogs path={path} sidebar={sidebar} asking={asking} onAsk={setAsking} onDone={() => setAsking(null)} />}
    </>
  )
}
