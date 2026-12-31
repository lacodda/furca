import { useEffect, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { cn } from 'dowel-ui'
import {
  CommandPalette,
  CommandPaletteEmpty,
  CommandPaletteGroup,
  CommandPaletteGroupLabel,
  CommandPaletteInput,
  CommandPaletteItem,
  CommandPaletteList,
  CommandPalettePopup,
  CommandPaletteRow,
} from '@/components/ui/command-palette'
import { groupCommands, matchCommands, useCommandList } from '@/components/ui/commands'
import { Kbd } from '@/components/ui/kbd'
import { GROUPS } from '@/lib/keys'
import { closePalette, matching, usePalette, usePaletteSources, type Entry, type Prompt, type Source } from '@/lib/palette'

/** How long typing pauses before a search of the history starts. */
const PAUSE = 140

/** A row as the palette draws it: something found, or a command with its
 * keys. */
type Row = Entry & { keys?: string }

/** Its rows are called `items` because the list asks for them by that name:
 * under any other it takes each group for one row, and the arrows stop after as
 * many rows as there are groups. */
interface Group {
  id: string
  label: string
  items: Row[]
}

/**
 * One box that finds anything: Ctrl+K, or Ctrl+P as in Fork. Opened on
 * nothing, it lists what can be done and the branches and changed files of the
 * repository in front; typed into, the same list narrows, and the history is
 * searched for commits as well. Every row does what it says: a command runs, a
 * branch, a tag or a commit is shown in the history, a file is opened on its
 * change.
 */
export function Palette() {
  const { open, prompt, opening } = usePalette()
  // Mounted only while open, so every visit starts from an empty box.
  return open ? <Contents key={opening} prompt={prompt} /> : null
}

function Contents({ prompt }: { prompt: Prompt | null }) {
  const { t } = useTranslation()
  const [query, setQuery] = useState('')
  const [settled, setSettled] = useState('')
  const commands = useCommandList()
  const sources = usePaletteSources()
  // What the searches found, with the query they were asked: a search answers
  // late, and rows found for an older query are not shown under a newer one.
  const [found, setFound] = useState<{ query: string; by: ReadonlyMap<string, Entry[]>; done: ReadonlySet<string> }>({
    query: '',
    by: new Map(),
    done: new Set(),
  })

  useEffect(() => {
    const timer = setTimeout(() => setSettled(query.trim()), PAUSE)
    return () => clearTimeout(timer)
  }, [query])

  const searching = useMemo(() => (prompt === null ? sources.filter((source) => source.search) : []), [prompt, sources])
  useEffect(() => {
    if (settled === '' || searching.length === 0) return
    const stops = searching.map((source: Source) =>
      source.search!(settled, (entries, finished) => {
        setFound((before) => {
          const fresh = before.query === settled
          const by = new Map(fresh ? before.by : [])
          by.set(source.id, entries)
          const done = new Set(fresh ? before.done : [])
          if (finished) done.add(source.id)
          return { query: settled, by, done }
        })
      }),
    )
    return () => {
      for (const stop of stops) stop()
    }
  }, [settled, searching])

  const typed = query.trim()
  const groups: Group[] = []
  if (prompt !== null) {
    groups.push({ id: prompt.id, label: '', items: matching(typed, prompt.entries) })
  } else {
    const runnable = commands.filter((command) => command.run !== undefined)
    // Unasked, the headings come in the table's order; asked, the best match
    // leads.
    const order = new Map<string | undefined, number>(GROUPS.map((group, index) => [t(`keys.group.${group}`), index] as const))
    const grouped = groupCommands(matchCommands(typed, runnable))
    if (typed === '') grouped.sort((a, b) => (order.get(a.group) ?? GROUPS.length) - (order.get(b.group) ?? GROUPS.length))
    for (const { group, commands: listed } of grouped) {
      groups.push({
        id: `commands:${group ?? ''}`,
        label: group ?? t('palette.actions'),
        items: listed.map((command) => ({
          id: `command:${command.id}`,
          label: command.label,
          icon: command.icon,
          keys: command.keys[0],
          run: () => command.run?.(),
        })),
      })
    }
    for (const source of sources) {
      const rows: Row[] = [...(source.find?.(typed) ?? [])]
      if (source.search && typed !== '' && found.query === typed) rows.push(...(found.by.get(source.id) ?? []))
      groups.push({ id: `source:${source.id}`, label: source.label, items: rows })
    }
  }
  const shown = groups.filter((group) => group.items.length > 0)
  const looking =
    prompt === null &&
    typed !== '' &&
    (settled !== typed || searching.some((source) => found.query !== typed || !found.done.has(source.id)))

  const run = (row: Row) => {
    closePalette()
    // After the palette has gone and given the focus back: a command that
    // moves the focus - into the search, onto a file - keeps it.
    setTimeout(row.run, 0)
  }

  const label = prompt?.placeholder ?? t('palette.label')
  const nothing = prompt !== null ? prompt.empty : looking ? t('palette.searching') : t('palette.nothing', { query: typed })

  return (
    <CommandPalette
      items={shown}
      // The matching is the palette's own (`matching`, `matchCommands`), and a
      // search of the history answers rows its labels do not show.
      filter={null}
      // The first row is the one Enter runs, as soon as anything is typed.
      autoHighlight
      open
      onOpenChange={(next) => {
        if (!next) closePalette()
      }}
      onValueChange={(row: Row | null) => {
        if (row !== null) run(row)
      }}
      isItemEqualToValue={(a: Row, b: Row) => a.id === b.id}
    >
      <CommandPalettePopup aria-label={label} size="lg">
        <CommandPaletteInput
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder={prompt?.placeholder ?? t('palette.placeholder')}
          aria-label={label}
          hint="Escape"
        />
        <CommandPaletteEmpty>{nothing}</CommandPaletteEmpty>
        <CommandPaletteList className="min-h-0 flex-1">
          {(group: Group) => (
            <CommandPaletteGroup key={group.id} items={group.items}>
              {group.label !== '' && (
                <CommandPaletteGroupLabel className="caption px-2 pt-2 pb-1">{group.label}</CommandPaletteGroupLabel>
              )}
              {/* Mapped by hand rather than through a second List: there is
                  one listbox per palette, and each row finds its place in the
                  walk by `value`. */}
              {group.items.map((row) => (
                <CommandPaletteItem key={row.id} value={row}>
                  <CommandPaletteRow
                    icon={
                      <span aria-hidden className="grid size-4 shrink-0 place-items-center text-faint [&_svg]:size-3.5">
                        {row.icon}
                      </span>
                    }
                    hint={row.keys !== undefined ? <Kbd keys={row.keys} aria-hidden /> : row.hint}
                  >
                    <span className={cn('truncate', row.id.startsWith('file:') && 'font-mono text-xs')}>{row.label}</span>
                  </CommandPaletteRow>
                </CommandPaletteItem>
              ))}
            </CommandPaletteGroup>
          )}
        </CommandPaletteList>
        <div className="flex shrink-0 gap-3 border-t border-line px-3 py-1.5 text-2xs text-faint">
          <span className="flex items-center gap-1">
            <Kbd keys="ArrowUp" aria-hidden />
            <Kbd keys="ArrowDown" aria-hidden />
            {t('palette.move')}
          </span>
          <span className="flex items-center gap-1">
            <Kbd keys="Enter" aria-hidden />
            {t('palette.run')}
          </span>
          <span className="flex items-center gap-1">
            <Kbd keys="Escape" aria-hidden />
            {t('palette.close')}
          </span>
        </div>
      </CommandPalettePopup>
    </CommandPalette>
  )
}
