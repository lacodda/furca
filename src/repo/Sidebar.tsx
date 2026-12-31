import { useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Archive, Box, Boxes, Folder, FolderGit2, GitBranch, Globe, Layers, Tag as TagIcon } from 'lucide-react'
import { Alert } from '@/components/ui/alert'
import {
  ContextMenu,
  ContextMenuItem,
  ContextMenuPopup,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from '@/components/ui/context-menu'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Spinner } from '@/components/ui/spinner'
import { TreeView } from '@/components/ui/tree-view'
import type { TreeNode } from '@/components/ui/tree-rows'
import type { Branch } from '@/lib/generated/Branch'
import type { RemoteBranch } from '@/lib/generated/RemoteBranch'
import type { Sidebar as SidebarData } from '@/lib/generated/Sidebar'
import type { Worktree } from '@/lib/generated/Worktree'
import { columnRow, commitOfColumnRow, type ColumnRow } from '@/lib/graph-labels'
import { aheadBehind, byVersionDescending, nameTree, short, type NameNode } from '@/lib/names'
import { checkoutBranch, checkoutCommit, fetchFrom, pruneRemote, pushTag, startOn, unfollow, useReach } from '@/lib/remote'
import { useHalfway, useSidebar } from '@/lib/repos'
import { openInTab } from '@/lib/tabs'
import { behind, directory, elsewhere, fixed, listed, worktreeName } from '@/lib/worktrees'
import { cn } from 'dowel-ui'
import { CheckOutItem, RefDialogs, type Asking } from './Refs'
import { bringSubmodules } from './Worktrees'

/** The sections open when a repository is first shown: what a person looks
 * at most. Tags and stashes can be hundreds of rows, and open on asking. */
const FIRST_OPEN = ['branches', 'remotes']

/** Which folders are open, per repository, kept while the window is: going
 * back to a tab finds its column as it was left. */
const openByRepository = new Map<string, Set<string>>()

/**
 * The left column: Branches, Remotes, Tags, Stashes, Worktrees and Submodules,
 * as Fork lays them out - one tree with one tab stop, arrows to move. Choosing
 * a branch, a tag, a stash entry or a worktree takes the graph to its commit
 * (`onJump`).
 * The counts beside a branch are how far it is from its upstream, as of the
 * last fetch.
 */
export function Sidebar({ path, onJump }: { path: string; onJump?: (commit: string) => void }) {
  const { t } = useTranslation()
  const read = useSidebar(path)
  const [open, setOpen] = useState<Set<string>>(
    () => openByRepository.get(path) ?? new Set(FIRST_OPEN),
  )
  const [chosen, setChosen] = useState<string | undefined>(undefined)

  if (read.state === 'reading') {
    return (
      <div className="flex h-full items-center justify-center">
        <Spinner label={t('column.reading')} />
      </div>
    )
  }
  if (read.state === 'failed') {
    return (
      <div className="p-3">
        <Alert tone="bad" title={t('column.failed')}>
          {read.reason}
        </Alert>
      </div>
    )
  }

  return (
    <ScrollArea label={t('column.label')} orientation="vertical" className="h-full">
      <RowMenu path={path} data={read.value}>
        <TreeView
          label={t('column.label')}
          nodes={named(sections(read.value, t))}
          open={open}
          onOpenChange={(next) => {
            openByRepository.set(path, next)
            setOpen(next)
          }}
          selected={chosen}
          onSelect={(id) => {
            setChosen(id)
            const commit = commitOfColumnRow(read.value, id)
            if (commit !== null) onJump?.(commit)
          }}
          className="p-1.5"
        />
      </RowMenu>
    </ScrollArea>
  )
}

/** The nodes with each one's id written on its words, which is how a menu
 * learns what it was asked for over. The id the tree gives a row's element is
 * the tree's own, and has changed under this column once. */
function named(nodes: TreeNode[]): TreeNode[] {
  return nodes.map((node) => ({
    ...node,
    label: (
      <span data-row={node.id} className="contents">
        {node.label}
      </span>
    ),
    children: node.children && named(node.children),
  }))
}

/** The row of the column a context menu was asked for over: the one under the
 * pointer, or - from the keyboard, where the event comes from the tree itself
 * - the one the tree's cursor is on. */
