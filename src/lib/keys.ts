import type { TFunction } from 'i18next'

/*
 * The keys of the window, in one table.
 *
 * Every command the window answers to is a row here: which heading it is
 * listed under, the keys it answers to, and where the focus has to be for it
 * to answer. The component that does the work declares the command with dowel's
 * `useCommands` and takes its keys from this table, so the listener that
 * answers a key, the palette row that hints at it and the sheet that lists it
 * (`?`) read one row and cannot disagree. The keyboard guide in the docs is
 * held to the same rows by a test (`keys.test.ts`): a key changed here and not
 * there fails the build.
 *
 * The keys follow Fork where Fork has one for the same thing - Ctrl+P for the
 * palette, Ctrl+B to check a branch out, Ctrl+0 for HEAD, Ctrl+Alt+Enter to
 * commit and push - and the browser for the tabs, where Fork has its own
 * Ctrl+1 and the window had the browser's first, and for going back and
 * forward between the places a file's view jumped to. Fork's Ctrl+1 goes to the
 * commit's subject; here that is Ctrl+G, as in GitHub Desktop. `Mod` is Ctrl,
 * and Command on a Mac; `Ctrl+Tab` is the control key on both.
 */

/** Where the focus has to be for a command to answer: anywhere in the window,
 * or inside one part of it - which then outranks the window there. */
export type Place = 'window' | 'graph' | 'changes' | 'diff' | 'file'

/** The headings the sheet and the palette list commands under, in order. */
export const GROUPS = ['window', 'tabs', 'views', 'history', 'file', 'remote', 'branches', 'worktrees', 'changes', 'diff'] as const
export type Group = (typeof GROUPS)[number]

interface Row {
  group: Group
  /** Alternatives, each in dowel's notation (`shortcut.tsx`). None for a
   * command that is only run from the palette. */
  keys: readonly string[]
  place: Place
}

// The keys stay the literal list they are written as, so a row with one key
// hands that key on as a string, not as a list that might be empty.
const row = <const K extends readonly string[] = readonly []>(group: Group, keys?: K, place: Place = 'window') =>
  ({ group, keys: keys ?? ([] as unknown as K), place }) satisfies Row

export const KEYS = {
  palette: row('window', ['Mod+K', 'Mod+P']),
  shortcuts: row('window', ['?']),
  terminal: row('window', ['Mod+Alt+C']),
  folder: row('window', ['Mod+Alt+O']),
  'zoom-in': row('window', ['Mod+=', 'Mod++']),
  'zoom-out': row('window', ['Mod+-']),
  'zoom-actual': row('window'),
  updates: row('window'),

  open: row('tabs', ['Mod+O']),
  reopen: row('tabs', ['Mod+Shift+T']),
  close: row('tabs', ['Mod+W']),
  'next-tab': row('tabs', ['Ctrl+Tab']),
  'previous-tab': row('tabs', ['Ctrl+Shift+Tab']),
  'tab-1': row('tabs', ['Mod+1']),
  'tab-2': row('tabs', ['Mod+2']),
  'tab-3': row('tabs', ['Mod+3']),
  'tab-4': row('tabs', ['Mod+4']),
  'tab-5': row('tabs', ['Mod+5']),
  'tab-6': row('tabs', ['Mod+6']),
  'tab-7': row('tabs', ['Mod+7']),
  'tab-8': row('tabs', ['Mod+8']),
  'last-tab': row('tabs', ['Mod+9']),

  changes: row('views', ['Mod+L']),
  history: row('views', ['Mod+H']),
  release: row('views', ['Mod+R']),
  details: row('views', ['Mod+Shift+D']),
  console: row('views', ['Mod+J']),
  refresh: row('views', ['F5']),

  search: row('history', ['Mod+F']),
  head: row('history', ['Mod+0']),
  'copy-id': row('history', ['Mod+C'], 'graph'),
  'copy-commit': row('history', ['Mod+Shift+C'], 'graph'),

  'file-history': row('file'),
  'blame-file': row('file'),
  'file-back': row('file', ['Alt+ArrowLeft'], 'file'),
  'file-forward': row('file', ['Alt+ArrowRight'], 'file'),
  'blame-change': row('file', ['Alt+Enter'], 'file'),
  'blame-before': row('file', ['Alt+ArrowDown'], 'file'),

  fetch: row('remote', ['Mod+Shift+F']),
  pull: row('remote', ['Mod+Shift+L']),
  push: row('remote', ['Mod+Shift+P']),

  checkout: row('branches', ['Mod+B']),
  'new-branch': row('branches', ['Mod+Shift+B']),
  'rename-branch': row('branches', ['F2']),
  merge: row('branches'),
  rebase: row('branches'),
  'delete-branch': row('branches'),
  'new-tag': row('branches', ['Mod+Shift+G']),

  start: row('worktrees', ['Mod+Shift+N']),
  'open-worktree': row('worktrees'),
  'remove-worktree': row('worktrees'),
  'update-submodules': row('worktrees'),

  stash: row('changes', ['Mod+Shift+S']),
  'stage-all': row('changes'),
  'unstage-all': row('changes'),
  subject: row('changes', ['Mod+G']),
  commit: row('changes', ['Mod+Enter'], 'changes'),
  'commit-push': row('changes', ['Mod+Alt+Enter'], 'changes'),

  'line-down': row('diff', ['ArrowDown'], 'diff'),
  'line-up': row('diff', ['ArrowUp'], 'diff'),
  'extend-down': row('diff', ['Shift+ArrowDown'], 'diff'),
  'extend-up': row('diff', ['Shift+ArrowUp'], 'diff'),
  'hunk-down': row('diff', ['Mod+ArrowDown'], 'diff'),
  'hunk-up': row('diff', ['Mod+ArrowUp'], 'diff'),
  pick: row('diff', ['Space'], 'diff'),
  'move-lines': row('diff', ['Enter'], 'diff'),
  'absorb-lines': row('diff', ['A'], 'diff'),
  'discard-lines': row('diff', ['Delete'], 'diff'),
  'let-go': row('diff', ['Escape'], 'diff'),
} as const satisfies Record<string, Row>

export type CommandId = keyof typeof KEYS

/** The tabs reached by a digit, in order: the first eight, then the last. */
export const TAB_COMMANDS = ['tab-1', 'tab-2', 'tab-3', 'tab-4', 'tab-5', 'tab-6', 'tab-7', 'tab-8', 'last-tab'] as const

/**
 * A command's row as dowel declares it: its id, its words, its heading and its
 * keys. The component adds what it does, and whether it can now.
 *
 * `label` replaces the table's words for a command that names what it acts on
 * - "Merge a branch into main" - and is still found by them in the palette.
 */
export function bound(t: TFunction, id: CommandId, label?: string): { id: string; label: string; group: string; keys: readonly string[] } {
  const entry: Row = KEYS[id]
  return { id, label: label ?? t(`keys.${id}`), group: t(`keys.group.${entry.group}`), keys: entry.keys }
}
