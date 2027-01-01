import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Cloud, FileClock, FileDiff, FilePen, FolderGit2, GitBranch, GitCommitHorizontal, Tag as TagIcon } from 'lucide-react'
import { useCommands } from '@/components/ui/commands'
import { api, failure } from '@/lib/api'
import { detailsIfRead } from '@/lib/details'
import { openFile, type Pane } from '@/lib/file-view'
import type { GraphRow } from '@/lib/generated/GraphRow'
import type { Sidebar } from '@/lib/generated/Sidebar'
import type { Worktree } from '@/lib/generated/Worktree'
import { findCommits } from '@/lib/graph'
import { bound } from '@/lib/keys'
import { short } from '@/lib/names'
import { matching, MOST, openPalette, useSources, type Entry, type Prompt } from '@/lib/palette'
import { checkoutBranch, useReach } from '@/lib/remote'
import { useHalfway } from '@/lib/repos'
import { openInTab } from '@/lib/tabs'
import { useWorkingCopy, type Area } from '@/lib/working'
import { directory, elsewhere, fixed, worktreeName } from '@/lib/worktrees'
import { showCommitFile } from './Details'
import { RefDialogs, type Asking } from './Refs'
import { bringSubmodules } from './Worktrees'
import { showChange } from './WorkingCopy'

/** The lists of the working copy in the order the window draws them. */
const AREAS: readonly Area[] = ['conflicted', 'staged', 'unstaged', 'untracked']

export interface RepoCommandsProps {
  path: string
  sidebar: Sidebar | null
  /** The commit chosen in the history, when the history is on show. */
  chosen: string | null
  /** Shows a commit in the history, chosen. */
  onJump: (commit: string) => void
  /** Shows the working copy. */
  onChanges: () => void
  /** Shows the chosen commit's details, when they were hidden. */
  onDetails: () => void
}

/**
 * What the keyboard and the palette can do to the branches of the repository
 * in front - check one out, make one, rename the current one, merge or rebase
 * onto one, delete one, put a tag on a commit - to its worktrees - begin work
 * in one, open one, remove one - and submodules; and what the palette finds in
 * it besides the commands: its branches and tags, the commits its history
 * search finds, the files that changed. A command that needs a branch opens
 * the palette on the question; the answer opens the same dialog the left
 * column's menu does.
 */
