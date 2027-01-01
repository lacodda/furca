import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { ArrowLeft, ArrowRight, FileClock, X } from 'lucide-react'
import { cn } from 'dowel-ui'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { useCommands } from '@/components/ui/commands'
import { EmptyState } from '@/components/ui/empty-state'
import { ErrorBoundary } from '@/components/ui/error-boundary'
import { formatRelative } from '@/components/ui/relative-time'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Segment, SegmentedControl } from '@/components/ui/segmented-control'
import { ariaKeyShortcuts } from '@/components/ui/shortcut'
import { Spinner } from '@/components/ui/spinner'
import { Splitter, SplitterHandle, SplitterPane } from '@/components/ui/splitter'
import { windowFor } from '@/components/ui/virtual-list'
import { useBlame, useFileLog } from '@/lib/details'
import {
  backToHead,
  beforeChange,
  chosenIn,
  closeFile,
  current,
  goTo,
  missing,
  replace,
  setPane,
  step,
  toChange,
  useFileView,
  wantBlameFocus,
  type Heat,
  type Origin,
  type Pane,
  type Position,
} from '@/lib/file-view'
import type { Blame } from '@/lib/generated/Blame'
import type { FileLog } from '@/lib/generated/FileLog'
import type { FileRevision } from '@/lib/generated/FileRevision'
import type { Layout } from '@/lib/generated/Layout'
import { bound, KEYS } from '@/lib/keys'
import { short } from '@/lib/names'
import { DiffPane } from './DiffPane'
import { lazyModule } from './lazy'
import { GRAB_ON_THE_LIST } from './splitters'
import { useScrollBox } from './useScrollBox'

/** The blame's drawing, fetched with CodeMirror when the first blame is
 * opened. */
const blameCode = lazyModule(() => import('./BlameCode'))
const useBlameCode = blameCode.useModule

/** How many revisions are read at first, and how many more each time the
 * reader asks for more. */
const PAGE = 200

/** How tall a revision's row is: its subject over who made it and when. */
const ROW_HEIGHT = 44

const STATUS = { added: 'A', deleted: 'D', modified: 'M', renamed: 'R', copied: 'C' } as const
const STATUS_TONE = {
  added: 'text-good',
  deleted: 'text-bad',
  modified: 'text-warn',
  renamed: 'text-info',
  copied: 'text-info',
} as const

export interface FileViewProps {
  path: string
  layout: Layout
  onLayout: (layout: Layout) => void
  /** The commit `HEAD` is on, which a history read from `HEAD` is kept by. */
  head: string | null
  /** Shows a commit in the history, chosen. */
  onJump: (commit: string) => void
}

/**
 * One file of the repository, as Fork's file history shows it: down the left
 * the commits that changed it, newest first and through its renames, and on
 * the right the chosen one's change of it or its blame - each line beside the
 * commit that last changed it, heated by how long ago. From a line the view
 * jumps to the change that made it, or to the file before that change; Back
 * and Forward go between the places it jumped to.
 */