function rowOf(target: EventTarget | null): string | null {
  if (!(target instanceof Element)) return null
  const under = target.closest('[role=treeitem]')
  const cursor = under === null ? target.closest('[role=tree]')?.getAttribute('aria-activedescendant') : null
  const row = under ?? (cursor == null ? null : document.getElementById(cursor))
  return row?.querySelector<HTMLElement>('[data-row]')?.dataset.row ?? null
}

/** Every remote the column shows: the configured ones, and any a
 * remote-tracking branch names without one. */
function remoteNamesOf(data: SidebarData): string[] {
  const named = data.refs.remote_branches.map((branch) => branch.remote ?? branch.name.split('/')[0] ?? branch.name)
  return [...new Set([...data.remotes.map((remote) => remote.name), ...named])]
}

/** Whether a row has anything to do to it, and so a menu. */
function hasMenu(row: ColumnRow, data: SidebarData): boolean {
  switch (row.kind) {
    case 'section':
      return row.section !== 'stashes' && (row.section !== 'submodules' || data.submodules.length > 0)
    case 'remote':
      return data.remotes.some((remote) => remote.name === row.remote)
    case 'branch':
    case 'remote-branch':
    case 'tag':
    case 'worktree':
    case 'submodule':
      return true
    case 'other':
      return false
  }
}

/**
 * What can be done to a row of the column, on a right click or the menu key:
 * to a branch, check it out, branch from it, rename it, set what it follows,
 * delete it; to a remote branch, check it out as a local one; to a tag, check
 * it out on no branch, push it, delete it; to a remote, fetch it, prune it,
 * change it or remove it; to a worktree, open it or remove it; to a submodule,
 * open it or bring it to the commit recorded for it; to a section, make one of
 * what it holds. Rows with nothing to do open no menu.
 */
function RowMenu({ path, data, children }: { path: string; data: SidebarData; children: ReactNode }) {
  const [row, setRow] = useState<ColumnRow | null>(null)
  const [open, setOpen] = useState(false)
  const [asking, setAsking] = useState<Asking | null>(null)

  return (
    <>
      <ContextMenu
        open={open}
        onOpenChange={(next, details) => {
          if (!next) {
            setOpen(false)
            return
          }
          const id = rowOf(details.event?.target ?? null)
          const at = id === null ? null : columnRow(id, remoteNamesOf(data))
          if (at !== null && hasMenu(at, data)) {
            setRow(at)
            setOpen(true)
          }
        }}
      >
        <ContextMenuTrigger render={<div />}>{children}</ContextMenuTrigger>
        <ContextMenuPopup size="lg">{row && <RowItems path={path} data={data} row={row} onAsk={setAsking} />}</ContextMenuPopup>
      </ContextMenu>
      <RefDialogs path={path} sidebar={data} asking={asking} onAsk={setAsking} onDone={() => setAsking(null)} />
    </>
  )
}

