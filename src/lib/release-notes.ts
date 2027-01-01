/*
 * What a release brings, read from the changelog's own markdown.
 *
 * The changelog is written by git-cliff and uses four things: a heading over
 * each group, a bullet for each change, `code`, **bold** and links. Those are
 * read, and anything else is shown as it is written - a small reader of one
 * known page, not a markdown renderer.
 */

/** A run of lines of one kind. */
export type NoteBlock = { kind: 'heading' | 'text'; text: string } | { kind: 'list'; items: string[] }

/** The blocks of a section's notes. A line that only goes on under a bullet or a
 * sentence belongs to it. */
export function blocksOf(notes: string): NoteBlock[] {
  const blocks: NoteBlock[] = []
  let open = false
  for (const line of notes.split('\n')) {
    const text = line.trim()
    if (text === '') {
      open = false
      continue
    }
    const last = blocks.at(-1)
    const heading = /^#{1,6}\s+(.*)$/.exec(text)?.[1]
    const bullet = /^[-*]\s+(.*)$/.exec(text)?.[1]
    if (heading !== undefined) {
      blocks.push({ kind: 'heading', text: heading })
      open = false
    } else if (bullet !== undefined) {
      if (last?.kind === 'list') last.items.push(bullet)
      else blocks.push({ kind: 'list', items: [bullet] })
      open = true
    } else if (open && last?.kind === 'list') {
      last.items[last.items.length - 1] += ` ${text}`
    } else if (open && last?.kind === 'text') {
      last.text += ` ${text}`
    } else {
      blocks.push({ kind: 'text', text })
      open = true
    }
  }
  return blocks
}

/** A piece of a line: words, `code`, **bold**, or a link. */
export type NotePiece = { kind: 'text' | 'code' | 'bold'; text: string } | { kind: 'link'; text: string; url: string }

const PIECE = /`([^`]+)`|\*\*([^*]+)\*\*|\[([^\]]+)\]\((https:\/\/[^\s)]+)\)/g

export function piecesOf(line: string): NotePiece[] {
  const pieces: NotePiece[] = []
  let from = 0
  for (const found of line.matchAll(PIECE)) {
    const [whole, code, bold, words, url] = found
    if (found.index > from) pieces.push({ kind: 'text', text: line.slice(from, found.index) })
    if (code !== undefined) pieces.push({ kind: 'code', text: code })
    else if (bold !== undefined) pieces.push({ kind: 'bold', text: bold })
    else if (words !== undefined && url !== undefined) pieces.push({ kind: 'link', text: words, url })
    from = found.index + whole.length
  }
  if (from < line.length) pieces.push({ kind: 'text', text: line.slice(from) })
  return pieces
}