export function FileView({ path, layout, onLayout, head, onJump }: FileViewProps) {
  const { t } = useTranslation()
  const state = useFileView(path)
  const host = useRef<HTMLDivElement>(null)
  const position = state === null ? null : current(state)
  const canBack = state !== null && state.at > 0
  const canForward = state !== null && state.at < state.stack.length - 1

  // How far back the history is read, for the position on show.
  const place = position === null ? '' : `${position.root}\n${position.path}`
  const [reach, setReach] = useState({ place, limit: PAGE })
  const limit = reach.place === place ? reach.limit : PAGE
  const log = useFileLog(path, position?.root ?? null, position?.path ?? '', limit, head)
  const read = log?.read.state === 'read' ? log.read.value : null

  // A commit the history from HEAD does not have - one of another branch,
  // opened from its details - is shown in its own history instead.
  useEffect(() => {
    if (read === null || position === null || !missing(read, position) || log?.stale === true) return
    replace(path, (here) => ({ root: here.otherwise ?? here.root, path: here.path, chosen: here.chosen, line: here.line }))
  }, [path, read, position, log?.stale])

  // The view takes the focus as it opens, and hands it on to the list once the
  // history is read: the arrows go down it from the first press.
  useEffect(() => {
    if (read === null || document.activeElement !== host.current) return
    host.current?.querySelector<HTMLElement>('[role=listbox]')?.focus({ preventScroll: true })
  }, [read])

  /** Back or Forward, keeping the keys in the blame when they were there. */
  const move = (by: number) => {
    if (document.activeElement?.closest('.furca-blame') != null) wantBlameFocus()
    step(path, by)
  }
  useCommands([
    { ...bound(t, 'file-back'), run: () => move(-1), enabled: canBack, within: host, whileTyping: true },
    { ...bound(t, 'file-forward'), run: () => move(1), enabled: canForward, within: host, whileTyping: true },
  ])

  if (state === null || position === null) return null
  const pane = state.pane
  const chosenAt = read === null ? -1 : chosenIn(read, position)
  const revision = read === null || chosenAt === -1 ? null : (read.commits[chosenAt] ?? null)
  const fromHead = position.root === 'HEAD'

  let body
  if (log === null || log.read.state === 'reading') {
    body = (
      <div className="flex h-full items-center justify-center">
        <Spinner label={t('file.reading')} />
      </div>
    )
  } else if (log.read.state === 'failed') {
    body = (
      <div className="p-3">
        <Alert tone="bad" title={t('file.failed')}>
          {log.read.reason}
        </Alert>
      </div>
    )
  } else if (log.read.value.commits.length === 0) {
    body = (
      <EmptyState
        plain
        title={t('file.noHistory')}
        body={fromHead ? t('file.noHistoryHead', { path: position.path }) : t('file.noHistoryAt', { path: position.path, at: rootWords(position.root) })}
        className="h-full"
      />
    )
  } else {
    const history = log.read.value
    body = (
      <Splitter
        orientation="horizontal"
        defaultSizes={layout.files}
        onSizesChange={(sizes) => onLayout({ ...layout, files: sizes })}
        className={cn('min-h-0 flex-1', log.stale && 'opacity-60')}
      >
        <SplitterPane min={15} max={60}>
          <Revisions
            log={history}
            path={position.path}
            chosen={chosenAt}
            onChoose={(at) => {
              const id = history.commits[at]?.commit.id
              if (id !== undefined) replace(path, (here) => ({ ...here, chosen: id, line: null }))
            }}
            onMore={() => setReach({ place, limit: limit + PAGE })}
          />
        </SplitterPane>
        <SplitterHandle label={t('details.resizeFiles')} className={GRAB_ON_THE_LIST} />
        <SplitterPane min={30}>
          {revision !== null && (
            <Chosen
              repo={path}
              log={history}
              position={position}
              revision={revision}
              pane={pane}
              layout={layout}
              onLayout={onLayout}
              onJump={onJump}
            />
          )}
        </SplitterPane>
      </Splitter>
    )
  }

  return (
    <div
      ref={host}
      className="flex h-full min-h-0 flex-col outline-none"
      aria-label={t('file.label', { path: position.path })}
      role="region"
      data-view="file"
      tabIndex={-1}
      data-reads-changes
    >
      <header className="flex h-9 shrink-0 items-center gap-1.5 border-b border-line bg-raise px-2 text-xs">
        <Button
          variant="icon"
          size="icon-xs"
          disabled={!canBack}
          aria-label={t('file.back')}
          title={t('file.back')}
          aria-keyshortcuts={ariaKeyShortcuts(KEYS['file-back'].keys)}
          onClick={() => move(-1)}
        >
          <ArrowLeft aria-hidden />
        </Button>
        <Button
          variant="icon"
          size="icon-xs"
          disabled={!canForward}
          aria-label={t('file.forward')}
          title={t('file.forward')}
          aria-keyshortcuts={ariaKeyShortcuts(KEYS['file-forward'].keys)}
          onClick={() => move(1)}
        >
          <ArrowRight aria-hidden />
        </Button>
        <FileClock aria-hidden className="ml-1 size-3.5 shrink-0 text-dim" />
        <span className="min-w-0 truncate font-mono" title={position.path}>
          {position.path}
        </span>
        {!fromHead && (
          <span className="flex shrink-0 items-center gap-1.5 text-dim">
            <span className="font-mono">{t('file.upTo', { at: rootWords(position.root) })}</span>
            <Button
              variant="link"
              onClick={() => goTo(path, backToHead(state, revision?.commit.id ?? null))}
            >
              {t('file.fromHead')}
            </Button>
          </span>
        )}
        {read !== null && (
          <span className="shrink-0 text-faint">
            {read.truncated ? `${t('file.commits', { count: read.commits.length })}+` : t('file.commits', { count: read.commits.length })}
          </span>
        )}
        <span className="ml-auto" />
        {pane === 'blame' && <HeatLegend />}
        <SegmentedControl value={pane} onValueChange={(value) => setPane(path, value as Pane)} aria-label={t('file.panes')} className="shrink-0">
          <Segment value="change">{t('file.change')}</Segment>
          <Segment value="blame">{t('file.blame')}</Segment>
        </SegmentedControl>
        <Button variant="icon" size="icon-xs" aria-label={t('file.close')} title={t('file.close')} onClick={() => closeFile(path)}>
          <X aria-hidden />
        </Button>
      </header>
      <div className="flex min-h-0 flex-1 flex-col">{body}</div>
    </div>
  )
}