export function RepoCommands({ path, sidebar, chosen, onJump, onChanges, onDetails }: RepoCommandsProps) {
  const { t } = useTranslation()
  const [asking, setAsking] = useState<Asking | null>(null)
  const busy = useReach(path).run !== null
  const halfway = useHalfway(path)
  const stopped = halfway.state === 'read' && halfway.value !== null
  const copy = useWorkingCopy(path)

  const refs = sidebar?.refs
  const head = sidebar?.head
  const current = head?.branch ?? null
  const into = current ?? 'HEAD'
  // Where a new branch or tag starts: the commit chosen in the history, or
  // the one HEAD is on.
  const at = chosen ?? head?.commit ?? null

  /** A ref as a row of a question: the branch, remote branch or tag. */
  const refEntries = (
    wanted: { local?: boolean; remote?: boolean; tags?: boolean; current?: boolean; offHead?: boolean },
    act: (name: string, label: string, target: string) => void,
  ) => {
    if (!refs) return []
    const rows: Entry[] = []
    // What lands where HEAD already is has nothing to merge or replay.
    const skip = (target: string) => wanted.offHead === true && target === head?.commit
    if (wanted.local !== false) {
      for (const branch of refs.branches) {
        if ((branch.head && wanted.current !== true) || skip(branch.target)) continue
        rows.push({
          id: `branch:${branch.name}`,
          label: branch.name,
          hint: branch.head ? t('palette.current') : short(branch.target),
          icon: <GitBranch />,
          run: () => act(`refs/heads/${branch.name}`, branch.name, branch.target),
        })
      }
    }
    if (wanted.remote === true) {
      for (const branch of refs.remote_branches) {
        if (skip(branch.target)) continue
        rows.push({
          id: `remote:${branch.name}`,
          label: branch.name,
          hint: short(branch.target),
          icon: <Cloud />,
          run: () => act(`refs/remotes/${branch.name}`, branch.name, branch.target),
        })
      }
    }
    if (wanted.tags === true) {
      for (const tag of refs.tags) {
        if (skip(tag.target)) continue
        rows.push({
          id: `tag:${tag.name}`,
          label: tag.name,
          hint: short(tag.target),
          icon: <TagIcon />,
          run: () => act(`refs/tags/${tag.name}`, tag.name, tag.target),
        })
      }
    }
    return rows
  }

  const trees = sidebar?.worktrees ?? []
  const others = trees.filter((tree) => !tree.current && !tree.missing)
  const removable = trees.filter((tree) => fixed(tree) === null)
  const treeEntries = (from: Worktree[], act: (tree: Worktree) => void) =>
    from.map(
      (tree): Entry => ({
        id: `worktree:${tree.path}`,
        label: worktreeName(tree),
        hint: directory(tree.path),
        icon: <FolderGit2 />,
        run: () => act(tree),
      }),
    )

  const ask = (prompt: Omit<Prompt, 'empty'>) => openPalette({ ...prompt, empty: t('palette.noRefs') })

  /** Asks which file, among the ones git tracks, and opens its history or
   * its blame. */
  const pickFile = (pane: Pane) => {
    const id = pane === 'blame' ? 'blame-file' : 'file-history'
    api.trackedFiles(path).then(
      (files) =>
        openPalette({
          id,
          placeholder: t('file.pickFile'),
          empty: t('file.noFiles'),
          // A path in conflict is in the index once for each side.
          entries: [...new Set(files)].map(
            (file): Entry => ({
              id: `tracked:${file}`,
              label: file,
              icon: <FileClock />,
              run: () => openFile(path, { root: 'HEAD', path: file, chosen: null, line: null }, pane),
            }),
          ),
        }),
      (cause: unknown) => openPalette({ id, placeholder: t('file.pickFile'), empty: failure(cause), entries: [] }),
    )
  }

  useCommands([
    {
      ...bound(t, 'checkout'),
      run: () =>
        ask({
          id: 'checkout',
          placeholder: t('palette.checkout'),
          // A remote branch is checked out as the local branch that follows
          // it; one in another worktree is gone to there.
          entries: refEntries({ remote: true }, (_, name) => {
            const tree = sidebar === null ? undefined : elsewhere(sidebar, name)
            if (tree === undefined) void checkoutBranch(path, name)
            else openInTab(tree.path)
          }),
        }),
      enabled: refs !== undefined && !busy,
      whileTyping: true,
    },
    {
      ...bound(t, 'new-branch'),
      run: () => {
        if (at !== null) setAsking({ kind: 'branch', from: at, label: short(at), at: short(at) })
      },
      enabled: at !== null,
      whileTyping: true,
    },
    {
      ...bound(t, 'rename-branch', current === null ? undefined : t('keys.renameNamed', { name: current })),
      run: () => {
        if (current !== null) setAsking({ kind: 'rename', branch: current })
      },
      enabled: current !== null && !busy,
    },
    {
      ...bound(t, 'merge', t('keys.mergeInto', { into })),
      run: () =>
        ask({
          id: 'merge',
          placeholder: t('palette.mergeInto', { into }),
          entries: refEntries({ remote: true, tags: true, offHead: true }, (name, label) => setAsking({ kind: 'merge', name, label, into })),
        }),
      enabled: refs !== undefined && !busy && !stopped,
    },
    {
      ...bound(t, 'rebase', t('keys.rebaseOnto', { into })),
      run: () =>
        ask({
          id: 'rebase',
          placeholder: t('palette.rebaseOnto', { into }),
          entries: refEntries({ remote: true, tags: true, offHead: true }, (name, label) => setAsking({ kind: 'rebase', name, label, into })),
        }),
      enabled: refs !== undefined && !busy && !stopped,
    },
    {
      ...bound(t, 'delete-branch'),
      run: () =>
        ask({
          id: 'delete-branch',
          placeholder: t('palette.deleteBranch'),
          entries: refEntries({ remote: true }, (full, name, target) => {
            const there = refs?.remote_branches.find((each) => `refs/remotes/${each.name}` === full)?.remote
            const branch = refs?.branches.find((each) => `refs/heads/${each.name}` === full)
            if (branch) setAsking({ kind: 'delete-branch', branch })
            else if (there) setAsking({ kind: 'delete-remote-branch', remote: there, branch: name.slice(there.length + 1), target })
          }),
        }),
      enabled: refs !== undefined && !busy,
    },
    { ...bound(t, 'file-history'), run: () => pickFile('change'), enabled: head?.commit != null },
    { ...bound(t, 'blame-file'), run: () => pickFile('blame'), enabled: head?.commit != null },
    { ...bound(t, 'start'), run: () => setAsking({ kind: 'start' }), enabled: head?.commit != null && !busy, whileTyping: true },
    {
      ...bound(t, 'open-worktree'),
      run: () =>
        openPalette({
          id: 'open-worktree',
          placeholder: t('palette.openWorktree'),
          empty: t('palette.noWorktrees'),
          entries: treeEntries(others, (tree) => openInTab(tree.path)),
        }),
      enabled: others.length > 0,
    },
    {
      ...bound(t, 'remove-worktree'),
      run: () =>
        openPalette({
          id: 'remove-worktree',
          placeholder: t('palette.removeWorktree'),
          empty: t('palette.noWorktrees'),
          entries: treeEntries(removable, (tree) => setAsking({ kind: 'remove-worktree', worktree: tree })),
        }),
      enabled: removable.length > 0 && !busy,
    },
    {
      ...bound(t, 'update-submodules'),
      run: () => void bringSubmodules(path, [], setAsking),
      enabled: (sidebar?.submodules.length ?? 0) > 0 && !busy,
    },
    {
      ...bound(t, 'new-tag'),
      run: () => {
        if (at !== null) setAsking({ kind: 'tag', target: at, at: short(at) })
      },
      enabled: at !== null,
      whileTyping: true,
    },
  ])

  const commitEntry = (row: GraphRow): Entry => ({
    id: `commit:${row.commit.id}`,
    label: row.commit.subject,
    hint: `${short(row.commit.id)} · ${row.commit.author.name}`,
    icon: <GitCommitHorizontal />,
    run: () => onJump(row.commit.id),
  })

  useSources([
    {
      id: 'refs',
      label: t('palette.refs'),
      // Unasked, the local branches; asked, the remote ones and the tags too.
      find: (query) =>
        matching(
          query,
          refEntries({ current: true, remote: query !== '', tags: query !== '' }, (_, __, target) => onJump(target)),
        ),
    },
    {
      id: 'changed',
      label: t('palette.changed'),
      find: (query) => {
        if (copy.state !== 'read') return []
        const rows: Entry[] = []
        for (const area of AREAS) {
          for (const file of copy.status[area]) {
            rows.push({
              id: `file:${area}:${file.path}`,
              label: file.path,
              hint: t(`palette.area.${area}`),
              icon: <FilePen />,
              run: () => {
                showChange(path, { area, path: file.path })
                onChanges()
              },
            })
          }
        }
        return matching(query, rows)
      },
    },
    {
      id: 'commit-files',
      label: chosen === null ? t('palette.commitFiles') : t('palette.filesOf', { commit: short(chosen) }),
      find: (query) => {
        const read = chosen === null ? undefined : detailsIfRead(path, chosen)
        if (chosen === null || read === undefined || query === '') return []
        const rows = read.changes.files.map(
          (file): Entry => ({
            id: `file:${chosen}:${file.path}`,
            label: file.path,
            hint: short(chosen),
            icon: <FileDiff />,
            run: () => {
              onDetails()
              showCommitFile(path, chosen, file.path)
              onJump(chosen)
            },
          }),
        )
        return matching(query, rows)
      },
    },
    {
      id: 'commits',
      label: t('palette.commits'),
      search: (query, found) => findCommits(path, query, MOST, (rows, done) => found(rows.map(commitEntry), done)),
    },
  ])

  return sidebar ? <RefDialogs path={path} sidebar={sidebar} asking={asking} onAsk={setAsking} onDone={() => setAsking(null)} /> : null
}