function RowItems({
  path,
  data,
  row,
  onAsk,
}: {
  path: string
  data: SidebarData
  row: ColumnRow
  onAsk: (asking: Asking) => void
}) {
  const { t } = useTranslation()
  const busy = useReach(path).run !== null
  const halfway = useHalfway(path)
  const stopped = halfway.state === 'read' && halfway.value !== null
  const remotes = data.remotes
  const head = data.head.commit
  const into = data.head.branch ?? 'HEAD'
  // Merging `name` into the current branch, shown as `label`: a dialog asks
  // first. Not while another operation is halfway.
  const mergeItem = (name: string, label: string, target: string) => (
    <ContextMenuItem
      disabled={busy || stopped || head === null || target === head}
      title={stopped ? t('merge.halfwayFirst') : undefined}
      onClick={() => onAsk({ kind: 'merge', name, label, into })}
    >
      {t('merge.mergeMenu', { name: label, into })}
    </ContextMenuItem>
  )
  // Replaying the current branch on `name`, asked the same way.
  const rebaseItem = (name: string, label: string, target: string) => (
    <ContextMenuItem
      disabled={busy || stopped || head === null || target === head}
      title={stopped ? t('merge.halfwayFirst') : undefined}
      onClick={() => onAsk({ kind: 'rebase', name, label, into })}
    >
      {t('rebase.ontoMenu', { name: label, into })}
    </ContextMenuItem>
  )

  // Checking `name` out beside this worktree rather than in it.
  const worktreeItem = (name: string) => (
    <ContextMenuItem disabled={busy} onClick={() => void startOn(path, name)}>
      {t('worktrees.checkoutBeside', { name })}
    </ContextMenuItem>
  )

  switch (row.kind) {
    case 'section':
      if (row.section === 'branches') {
        return (
          <ContextMenuItem
            disabled={head === null}
            onClick={() =>
              onAsk({ kind: 'branch', from: 'HEAD', label: data.head.branch ?? short(head ?? ''), at: short(head ?? '') })
            }
          >
            {t('refs.newBranch')}
          </ContextMenuItem>
        )
      }
      if (row.section === 'tags') {
        return (
          <ContextMenuItem
            disabled={head === null}
            onClick={() => onAsk({ kind: 'tag', target: head ?? 'HEAD', at: short(head ?? '') })}
          >
            {t('refs.newTag')}
          </ContextMenuItem>
        )
      }
      if (row.section === 'worktrees') {
        return (
          <ContextMenuItem disabled={busy || head === null} onClick={() => onAsk({ kind: 'start' })}>
            {t('worktrees.startMenu')}
          </ContextMenuItem>
        )
      }
      if (row.section === 'submodules') {
        return (
          <ContextMenuItem disabled={busy} onClick={() => void bringSubmodules(path, [], onAsk)}>
            {t('worktrees.updateAll')}
          </ContextMenuItem>
        )
      }
      return (
        <>
          <ContextMenuItem disabled={busy || remotes.length === 0} onClick={() => void fetchFrom(path, { to: 'all' })}>
            {t('reach.fetchAll')}
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem onClick={() => onAsk({ kind: 'add-remote' })}>{t('remote.add')}</ContextMenuItem>
        </>
      )
    case 'remote':
      return (
        <>
          <ContextMenuItem disabled={busy} onClick={() => void fetchFrom(path, { to: 'named', name: row.remote })}>
            {t('remote.fetch', { name: row.remote })}
          </ContextMenuItem>
          <ContextMenuItem disabled={busy} onClick={() => void pruneRemote(path, row.remote)}>
            {t('remote.prune', { name: row.remote })}
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem disabled={busy} onClick={() => onAsk({ kind: 'edit-remote', remote: row.remote })}>
            {t('remote.edit')}
          </ContextMenuItem>
          <ContextMenuItem tone="danger" disabled={busy} onClick={() => onAsk({ kind: 'remove-remote', remote: row.remote })}>
            {t('remote.removeMenu')}
          </ContextMenuItem>
        </>
      )
    case 'branch': {
      const branch = data.refs.branches.find((each) => each.name === row.name)
      if (!branch) return null
      const at = short(branch.target)
      const tree = elsewhere(data, branch.name)
      return (
        <>
          <CheckOutItem path={path} sidebar={data} name={branch.name} disabled={busy || branch.head} />
          {tree === undefined && !branch.head && worktreeItem(branch.name)}
          <ContextMenuItem onClick={() => onAsk({ kind: 'branch', from: branch.name, label: branch.name, at })}>
            {t('refs.newBranchFrom', { name: branch.name })}
          </ContextMenuItem>
          <ContextMenuItem onClick={() => onAsk({ kind: 'tag', target: branch.target, at })}>
            {t('refs.newTagOn', { name: branch.name })}
          </ContextMenuItem>
          {!branch.head && (
            <>
              <ContextMenuSeparator />
              {mergeItem(`refs/heads/${branch.name}`, branch.name, branch.target)}
              {rebaseItem(`refs/heads/${branch.name}`, branch.name, branch.target)}
            </>
          )}
          <ContextMenuSeparator />
          <ContextMenuItem disabled={busy} onClick={() => onAsk({ kind: 'rename', branch: branch.name })}>
            {t('refs.renameMenu')}
          </ContextMenuItem>
          <ContextMenuItem
            disabled={busy || data.refs.remote_branches.length === 0}
            onClick={() => onAsk({ kind: 'follow', branch })}
          >
            {t('refs.followMenu')}
          </ContextMenuItem>
          {branch.upstream && (
            <ContextMenuItem disabled={busy} onClick={() => void unfollow(path, branch.name)}>
              {t('refs.unfollow', { upstream: branch.upstream.name })}
            </ContextMenuItem>
          )}
          <ContextMenuSeparator />
          <ContextMenuItem
            tone="danger"
            disabled={busy || branch.head || tree !== undefined}
            title={branch.head ? t('refs.deleteHead') : tree && t('worktrees.holds', { path: tree.path })}
            onClick={() => onAsk({ kind: 'delete-branch', branch })}
          >
            {t('refs.deleteMenu')}
          </ContextMenuItem>
        </>
      )
    }
    case 'remote-branch': {
      const branch = data.refs.remote_branches.find((each) => each.name === row.name)
      if (!branch) return null
      const local = row.name.slice(row.remote.length + 1)
      const existing = data.refs.branches.find((each) => each.name === local)
      return (
        <>
          {existing ? (
            <CheckOutItem path={path} sidebar={data} name={local} disabled={busy || existing.head} />
          ) : (
            <ContextMenuItem disabled={busy} onClick={() => void checkoutBranch(path, row.name)}>
              {t('refs.checkoutAs', { name: local })}
            </ContextMenuItem>
          )}
          {existing?.head !== true && elsewhere(data, local) === undefined && worktreeItem(local)}
          <ContextMenuItem
            onClick={() => onAsk({ kind: 'branch', from: row.name, label: row.name, at: short(branch.target), follows: local })}
          >
            {t('refs.newBranchFrom', { name: row.name })}
          </ContextMenuItem>
          <ContextMenuSeparator />
          {mergeItem(`refs/remotes/${row.name}`, row.name, branch.target)}
          {rebaseItem(`refs/remotes/${row.name}`, row.name, branch.target)}
          <ContextMenuSeparator />
          <ContextMenuItem
            tone="danger"
            disabled={busy}
            onClick={() => onAsk({ kind: 'delete-remote-branch', remote: row.remote, branch: local, target: branch.target })}
          >
            {t('refs.deleteThereMenu', { remote: row.remote })}
          </ContextMenuItem>
        </>
      )
    }
    case 'tag': {
      const tag = data.refs.tags.find((each) => each.name === row.name)
      if (!tag) return null
      const only = remotes.length === 1 ? remotes[0] : undefined
      return (
        <>
          <ContextMenuItem disabled={busy} onClick={() => void checkoutCommit(path, `refs/tags/${tag.name}`)}>
            {t('refs.checkoutTag', { name: tag.name })}
          </ContextMenuItem>
          <ContextMenuItem onClick={() => onAsk({ kind: 'branch', from: tag.name, label: tag.name, at: short(tag.target) })}>
            {t('refs.newBranchFrom', { name: tag.name })}
          </ContextMenuItem>
          {mergeItem(`refs/tags/${tag.name}`, tag.name, tag.target)}
          {rebaseItem(`refs/tags/${tag.name}`, tag.name, tag.target)}
          {remotes.length > 0 && <ContextMenuSeparator />}
          {only !== undefined ? (
            <ContextMenuItem disabled={busy} onClick={() => void pushTag(path, tag.name, { to: 'named', name: only.name })}>
              {t('refs.pushTag', { name: tag.name, remote: only.name })}
            </ContextMenuItem>
          ) : (
            remotes.length > 1 && (
              <>
                <ContextMenuItem disabled={busy} onClick={() => void pushTag(path, tag.name, { to: 'all' })}>
                  {t('refs.pushTagAll', { name: tag.name })}
                </ContextMenuItem>
                {remotes.map((remote) => (
                  <ContextMenuItem
                    key={remote.name}
                    disabled={busy}
                    onClick={() => void pushTag(path, tag.name, { to: 'named', name: remote.name })}
                  >
                    {t('refs.pushTag', { name: tag.name, remote: remote.name })}
                  </ContextMenuItem>
                ))}
              </>
            )
          )}
          <ContextMenuSeparator />
          <ContextMenuItem tone="danger" disabled={busy} onClick={() => onAsk({ kind: 'delete-tag', tag: tag.name })}>
            {t('refs.deleteMenu')}
          </ContextMenuItem>
        </>
      )
    }
    case 'worktree': {
      const tree = data.worktrees.find((each) => each.path === row.path)
      if (!tree) return null
      const why = fixed(tree)
      return (
        <>
          <ContextMenuItem disabled={tree.current || tree.missing} onClick={() => openInTab(tree.path)}>
            {t('worktrees.openTab')}
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem
            tone="danger"
            disabled={busy || why !== null}
            title={why === null ? undefined : t(`worktrees.fixed.${why}`)}
            onClick={() => onAsk({ kind: 'remove-worktree', worktree: tree })}
          >
            {t('worktrees.removeMenu')}
          </ContextMenuItem>
        </>
      )
    }
    case 'submodule': {
      const module = data.submodules.find((each) => each.path === row.path)
      if (!module) return null
      return (
        <>
          <ContextMenuItem disabled={module.checked_out === null} onClick={() => openInTab(`${path}/${module.path}`)}>
            {t('worktrees.openTab')}
          </ContextMenuItem>
          <ContextMenuItem disabled={busy || !behind(module)} onClick={() => void bringSubmodules(path, [module.path], onAsk)}>
            {t(module.checked_out === null ? 'worktrees.bringHere' : 'worktrees.bringTo', { at: short(module.recorded ?? '') })}
          </ContextMenuItem>
        </>
      )
    }
    case 'other':
      return null
  }
}