/** A root as the header says it: a short id, and `^` for the commit before. */
function rootWords(root: string): string {
  const before = root.endsWith('^')
  const id = before ? root.slice(0, -1) : root
  return /^[0-9a-f]{40}$/.test(id) ? `${short(id)}${before ? '^' : ''}` : root
}

/** The five steps of heat, newest first, with what each means. */
function HeatLegend() {
  const { t } = useTranslation()
  const steps: Heat[] = [5, 4, 3, 2, 1]
  const words = steps.map((heat) => t(`file.heats.${String(heat)}`))
  return (
    <span className="mr-2 flex shrink-0 items-center gap-1 text-2xs text-faint" role="img" aria-label={`${t('file.heat')}: ${words.join(', ')}`} title={t('file.heat')}>
      <span aria-hidden>{t('file.newer')}</span>
      {steps.map((heat, index) => (
        <span key={heat} aria-hidden title={words[index]} className="h-2.5 w-3 rounded-xs" style={{ backgroundColor: `var(--heat-${String(heat)})` }} />
      ))}
      <span aria-hidden>{t('file.older')}</span>
    </span>
  )
}

/**
 * The commits that changed the file, newest first: one tab stop, the arrows
 * choose, and only a screenful of rows is in the DOM however long the history.
 */
function Revisions({
  log,
  path,
  chosen,
  onChoose,
  onMore,
}: {
  log: FileLog
  path: string
  chosen: number
  onChoose: (at: number) => void
  onMore: () => void
}) {
  const { t, i18n } = useTranslation()
  const base = useId()
  const { viewport, scrollTop, viewportHeight, scrollTo } = useScrollBox()
  const count = log.commits.length
  // Every row measured from one moment: the list does not update itself.
  const [now] = useState(() => Date.now())

  const reveal = (index: number) => {
    const element = viewport.current
    if (element === null) return
    const top = index * ROW_HEIGHT
    const bottom = top + ROW_HEIGHT
    if (top < element.scrollTop) scrollTo(top)
    else if (bottom > element.scrollTop + element.clientHeight) scrollTo(bottom - element.clientHeight)
  }

  // The chosen row is brought into view when it changes from outside: a jump
  // to a change down the history.
  const shown = useRef(-1)
  useLayoutEffect(() => {
    if (chosen === shown.current || viewportHeight === 0) return
    shown.current = chosen
    if (chosen >= 0) reveal(chosen)
  })

  const onKeyDown = (event: KeyboardEvent) => {
    // Answered already: Ctrl and an arrow go through the change beside it.
    if (event.defaultPrevented) return
    const page = Math.max(1, Math.floor(viewportHeight / ROW_HEIGHT) - 1)
    const next =
      event.key === 'ArrowDown'
        ? chosen + 1
        : event.key === 'ArrowUp'
          ? chosen - 1
          : event.key === 'Home'
            ? 0
            : event.key === 'End'
              ? count - 1
              : event.key === 'PageDown'
                ? chosen + page
                : event.key === 'PageUp'
                  ? chosen - page
                  : null
    if (next === null) return
    event.preventDefault()
    const at = Math.min(Math.max(next, 0), count - 1)
    if (at !== chosen) onChoose(at)
    reveal(at)
  }

  const { start, end } = windowFor({ count, rowHeight: ROW_HEIGHT, viewportHeight, scrollTop })
  const drawn: number[] = []
  for (let index = start; index < end; index += 1) drawn.push(index)
  if (chosen >= 0 && (chosen < start || chosen >= end)) drawn.push(chosen)

  return (
    <ScrollArea label={t('file.revisions', { path })} orientation="vertical" className="h-full" viewportRef={viewport}>
      <div
        role="listbox"
        aria-label={t('file.revisions', { path })}
        tabIndex={0}
        onKeyDown={onKeyDown}
        aria-activedescendant={chosen === -1 ? undefined : `${base}-${String(chosen)}`}
        className="text-xs focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent"
      >
        <div className="relative" style={{ height: count * ROW_HEIGHT }}>
          {drawn.map((index) => {
            const revision = log.commits[index]
            if (revision === undefined) return null
            return (
              <RevisionRow
                key={revision.commit.id}
                id={`${base}-${String(index)}`}
                revision={revision}
                path={path}
                selected={index === chosen}
                top={index * ROW_HEIGHT}
                when={formatRelative(revision.commit.author.seconds * 1000, i18n.language, now, { style: 'short' })}
                onChoose={() => onChoose(index)}
              />
            )
          })}
        </div>
      </div>
      {log.truncated && (
        <div className="flex justify-center border-t border-line p-2">
          <Button size="xs" variant="ghost" onClick={onMore}>
            {t('file.more')}
          </Button>
        </div>
      )}
    </ScrollArea>
  )
}

