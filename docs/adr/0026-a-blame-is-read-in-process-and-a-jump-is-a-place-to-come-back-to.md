# 0026 — A blame is read in-process, and a jump is a place to come back to

Date: 2026-12-06
Status: Accepted.

## Context

v0.19 gives a file a view of its own: the commits that changed it, and its blame - each line beside the commit that last changed it - with a jump from a line to the change that made it and to the file before that change, and the age of each line shown as heat.

furca already had a file's history (`Repository::file_log`, v0.6): the commits that changed a path from `HEAD`, followed through renames, each with a status and the path it had there. It had no blame. ADR 0001 reads with gitoxide and writes with the git CLI; gitoxide 0.90 has a `blame` feature (`gix-blame`) that follows a file through the commits that touched it and, given rewrites, through its renames.

A history that names a status and a path is not enough for the view: the right pane shows the chosen commit's change of the file - which needs both sides, their content and the lines - and the history reads `HEAD` only, while a jump "before this change" needs the history and the blame from any commit.

## Decision

**The blame is gitoxide's, in-process** (`Repository::blame`). No `git blame` child: the read is one call on the repository the window already holds, it answers in the time a history read does, and it follows renames under the repository's own `diff.renames`, as the rest of furca's diffs do. Its runs are checked to cover the file line for line, in order, before they leave the core; the tests hold them to `git blame --porcelain` on a history with a rename and a moved line. A binary or a git LFS file is blamed as nothing - its content classified as a change's is - rather than as one line of noise. Bytes that are not UTF-8 read as U+FFFD, so a line never moves.

**A run says where it came from, and where the file was before.** Besides the commit, each run carries the file's path in that commit, the line it starts at there, and the file's path in the commit's first parent - the old one when the commit moved the file, none when it added it - as `previous` in `git blame --porcelain`. That is what the next step back needs - `commit^`, under the parent's path, at about that line - so a jump is computed from the blame alone. The commit's own path is not enough: a line the move's commit touched is, in the parent, under the old path. The live run found that one: the step back from a rename read an empty history.

**A file's history carries whole changes.** `FileRevision` is a commit and a `FileChange` - the same type `Repository::changes` lists, with both sides, their content and the lines counted - instead of a status and two paths. One truth: the window opens a revision's diff with `Repository::diff` directly, and the CLI prints the counts. The history and the blame read from any revision, not only `HEAD`. This changes the JSON of `furca log -- PATH`.

**A jump is a place to come back to.** The view keeps a stack of places - a root revision, a path, the commit chosen, the line - per repository, as a browser keeps pages. A jump pushes one and drops what was ahead; Back and Forward walk the stack, and Back returns to the line the jump left from. "The change that made the line" chooses the commit in the history on show when it is there under the same path, and otherwise reads the history from the commit itself; "before the change" reads from its first parent. The keys are Alt+Left and Alt+Right for Back and Forward, as in a browser, and Alt+Enter and Alt+Down for the two jumps: modifier keys a read-only editor has no use for, so they answer with the caret in the blame.

**Heat is age from now, in five steps.** A line's heat is how long ago its commit was authored: under a week, a month, three months, a year, or longer, drawn in dowel's `--heat-1` … `--heat-5`. Fixed steps, not a scale fitted to each file: a file nobody has touched in two years is all cold, which is the point. The colour is never alone - each run says its relative date in words, and the legend names the steps.

## Consequences

**Positive.** Blame costs no process and no parsing of git's output, and works the same on every platform the core builds on. A line is walked back through every change it went through a key at a time, renames included, and Back undoes any jump. The history's rows open their diff without another read of the commit. The CLI has the same reads: `furca blame [REVISION] -- PATH` and `furca log [REVISION] -- PATH`.

**Negative.** The JSON of `furca log -- PATH` breaks: `commits[]` is `{commit, change}` now, not a commit with a status beside it. gitoxide's blame does not yet follow copies (`git blame -C`) or ignore revisions (`blame.ignoreRevsFile`); a line moved in from another file is the commit's that moved it. The heat steps are fixed - a project that moves slowly reads mostly cold - and the stack of places lives as long as the window, not across restarts.