type Translate = ReturnType<typeof useTranslation>['t']

function sections(data: SidebarData, t: Translate): TreeNode[] {
  const byRemote = new Map<string, RemoteBranch[]>()
  for (const branch of data.refs.remote_branches) {
    const remote = branch.remote ?? branch.name.split('/')[0] ?? branch.name
    byRemote.set(remote, [...(byRemote.get(remote) ?? []), branch])
  }
  const remoteNames = remoteNamesOf(data)
  const tags = [...data.refs.tags].sort((a, b) => byVersionDescending(a.name, b.name))

  return [
    section(
      'branches',
      t('column.branches'),
      <GitBranch aria-hidden />,
      data.refs.branches.length,
      folders('b', nameTree(data.refs.branches, (b) => b.name), (branch) => branchLabel(branch, elsewhere(data, branch.name))),
    ),
    section(
      'remotes',
      t('column.remotes'),
      <Globe aria-hidden />,
      remoteNames.length,
      remoteNames.map((name) => {
        const remote = data.remotes.find((candidate) => candidate.name === name)
        const branches = byRemote.get(name) ?? []
        const tree = nameTree(branches, (branch) => branch.name.slice(name.length + 1))
        return {
          id: `r:${name}`,
          label: (
            <Labelled icon={<Globe aria-hidden />} title={remote?.url ?? undefined}>
              {name}
            </Labelled>
          ),
          children: folders(`r:${name}`, tree, (branch) => (
            <Labelled icon={<GitBranch aria-hidden />}>{branch.name.split('/').at(-1)}</Labelled>
          )),
          empty: branches.length === 0,
        }
      }),
    ),
    section(
      'tags',
      t('column.tags'),
      <TagIcon aria-hidden />,
      tags.length,
      tags.map((tag) => ({
        id: `t:${tag.name}`,
        label: <Labelled icon={<TagIcon aria-hidden />}>{tag.name}</Labelled>,
      })),
    ),
    section(
      'stashes',
      t('column.stashes'),
      <Archive aria-hidden />,
      data.stashes.length,
      data.stashes.map((stash) => ({
        id: `s:${stash.index}`,
        label: (
          <Labelled icon={<Archive aria-hidden />} title={`stash@{${String(stash.index)}}: ${stash.message}`}>
            {stash.message}
          </Labelled>
        ),
      })),
    ),
    section(
      'worktrees',
      t('column.worktrees'),
      <Layers aria-hidden />,
      listed(data).length,
      listed(data).map((tree) => ({ id: `w:${tree.path}`, label: worktreeLabel(tree, t) })),
    ),
    section(
      'submodules',
      t('column.submodules'),
      <Boxes aria-hidden />,
      data.submodules.length,
      data.submodules.map((module) => ({
        id: `m:${module.path}`,
        label: (
          <Labelled icon={<Box aria-hidden />} title={module.url ?? undefined}>
            {module.path}
            {module.checked_out === null ? (
              <span className="ml-1.5 text-2xs text-faint">{t('column.notCheckedOut')}</span>
            ) : module.checked_out !== module.recorded ? (
              <span className="ml-1.5 text-2xs text-warn">{t('column.moved')}</span>
            ) : null}
          </Labelled>
        ),
      })),
    ),
  ]
}