function RevisionRow({
  id,
  revision,
  path,
  selected,
  top,
  when,
  onChoose,
}: {
  id: string
  revision: FileRevision
  path: string
  selected: boolean
  top: number
  when: string
  onChoose: () => void
}) {
  const { t } = useTranslation()
  const { commit, change } = revision
  const elsewhere = change.path !== path ? change.path : null
  return (
    <div
      id={id}
      role="option"
      aria-selected={selected}
      onClick={onChoose}
      className={cn(
        'absolute inset-x-0 flex cursor-pointer flex-col justify-center gap-0.5 px-2.5',
        selected ? 'bg-accent-soft text-text' : 'hover:bg-soft',
      )}
      style={{ top, height: ROW_HEIGHT }}
    >
      <span className="flex min-w-0 items-center gap-1.5">
        <span className={cn('w-3 shrink-0 text-center font-mono text-2xs font-semibold', STATUS_TONE[change.status])} aria-label={t(`details.status.${change.status}`)}>
          {STATUS[change.status]}
        </span>
        <span className="truncate" title={commit.subject}>
          {commit.subject}
        </span>
      </span>
      <span className="flex min-w-0 items-center gap-1.5 pl-4.5 text-2xs text-dim">
        <span className="shrink-0 font-mono text-faint">{short(commit.id)}</span>
        <span className="min-w-0 truncate" title={commit.author.email}>
          {commit.author.name}
        </span>
        <span className="shrink-0" title={commit.author.time}>
          {when}
        </span>
        {elsewhere !== null && (
          <span className="min-w-0 truncate font-mono text-info" title={elsewhere}>
            {t('file.from', { path: elsewhere })}
          </span>
        )}
        {change.lines !== null && (
          <span className="ml-auto shrink-0 font-mono">
            {change.lines.added > 0 && <span className="text-good">+{change.lines.added}</span>}
            {change.lines.removed > 0 && <span className="ml-1 text-bad">−{change.lines.removed}</span>}
          </span>
        )}
      </span>
    </div>
  )
}

/** The revision chosen: what made it, then its change of the file or the
 * file as it left it, blamed. */
