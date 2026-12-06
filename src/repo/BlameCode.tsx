import { useEffect, useMemo, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { Compartment, EditorSelection, EditorState, RangeSetBuilder, type Extension } from '@codemirror/state'
import {
  Decoration,
  EditorView,
  GutterMarker,
  gutter,
  highlightSpecialChars,
  lineNumbers,
  ViewPlugin,
  type DecorationSet,
  type ViewUpdate,
} from '@codemirror/view'
import { syntaxHighlighting } from '@codemirror/language'
import { formatRelative } from '@/components/ui/relative-time'
import { useCommands } from '@/components/ui/commands'
import { heatOf, originOf, takeBlameFocus, wantBlameFocus, type Heat, type Origin } from '@/lib/file-view'
import type { Blame } from '@/lib/generated/Blame'
import type { Commit } from '@/lib/generated/Commit'
import { bound } from '@/lib/keys'
import { short } from '@/lib/names'
import { baseTheme, furcaHighlight, languageOf, styleNonce } from './editor'

/*
 * A file with the commit that last changed each line, in CodeMirror: the
 * text as the commit left it, and beside it a column that names, at the top
 * of each run of lines one commit made, who made it and when. The column is
 * heated by age - dowel's five steps, from this week to longer ago - so the
 * lines nobody has touched in a year read as such at a glance, and the words
 * beside them say the same for whoever does not tell the shades apart.
 *
 * Loaded on its own with the first blame: it carries CodeMirror, which the
 * first frame needs none of.
 */

export interface BlameCodeProps {
  /** A blame of text, with lines. */
  blame: Blame
  /** The line to show and put the cursor on, counted from 0. */
  line: number | null
  /** The moment ages are counted from, in seconds. */
  now: number
  /** Shows the change a line came from. */
  onChange: (origin: Origin, from: number) => void
  /** Blames the file as it was before the change a line came from. */
  onBefore: (origin: Origin, from: number) => void
}

/** The text the editor shows: line ends of `\r\n` lose the `\r`, as in a
 * diff, and the newline that ends the last line is not a line of its own. */
function shown(text: string): string {
  return text.replace(/\r(?=\n|$)/g, '').replace(/\n$/, '')
}

/** How strongly each step of heat washes over the column, in percent of its
 * colour: the oldest lines barely at all. */
const WASH: Record<Heat, number> = { 1: 6, 2: 12, 3: 18, 4: 26, 5: 34 }

function heatRules(): Record<string, Record<string, string>> {
  const rules: Record<string, Record<string, string>> = {}
  for (const heat of [1, 2, 3, 4, 5] as const) {
    const colour = `var(--heat-${String(heat)})`
    const bar = `inset 4px 0 0 ${colour}`
    const backgroundColor = `color-mix(in oklab, ${colour} ${String(WASH[heat])}%, transparent)`
    rules[`.cm-gutterElement.furca-heat-${String(heat)}`] = { boxShadow: bar, backgroundColor }
    rules[`.cm-gutterElement.furca-first.furca-heat-${String(heat)}`] = { boxShadow: `${bar}, inset 0 1px 0 var(--line)`, backgroundColor }
  }
  return rules
}

const theme = EditorView.theme({
  '.furca-blame-gutter .cm-gutterElement': {
    width: '36ch',
    padding: '0 1ch 0 calc(4px + 1ch)',
    boxSizing: 'border-box',
    fontFamily: 'var(--font-sans)',
    fontSize: 'var(--text-2xs)',
    color: 'var(--dim)',
    overflow: 'hidden',
  },
  // The heat is a bar at the column's edge and a wash over the column, both
  // stronger the newer the line, so a stretch nobody has touched in a year
  // reads as quiet beside one changed this week. The run's first line carries
  // a hairline above it. Shadows and backgrounds only: no line grows taller
  // than its text.
  ...heatRules(),
  '.cm-line.furca-first': { boxShadow: 'inset 0 1px 0 var(--line)' },
  '.cm-line.furca-current': { backgroundColor: 'var(--softer)' },
  '.cm-line.furca-first.furca-current': { boxShadow: 'inset 0 1px 0 var(--line)', backgroundColor: 'var(--softer)' },
  '.furca-blame-info': {
    display: 'flex',
    alignItems: 'baseline',
    gap: '1ch',
    minWidth: '0',
    whiteSpace: 'nowrap',
  },
  '.furca-blame-change': {
    display: 'flex',
    flex: '1',
    alignItems: 'baseline',
    gap: '1ch',
    minWidth: '0',
    cursor: 'pointer',
    padding: '0',
    color: 'inherit',
    font: 'inherit',
    textAlign: 'left',
    background: 'transparent',
    border: '0',
  },
  '.furca-blame-change:hover': { color: 'var(--text)' },
  '.furca-blame-id': { fontFamily: 'var(--font-mono)', color: 'var(--faint)' },
  '.furca-blame-who': { flex: '1', minWidth: '0', overflow: 'hidden', textOverflow: 'ellipsis' },
  '.furca-blame-when': { flexShrink: '0' },
  '.furca-blame-before': {
    flexShrink: '0',
    cursor: 'pointer',
    padding: '0 0.5ch',
    color: 'var(--faint)',
    font: 'inherit',
    lineHeight: '1',
    background: 'transparent',
    border: '1px solid transparent',
    borderRadius: 'var(--radius-sm)',
  },
  '.furca-blame-before:hover': { color: 'var(--accent)', borderColor: 'var(--line)' },
  '.furca-blame-before:disabled': { cursor: 'default', opacity: '0.35' },
  '.furca-blame-before:disabled:hover': { color: 'var(--faint)', borderColor: 'transparent' },
})

/** The column beside a line: its heat, and on the first line of a run what
 * the run is. */
class Mark extends GutterMarker {
  override readonly elementClass: string
  private readonly label: (() => HTMLElement) | null
  private readonly hunk: number

  constructor(hunk: number, heat: Heat, label: (() => HTMLElement) | null) {
    super()
    this.hunk = hunk
    this.label = label
    this.elementClass = label === null ? `furca-heat-${String(heat)}` : `furca-first furca-heat-${String(heat)}`
  }

  override eq(other: Mark): boolean {
    return other.hunk === this.hunk && (other.label === null) === (this.label === null)
  }

  override toDOM(): Node {
    return this.label?.() ?? document.createTextNode('')
  }
}

/** The words that name a commit where its run begins, and what hovering them
 * says in full. */
interface Words {
  id: string
  who: string
  when: string
  title: string
  /** It has a parent, so there is a file before its change. */
  before: boolean
}

export default function BlameCode({ blame, line, now, onChange, onBefore }: BlameCodeProps) {
  const { t, i18n } = useTranslation()
  const host = useRef<HTMLDivElement>(null)
  const viewRef = useRef<EditorView | null>(null)
  // Read when they are called, not reasons to draw again: the line is where
  // a drawing starts, and the view of the file asks for another blame when it
  // wants another place.
  const latest = useRef({ onChange, onBefore, line })
  useEffect(() => {
    latest.current = { onChange, onBefore, line }
  })
  const commits = useMemo(() => new Map<string, Commit>(blame.commits.map((commit) => [commit.id, commit])), [blame])

  /** What a key or a click does to the line `at`. */
  const act = (kind: 'change' | 'before', at: number): boolean => {
    const origin = originOf(blame, at)
    if (origin === null) return false
    if (kind === 'before' && origin.before === null) return false
    // The next blame takes the focus this one has - the text's or one of the
    // column's buttons - so the keys go on. Asked of the page, not of the
    // editor, which also wants the window to have the system's focus.
    if (host.current?.contains(document.activeElement) === true) wantBlameFocus()
    if (kind === 'change') latest.current.onChange(origin, at)
    else latest.current.onBefore(origin, at)
    return true
  }
  const actRef = useRef(act)
  useEffect(() => {
    actRef.current = act
  })
  const atCursor = (): number | null => {
    const view = viewRef.current
    return view === null ? null : view.state.doc.lineAt(view.state.selection.main.head).number - 1
  }

  useCommands([
    {
      ...bound(t, 'blame-change'),
      run: () => {
        const at = atCursor()
        if (at !== null) act('change', at)
      },
      within: host,
      whileTyping: true,
    },
    {
      ...bound(t, 'blame-before'),
      run: () => {
        const at = atCursor()
        if (at !== null) act('before', at)
      },
      within: host,
      whileTyping: true,
    },
  ])

  useEffect(() => {
    const parent = host.current
    if (parent === null) return
    const text = shown(blame.text ?? '')
    const total = blame.hunks.reduce((sum, hunk) => sum + hunk.lines.count, 0)
    // The run every line is in, by the line: the column asks line by line as
    // it draws, and a long file must not be searched for each.
    const runOf = new Int32Array(total).fill(-1)
    blame.hunks.forEach((hunk, index) => runOf.fill(index, hunk.lines.start, hunk.lines.start + hunk.lines.count))
    const words: Words[] = blame.hunks.map((hunk) => {
      const commit = commits.get(hunk.commit)
      if (commit === undefined) return { id: short(hunk.commit), who: '', when: '', title: hunk.commit, before: hunk.previous !== null }
      const seconds = commit.author.seconds
      const date = new Date(seconds * 1000).toLocaleString(i18n.language, { dateStyle: 'medium', timeStyle: 'short' })
      return {
        id: short(commit.id),
        who: commit.author.name,
        when: formatRelative(seconds * 1000, i18n.language, now * 1000, { style: 'short' }),
        title: `${commit.subject}\n${commit.author.name} <${commit.author.email}>, ${date}\n${commit.id}${hunk.path === blame.path ? '' : `\n${hunk.path}`}`,
        // A commit that added the file has nothing before it to blame.
        before: hunk.previous !== null,
      }
    })
    const heats = blame.hunks.map((hunk) => heatOf(commits.get(hunk.commit)?.author.seconds ?? 0, now))
    const label = (index: number) => () => {
      const said = words[index]!
      const info = document.createElement('span')
      info.className = 'furca-blame-info'
      const change = document.createElement('button')
      change.type = 'button'
      change.className = 'furca-blame-change'
      change.title = `${said.title}\n\n${t('file.toChange')}`
      // Out of the Tab order: the keyboard reaches a run through the cursor
      // in the text, and a file of many runs would be as many stops.
      change.tabIndex = -1
      for (const [name, value] of [
        ['furca-blame-id', said.id],
        ['furca-blame-who', said.who],
        ['furca-blame-when', said.when],
      ] as const) {
        const part = document.createElement('span')
        part.className = name
        part.textContent = value
        change.append(part)
      }
      const before = document.createElement('button')
      before.type = 'button'
      before.className = 'furca-blame-before'
      before.tabIndex = -1
      before.textContent = '↶'
      before.disabled = !said.before
      before.title = said.before ? t('file.toBefore') : t('file.noBefore')
      before.setAttribute('aria-label', before.title)
      info.append(change, before)
      return info
    }
    const firsts = blame.hunks.map((_, index) => new Mark(index, heats[index]!, label(index)))
    const rests = blame.hunks.map((_, index) => new Mark(index, heats[index]!, null))

    const column = gutter({
      class: 'furca-blame-gutter',
      lineMarker: (view, block) => {
        const at = view.state.doc.lineAt(block.from).number - 1
        const run = runOf[at] ?? -1
        if (run === -1) return null
        return at === blame.hunks[run]!.lines.start ? firsts[run]! : rests[run]!
      },
      domEventHandlers: {
        click: (view, block, event) => {
          if (!(event.target instanceof Element)) return false
          const at = view.state.doc.lineAt(block.from).number - 1
          if (event.target.closest('.furca-blame-before') !== null) return actRef.current('before', at)
          if (event.target.closest('.furca-blame-change') !== null) return actRef.current('change', at)
          return false
        },
      },
    })

    // A hairline over each run but the first, and a tint over the run the
    // cursor is in while the text has the focus: what the keys act on.
    const starts = new RangeSetBuilder<Decoration>()
    const FIRST = Decoration.line({ class: 'furca-first' })
    const CURRENT = Decoration.line({ class: 'furca-current' })
    const doc = EditorState.create({ doc: text, extensions: EditorState.lineSeparator.of('\n') }).doc
    for (const hunk of blame.hunks) {
      if (hunk.lines.start > 0 && hunk.lines.start < doc.lines) starts.add(doc.line(hunk.lines.start + 1).from, doc.line(hunk.lines.start + 1).from, FIRST)
    }
    const runStarts = starts.finish()
    const current = ViewPlugin.fromClass(
      class {
        decorations: DecorationSet
        constructor(view: EditorView) {
          this.decorations = this.build(view)
        }
        update(update: ViewUpdate) {
          if (update.selectionSet || update.viewportChanged || update.focusChanged) this.decorations = this.build(update.view)
        }
        build(view: EditorView): DecorationSet {
          if (!view.hasFocus) return Decoration.none
          const at = view.state.doc.lineAt(view.state.selection.main.head).number - 1
          const run = runOf[at] ?? -1
          if (run === -1) return Decoration.none
          const hunk = blame.hunks[run]!
          const builder = new RangeSetBuilder<Decoration>()
          const first = hunk.lines.start + 1
          const last = Math.min(hunk.lines.start + hunk.lines.count, view.state.doc.lines)
          for (const { from, to } of view.visibleRanges) {
            const end = Math.min(last, view.state.doc.lineAt(to).number)
            for (let number = Math.max(first, view.state.doc.lineAt(from).number); number <= end; number += 1) {
              const start = view.state.doc.line(number).from
              builder.add(start, start, CURRENT)
            }
          }
          return builder.finish()
        }
      },
      { decorations: (plugin) => plugin.decorations },
    )

    const language = new Compartment()
    const description = languageOf(blame.path)
    const line = latest.current.line
    const shownLine = line === null ? null : Math.min(Math.max(line, 0), doc.lines - 1)
    const anchor = shownLine === null ? 0 : doc.line(shownLine + 1).from
    const extensions: Extension = [
      styleNonce,
      EditorState.readOnly.of(true),
      EditorState.lineSeparator.of('\n'),
      column,
      lineNumbers(),
      highlightSpecialChars(),
      syntaxHighlighting(furcaHighlight),
      baseTheme,
      theme,
      EditorView.decorations.of(runStarts),
      current,
      EditorView.contentAttributes.of({ 'aria-label': t('file.linesKeys', { path: blame.path }) }),
      language.of(description?.support ?? []),
    ]
    const view = new EditorView({
      state: EditorState.create({ doc: text, selection: EditorSelection.cursor(anchor), extensions }),
      parent,
      scrollTo: shownLine === null ? undefined : EditorView.scrollIntoView(anchor, { y: 'center' }),
    })
    viewRef.current = view
    if (takeBlameFocus()) view.focus()
    let alive = true
    if (description && !description.support) {
      description.load().then(
        (support) => {
          if (alive) view.dispatch({ effects: language.reconfigure(support) })
        },
        () => undefined,
      )
    }
    return () => {
      alive = false
      viewRef.current = null
      view.destroy()
    }
  }, [blame, commits, now, t, i18n.language])

  return <div ref={host} className="furca-blame h-full min-h-0 overflow-hidden" />
}