/** A top-level section: its name and how many it holds. */
function section(id: string, name: string, icon: ReactNode, total: number, children: TreeNode[]): TreeNode {
  return {
    id,
    label: (
      <Labelled icon={icon} className="font-medium">
        {name}
        <span className="ml-1.5 font-mono text-2xs font-normal text-faint">{total}</span>
      </Labelled>
    ),
    children,
    empty: children.length === 0,
  }
}

/** A tree of names as tree nodes: folders for the parts before a `/`, the
 * item drawn by `leaf` where there is one. */
function folders<T>(prefix: string, nodes: NameNode<T>[], leaf: (item: T) => ReactNode): TreeNode[] {
  return nodes.map((node) => {
    if (node.children.length === 0 && node.item !== undefined) {
      return { id: `${prefix}:${node.id}`, label: leaf(node.item) }
    }
    const children = folders(prefix, node.children, leaf)
    return {
      id: `${prefix}/${node.id}`,
      label: <Labelled icon={<Folder aria-hidden />}>{node.label}</Labelled>,
      children: node.item === undefined ? children : [{ id: `${prefix}:${node.id}`, label: leaf(node.item) }, ...children],
    }
  })
}

/** A worktree's row: the branch in it, and what sets it apart from the rest.
 * The one being looked at is drawn as the branch `HEAD` is on is. */