function Chosen({
  repo,
  log,
  position,
  revision,
  pane,
  layout,
  onLayout,
  onJump,
}: {
  repo: string
  log: FileLog
  position: Position
  revision: FileRevision
  pane: Pane
  layout: Layout
  onLayout: (layout: Layout) => void
  onJump: (commit: string) => void
}) {
  const { t, i18n } = useTranslation()
  const { commit, change } = revision
  const date = new Date(commit.author.seconds * 1000).toLocaleString(i18n.language, { dateStyle: 'medium', timeStyle: 'short' })
  // A deletion's file before it is under the path it had there.
  const toBefore = () => goTo(repo, { root: `${commit.id}^`, path: change.path, chosen: null, line: position.line })

  let body
  if (pane === 'change') {
    body = (
      <DiffPane
        path={repo}
        scope={commit.id}
        file={change}
        layout={layout.diff}
        onLayout={(diff) => onLayout({ ...layout, diff })}
      />
    )
  } else if (change.status === 'deleted') {
    body = (
      <EmptyState
        plain
        title={t('file.deleted')}
        body={t('file.deletedBody', { path: change.path })}
        action={
          commit.parents.length > 0 ? (
            <Button size="sm" variant="soft" onClick={toBefore}>
              {t('file.blameBefore')}
            </Button>
          ) : undefined
        }
        className="h-full"
      />
    )
  } else {
    body = (
      <BlamePane
        repo={repo}
        revision={commit.id}
        file={change.path}
        line={position.line}
        onChange={(origin, from) => goTo(repo, toChange(log, position, origin), from)}
        onBefore={(origin, from) => {
          const before = beforeChange(origin)
          if (before !== null) goTo(repo, before, from)
        }}
      />
    )
  }

  return (
    <section className="flex h-full min-h-0 flex-col">
      <div className="flex h-8 shrink-0 items-center gap-2 border-b border-line px-3 text-2xs text-dim">
        <span className="shrink-0 font-mono text-faint">{short(commit.id)}</span>
        <span className="min-w-0 truncate text-xs text-text" title={commit.subject}>
          {commit.subject}
        </span>
        <span className="shrink-0" title={commit.author.email}>
          {t('details.by', { name: commit.author.name, date })}
        </span>
        <Button variant="link" className="ml-auto shrink-0" onClick={() => onJump(commit.id)}>
          {t('file.showCommit')}
        </Button>
      </div>
      <div className="min-h-0 flex-1">{body}</div>
    </section>
  )
}

/** The file as a commit left it, with the commit of each line. */
function BlamePane({
  repo,
  revision,
  file,
  line,
  onChange,
  onBefore,
}: {
  repo: string
  revision: string
  file: string
  line: number | null
  onChange: (origin: Origin, from: number) => void
  onBefore: (origin: Origin, from: number) => void
}) {
  const { t } = useTranslation()
  const shown = useBlame(repo, revision, file)

  if (shown === null || shown.read.state === 'reading') {
    return (
      <div className="flex h-full items-center justify-center">
        <Spinner label={t('file.readingBlame')} />
      </div>
    )
  }
  if (shown.read.state === 'failed') {
    return (
      <div className="p-3">
        <Alert tone="bad" title={t('file.blameFailed')}>
          {shown.read.reason}
        </Alert>
      </div>
    )
  }
  const blame = shown.read.value
  if (blame === null) {
    return <EmptyState plain title={t('file.notThere', { path: file, at: short(revision) })} body={t('file.notThereBody')} className="h-full" />
  }
  if (blame.text === null) {
    return blame.content.kind === 'lfs' ? (
      <EmptyState plain title={t('file.lfs')} body={t('file.lfsBody')} className="h-full" />
    ) : (
      <EmptyState plain title={t('file.binary')} className="h-full" />
    )
  }
  if (blame.hunks.length === 0) return <EmptyState plain title={t('file.empty')} className="h-full" />
  return (
    <div className={cn('h-full min-h-0', shown.stale && 'opacity-60')} aria-busy={shown.stale}>
      <ErrorBoundary
        resetKey={blame}
        labels={{
          title: t('details.drawFailed'),
          body: t('details.drawFailedBody'),
          details: t('details.drawFailedDetails'),
          retry: t('details.drawAgain'),
        }}
      >
        <DrawnBlame blame={blame} line={line} onChange={onChange} onBefore={onBefore} />
      </ErrorBoundary>
    </div>
  )
}

function DrawnBlame({
  blame,
  line,
  onChange,
  onBefore,
}: {
  blame: Blame
  line: number | null
  onChange: (origin: Origin, from: number) => void
  onBefore: (origin: Origin, from: number) => void
}) {
  const { t } = useTranslation()
  const module = useBlameCode()
  // Ages are counted from the moment the blame was first drawn here.
  const [now] = useState(() => Math.floor(Date.now() / 1000))
  if (module === null) {
    return (
      <div className="flex h-full items-center justify-center">
        <Spinner label={t('file.readingBlame')} />
      </div>
    )
  }
  return <module.default blame={blame} line={line} now={now} onChange={onChange} onBefore={onBefore} />
}
