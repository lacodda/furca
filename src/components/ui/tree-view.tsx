import { useCallback, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { cn } from 'dowel-ui'
import { ScrollArea } from './scroll-area'
import { isBranch, visibleRows, type TreeNode } from './tree-rows'
import { scrollToShow, windowFor } from './virtual-list'

/*
 * A tree: folders that open, one tab stop, arrows to move.
 *
 * The shape products reach for and then get wrong in the same place every
 * time. A tree is not a nest of lists with click handlers - it is one control
 * with a cursor in it, and the difference is the whole component:
 *
 *   **One tab stop, not one per node.** A tree of four hundred files with a
 *   `tabIndex` on each is four hundred stops between the sidebar and the
 *   editor. The container is what the keyboard reaches, and the arrows move a
 *   cursor inside it - the arrangement a `RadioGroup` has, for the same
 *   reason.
 *
 *   **Right and left do different things depending on where you are.** Right
 *   on a closed folder opens it; on an open one it steps into the first child;
 *   on a leaf it does nothing. Left closes an open folder, and on a leaf or a
 *   closed one it jumps to the parent - which is how a reader gets out of a
 *   deep branch without walking back up through every sibling.
 *
 * Both come from the ARIA tree pattern, and neither is guessable from looking
 * at a finished tree, which is why every hand-rolled one implements Up and
 * Down and stops there.
 *
 * The nodes are given, not discovered: a tree that loads its children when a
 * folder opens is a different component with a different problem (a spinner
 * per node, a request per open, an error state inside a row). This one is
 * handed everything and decides what to show.
 *
 * Which rows are visible is next door in `tree-rows`, with no React in it.
 *
 * A tree of tens of thousands - the changed files of a large commit - is given
 * `rowHeight`, and then draws only the rows in view, scrolling in its own box
 * (give it a height). furca drew such a tree of its own until this could: the
 * same keyboard, the same cursor, a screenful in the document. Each row says
 * where it stands among its folder's nodes, because a reader can no longer
 * count rows that are not there, and the cursor scrolls into view as the
 * arrows move it, because the row a reader is told about has to exist.
 */

export interface TreeViewProps {
  /** The tree, as nested nodes. Only the folders in `open` show their children. */
  nodes: readonly TreeNode[]
  /** Which folders are open. Uncontrolled if omitted. */
  open?: ReadonlySet<string>
  /** Told the new set of open folders whenever one opens or shuts, whether the
   * tree is controlled or not. */
  onOpenChange?: (open: Set<string>) => void
  /** Which row is chosen - the file being edited, not the one the cursor is
   * on. The two move apart: a reader walks the tree with arrows without
   * opening anything until Enter. */
  selected?: string
  /** Called with the id of a leaf when it is chosen by click, Enter or Space.
   * A folder toggles instead. */
  onSelect?: (id: string) => void
  /** What a screen reader calls the tree. Required: a bare tree announces
   * "tree" and nothing else, and the word belongs to the product. */
  label: string
  /** How tall a row is, in pixels. Given, the tree draws only the rows in
   * view and scrolls in its own box, so give it a height; rows are held to
   * this height. Left out, every row is drawn and the tree is as tall as
   * they are. */
  rowHeight?: number
  /** How many rows to draw beyond each edge of the view, when windowed. */
  overscan?: number
  className?: string
}

export function TreeView({
  nodes,
  open: openProp,
  onOpenChange,
  selected,
  onSelect,
  label,
  rowHeight,
  overscan = 8,
  className,
}: TreeViewProps) {
  const base = useId()
  // An id per row that holds whatever a node's id holds: a path has spaces,
  // and `aria-activedescendant` takes a list of ids split at whitespace.
  const rowId = (id: string) => `${base}-${encodeURIComponent(id)}`
  const windowed = rowHeight !== undefined

  /* The box a windowed tree scrolls in, and how much of it shows. */
  const box = useRef<HTMLDivElement>(null)
  const [scrollTop, setScrollTop] = useState(0)
  const [viewportHeight, setViewportHeight] = useState(0)
  const measure = useCallback(() => {
    const element = box.current
    if (element === null) return
    setViewportHeight(element.clientHeight)
    setScrollTop(element.scrollTop)
  }, [])
  useEffect(() => {
    const element = box.current
    if (!windowed || element === null) return
    measure()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [windowed, measure])
  const [openState, setOpenState] = useState<ReadonlySet<string>>(() => new Set())
  const open = openProp ?? openState

  const setOpen = (next: Set<string>) => {
    if (openProp === undefined) setOpenState(next)
    onOpenChange?.(next)
  }

  const rows = useMemo(() => visibleRows(nodes, open), [nodes, open])

  /* Where the keyboard is, which is not where the selection is. The cursor
   * starts on the selected row when there is one, so arrowing into a tree
   * continues from what is open rather than from the top. */
  const [cursor, setCursor] = useState<string | undefined>(undefined)
  const active = rows.find((row) => row.node.id === cursor)
    ? cursor
    : (rows.find((row) => row.node.id === selected)?.node.id ?? rows[0]?.node.id)

  const index = rows.findIndex((row) => row.node.id === active)

  /* Bring a row into view before the reader is told about it: the row
   * `aria-activedescendant` names has to be in the document. */
  const reveal = (to: number) => {
    const element = box.current
    if (rowHeight === undefined || element === null) return
    const next = scrollToShow({ index: to, rowHeight, scrollTop: element.scrollTop, viewportHeight: element.clientHeight })
    if (next === element.scrollTop) return
    element.scrollTop = next
    setScrollTop(next)
  }

  const move = (to: number) => {
    const at = Math.min(Math.max(0, to), rows.length - 1)
    const row = rows[at]
    if (!row) return
    setCursor(row.node.id)
    reveal(at)
  }

  const toggle = (id: string, next: boolean) => {
    const copy = new Set(open)
    if (next) copy.add(id)
    else copy.delete(id)
    setOpen(copy)
  }

  const onKeyDown = (event: KeyboardEvent) => {
    const current = rows[index]
    if (!current) return
    const branch = isBranch(current.node)
    const isOpen = open.has(current.node.id)

    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault()
        move(index + 1)
        break
      case 'ArrowUp':
        event.preventDefault()
        move(index - 1)
        break
      case 'ArrowRight':
        event.preventDefault()
        // Open, then step in. Two presses rather than one that does both,
        // because opening a folder and moving into it are different intents -
        // and a reader who wanted only to look inside would have lost the row
        // they were on.
        if (branch && !isOpen) toggle(current.node.id, true)
        else if (branch && isOpen) move(index + 1)
        break
      case 'ArrowLeft': {
        event.preventDefault()
        if (branch && isOpen) {
          toggle(current.node.id, false)
          break
        }
        // Out of the branch rather than up one row. This is the escape from a
        // deep folder, and the part hand-rolled trees leave out: without it
        // the only way back to the parent is through every sibling below.
        const parent = current.parent
        if (parent) move(rows.findIndex((row) => row.node.id === parent))
        break
      }
      case 'Home':
        event.preventDefault()
        move(0)
        break
      case 'End':
        event.preventDefault()
        move(rows.length - 1)
        break
      case 'Enter':
      case ' ':
        event.preventDefault()
        if (branch) toggle(current.node.id, !isOpen)
        else onSelect?.(current.node.id)
        break
      default:
        break
    }
  }

  const { start, end, totalHeight, offsetTop } =
    rowHeight === undefined
      ? { start: 0, end: rows.length, totalHeight: 0, offsetTop: 0 }
      : windowFor({ count: rows.length, rowHeight, viewportHeight, scrollTop, overscan })

  const drawn = rows.slice(start, end).map(({ node, depth, position, siblings }) => {
    const branch = isBranch(node)
    const isOpen = open.has(node.id)
    return (
      <div
        key={node.id}
        id={rowId(node.id)}
        role="treeitem"
        // Only on folders. On a leaf it would announce "collapsed" for
        // something that never opens.
        aria-expanded={branch ? isOpen : undefined}
        aria-selected={node.id === selected || undefined}
        // One-based, and the level a reader is told - the indent is the
        // sighted half of the same fact.
        aria-level={depth + 1}
        aria-posinset={position + 1}
        aria-setsize={siblings}
        onClick={() => {
          setCursor(node.id)
          if (branch) toggle(node.id, !isOpen)
          else onSelect?.(node.id)
        }}
        className={cn(
          'flex cursor-pointer items-center gap-1 rounded-sm pr-2 transition-colors',
          !windowed && 'py-1',
          node.id === selected ? 'bg-accent-soft text-text forced-selected' : 'hover:bg-soft',
          // A line rather than the selection where the theme takes the fill:
          // the arrows have been here, and nothing is chosen by that.
          node.id === active && node.id !== selected && 'bg-softer forced-edge',
        )}
        // Indent by depth. A padding rather than a nested box, because the
        // rows are one flat list - which is what lets the keyboard treat
        // Down as "the next row" without knowing about nesting.
        style={{ paddingLeft: `${depth * 16 + 8}px`, height: rowHeight }}
      >
        <span aria-hidden className={cn('w-3 shrink-0 text-2xs text-dim', !branch && 'opacity-0')}>
          {isOpen ? '▾' : '▸'}
        </span>
        {/* The label takes the room and truncates, so the meta stands at the
          * right edge at its own width - a count, a size - whatever the name. */}
        <span className="min-w-0 flex-1 truncate">{node.label}</span>
        {node.meta !== undefined && <span className="ml-auto shrink-0 text-xs text-dim tabular-nums">{node.meta}</span>}
      </div>
    )
  })

  // One stop for the whole tree. A `tabIndex` per node is how a sidebar of
  // four hundred files becomes four hundred stops before the editor. The
  // cursor is published rather than only drawn: this is what a screen reader
  // follows, and what makes the tree one control instead of a collection of
  // rows.
  const tree = {
    role: 'tree',
    'aria-label': label,
    tabIndex: 0,
    onKeyDown,
    'aria-activedescendant': active ? rowId(active) : undefined,
  } as const

  if (!windowed) {
    return (
      <div
        ref={box}
        {...tree}
        className={cn(
          'text-sm',
          'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent',
          className,
        )}
      >
        {drawn}
      </div>
    )
  }

  // Windowed, the tree is the box that scrolls, under the line's overlay bar:
  // a tree one row past its height took the width of a bar from every row.
  return (
    <ScrollArea
      render={<div {...tree} onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)} className="text-sm" />}
      viewportRef={box}
      orientation="vertical"
      // On the box: the height the window is measured against.
      className={className}
    >
      {/* The spacer is what the scrollbar measures; the rows in view ride on
        * it, translated rather than positioned, as VirtualList's do. */}
      <div style={{ height: totalHeight }} className="relative">
        <div style={{ transform: `translateY(${offsetTop}px)` }} className="absolute inset-x-0 top-0">
          {drawn}
        </div>
      </div>
    </ScrollArea>
  )
}