function worktreeLabel(tree: Worktree, t: Translate): ReactNode {
  const notes = [
    tree.main && t('column.main'),
    tree.branch === null && directory(tree.path),
    tree.locked !== null && t('column.locked'),
  ].filter((note) => note !== false)
  return (
    <Labelled
      icon={<FolderGit2 aria-hidden />}
      iconClassName={tree.current ? 'text-accent' : undefined}
      className={cn(tree.current && 'font-semibold')}
      title={tree.path}
    >
      {worktreeName(tree)}
      {notes.length > 0 && <span className="ml-1.5 text-2xs font-normal text-faint">{notes.join(' · ')}</span>}
      {tree.missing && <span className="ml-1.5 text-2xs font-normal text-warn">{t('column.missing')}</span>}
    </Labelled>
  )
}

/** A branch's row. One checked out in another worktree, `tree`, carries its
 * mark: git checks it out nowhere else. */
function branchLabel(branch: Branch, tree: Worktree | undefined): ReactNode {
  const last = branch.name.split('/').at(-1) ?? branch.name
  const sync = branch.upstream ? aheadBehind(branch.upstream) : undefined
  return (
    <Labelled
      icon={<GitBranch aria-hidden />}
      iconClassName={branch.head ? 'text-accent' : undefined}
      className={cn(branch.head && 'font-semibold')}
      title={branch.upstream ? `${branch.name} → ${branch.upstream.name}` : branch.name}
    >
      {last}
      {sync === null ? (
        <Gone />
      ) : sync && (sync.ahead > 0 || sync.behind > 0) ? (
        <span className="ml-1.5 font-mono text-2xs font-normal text-dim">
          {sync.ahead > 0 && `↑${String(sync.ahead)}`}
          {sync.ahead > 0 && sync.behind > 0 && ' '}
          {sync.behind > 0 && `↓${String(sync.behind)}`}
        </span>
      ) : null}
      {tree && <InWorktree path={tree.path} />}
    </Labelled>
  )
}

function InWorktree({ path }: { path: string }) {
  const { t } = useTranslation()
  return (
    <FolderGit2
      role="img"
      aria-label={t('worktrees.holds', { path })}
      className="ml-1.5 inline size-3 align-[-0.125em] text-faint"
    />
  )
}

function Gone() {
  const { t } = useTranslation()
  return <span className="ml-1.5 text-2xs font-normal text-faint">{t('column.gone')}</span>
}

/** A row's words after its icon. The icon is dim unless `iconClassName`
 * says otherwise - the branch HEAD is on takes the accent. */
function Labelled({
  icon,
  children,
  className,
  iconClassName,
  title,
}: {
  icon: ReactNode
  children: ReactNode
  className?: string
  iconClassName?: string
  title?: string
}) {
  return (
    <span className={cn('flex min-w-0 items-center gap-1.5', className)} title={title}>
      <span className={cn('flex shrink-0 [&>svg]:size-3.5', iconClassName ?? 'text-dim')}>{icon}</span>
      <span className="truncate">{children}</span>
    </span>
  )
}
