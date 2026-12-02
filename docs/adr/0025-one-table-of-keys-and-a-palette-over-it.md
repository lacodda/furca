# 0025 — One table of keys, and a palette over it

Date: 2026-12-02
Status: Accepted.

## Context

v0.18 puts the window on the keyboard: a command palette that runs any command and finds a branch, a commit or a file, the keys a Fork user expects, and the lines of a change picked without a pointer.

Before it, keys were heard in two places, each with its own `keydown` listener and its own list: the shell's (tabs) and the repository's (views, console, search). The commit form had a third for its own Enter. The keys were also written out again where they were shown - `aria-keyshortcuts`, the hint on the open menu, the guide - so a key changed in one place stayed the old one in the others. A palette that hints at keys, and a sheet that lists them, would have been a fourth and a fifth copy.

dowel 1.0 has the parts: `useCommands` registers commands with their keys, scope and whether they can run; `useCommandList` reads every command registered; `command-palette` and `shortcuts-dialog` draw them. What it does not have is the window's own table - which key belongs to which command - nor anything for what a palette finds besides commands.

The history search of v0.5 holds one search per tab, and a new one supersedes the one before (a ticket per entry). A palette that searched commits through it would stop the history's own search, and the history's would stop the palette's.

Lines were picked only by pressing their numbers (v0.13, ADR 0020): the keyboard reached a hunk's buttons and nothing finer.

## Decision

**One table** (`src/lib/keys.ts`). Every command is a row: its heading, its keys in dowel's notation, and where the focus must be for it to answer. A component that does the work declares the command with `useCommands`, taking its id, words, heading and keys from the row (`bound`); nothing else in the window writes a key out. The listener, the palette's hint, the sheet, `aria-keyshortcuts` and the menu's hint read the same row. A test holds the table to itself - every key parses on a Mac and off one, no two commands share a key wherever the focus is - and holds the keyboard guide's reference to it row for row, so a key changed in the table and not in the docs fails the build.

**The keys are Fork's where Fork has one for the same thing**: Ctrl+P for the palette (and Ctrl+K, the palette key of most tools), Ctrl+B to check a branch out, Ctrl+Shift+B for a new branch, Ctrl+0 for HEAD, Ctrl+Enter to commit and Ctrl+Alt+Enter to commit and push, F5 to read the repository again. The tabs keep the browser's Ctrl+1 … Ctrl+9, which the window had before, rather than Fork's Ctrl+1 for the first tab of a view. Fetch, pull and push are Ctrl+Shift+F, L and P: Fork's Ctrl+Shift+L for pull, and the other two by the same pattern.

**A command declared in a part of the window answers only while the focus is there** (`within`), and outranks the window there - the lines of a change, copying a commit in the graph, committing from the working copy. One that can run from anywhere is declared `whileTyping` when its key is one a field has no use for, so Ctrl+B works from the search field.

**The palette is the commands, and sources** (`src/lib/palette.ts`). With nothing typed it lists every command that can run now, under its heading, with its key; as you type, dowel's matcher ranks them. Besides commands, a part of the window registers a source: a `find` that answers at once (branches and tags, changed files, the files of the chosen commit) or a `search` that answers as it goes (commits). A command that needs an answer - which branch to check out, merge, rebase onto or delete - opens the palette on a prompt: the rows of the question, and the answer opens the dialog the left column's menu opens, so the palette decides nothing a menu does not.

**The palette searches commits with a search of its own.** `graph_find` takes a `Seeker` - the history or the palette - and each has its own ticket, so one never stops the other. The palette's search is furca's own: nooma's ranking is for the history's field, where its order is read as an order.

**A cursor walks the changed lines** (`src/lib/line-cursor.ts`). Focused, a change that lines can be picked from has a cursor on its changed lines only, in one order for both layouts: each hunk's removed lines, then its added ones. Arrows move it, Shift stretches it, Ctrl and an arrow take a whole hunk; Space picks or lets go, Enter moves the picked lines across - or, with none picked, the lines under the cursor - and Delete discards them once the window has asked. When the change is read again after its lines moved, the cursor keeps its place in the walk, so the next line is under it. The editors of a pickable change take no caret: the keys there are the cursor's, and an editable text is a field the window's commands keep out of. The hunk bars' buttons leave the Tab order, since the cursor reaches a hunk.

## Consequences

**Positive.** A key is written once. The palette and the sheet are always the commands that can run now, because they are the registry. A new command is one row and one `useCommands`, and its key is offered, hinted and documented without another edit. The history search and the palette's never disturb each other. A change is staged line by line, or hunk by hunk, with two keys.

**Negative.** A command is in the palette only while the component that declares it is drawn: the lines of a change are listed only with a change open, and Stash only with a repository in front. The palette finds commits by what the history search matches, not by nooma's sense of a query. The hunk buttons are no longer stops for Tab, so a person who staged hunks by tabbing to their buttons now uses Ctrl and an arrow, then Enter. A text of a pickable change cannot be selected with the keyboard's caret; the pointer still selects it. Absorbing lines has no key: it stays the header's button.
