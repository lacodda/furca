---
title: blame
description: Show who last changed each line of a file, as HEAD or another commit left it - and, a commit back, who changed it before.
---

```sh
furca blame [-C PATH] [--json] [REVISION] -- PATH
```

Prints the file as the commit `REVISION` names left it - `HEAD` unless given -
each line after the commit that last changed it: short id, author date, author,
and the line's number.

```console
$ furca blame -- src/greet.rs
f2374b5 2026-10-27 Ada Author  src/hello.rs 1  pub fn greet(name: &str) -> String {
641b253 2026-10-28 Bob Builder src/greet.rs 2      format!("Hello, {name}!")
f2374b5 2026-10-27 Ada Author  src/hello.rs 3  }
f2374b5 2026-10-27 Ada Author  src/hello.rs 4
6aa3aaf 2026-11-02 Ada Author  src/greet.rs 5  pub fn bye(name: &str) -> String {
6aa3aaf 2026-11-02 Ada Author  src/greet.rs 6      format!("Goodbye, {name}")
f2374b5 2026-10-27 Ada Author  src/hello.rs 7  }
```

The file is followed through its renames, under the repository's
`diff.renames`, as `git blame` follows it: a line written before the file was
moved is the commit's that wrote it. When some lines come from a time the file
had another path, a column says the path each line had there; a file that was
never moved has no such column.

Nothing runs `git blame`: the file is read and blamed in-process through
gitoxide, as the rest of the history is. The commits named are the ones git
names - the tests hold furca's blame to `git blame --porcelain`, line for line.

## Before a change

`REVISION` is anything git understands, so `abc123^` is the file as it was
before the change `abc123` made. To follow a line back, blame the commit before
the one that last changed it, under the path the file had there - the old one,
when that commit moved the file:

```console
$ furca blame 6aa3aaf^ -- src/greet.rs
f2374b5 2026-10-27 Ada Author  src/hello.rs 1  pub fn greet(name: &str) -> String {
641b253 2026-10-28 Bob Builder src/greet.rs 2      format!("Hello, {name}!")
f2374b5 2026-10-27 Ada Author  src/hello.rs 3  }
f2374b5 2026-10-27 Ada Author  src/hello.rs 4
f2374b5 2026-10-27 Ada Author  src/hello.rs 5  pub fn bye() -> &'static str {
f2374b5 2026-10-27 Ada Author  src/hello.rs 6      "Goodbye"
f2374b5 2026-10-27 Ada Author  src/hello.rs 7  }
```

Line 5 was `6aa3aaf`'s; before it, the line was the first commit's. With
`--json` each run of lines says its commit and, as `previous`, the path the file
had in that commit's parent - which is what the next step back blames, as
`previous` in `git blame --porcelain` says. The window's blame walks a line back
the same way, a key at a time ([the window](/furca/guides/reading-the-history/#a-files-history-and-blame)).

## What has no lines

A binary or a git LFS file has no lines to blame, and says so; an empty file
says it is empty. A commit with no file at the path - nothing there, a folder, a
submodule - is an error, exit status 2, rather than an empty blame:

```console
$ furca blame f2374b5 -- src/greet.rs
furca: f2374b5 has no file src/greet.rs
```

## JSON

```console
$ furca blame --json -- src/greet.rs
{
  "commit": "6aa3aaff12436eb98a606364fb04c3bbbe17525d",
  "path": "src/greet.rs",
  "content": { "kind": "text", "endings": "lf" },
  "text": "pub fn greet(name: &str) -> String {\n    format!(\"Hello, {name}!\")\n}\n\npub fn bye(name: &str) -> String {\n    format!(\"Goodbye, {name}\")\n}\n",
  "hunks": [
    {
      "lines": { "start": 0, "count": 1 },
      "commit": "f2374b5d44f586a1ad57dac3d504ffb7a362fc67",
      "path": "src/hello.rs",
      "origin": 0,
      "previous": null
    },
    {
      "lines": { "start": 1, "count": 1 },
      "commit": "641b253fcf69978caa5654461f5508544a9acaea",
      "path": "src/greet.rs",
      "origin": 1,
      "previous": "src/hello.rs"
    },
    …
  ],
  "commits": [
    {
      "id": "6aa3aaff12436eb98a606364fb04c3bbbe17525d",
      "parents": ["641b253fcf69978caa5654461f5508544a9acaea"],
      "author": { "name": "Ada Author", "email": "ada@example.com", "time": "2026-11-02T09:15:00+00:00", "seconds": 1793610900 },
      "committer": { "name": "Ada Author", "email": "ada@example.com", "time": "2026-11-02T09:15:00+00:00", "seconds": 1793610900 },
      "subject": "feat: say goodbye by name"
    },
    …
  ]
}
```

| Field | Meaning |
| --- | --- |
| `commit` | The commit the file was read at, as a full id. |
| `content` | What the file holds: `text` with how its lines end, `binary`, or `lfs`. Only text has hunks and `text`. |
| `text` | The file whole. Bytes that are not UTF-8 read as U+FFFD, which keeps every line where it was. |
| `hunks[].lines` | The lines of one run, counted from 0: together the runs cover every line once, in order. |
| `hunks[].commit` | The commit that last changed them: one of `commits`. |
| `hunks[].path` | The file's path in that commit - another one when the file was moved since. |
| `hunks[].origin` | The line, counted from 0, where the run starts in the file as that commit left it. |
| `hunks[].previous` | The file's path in that commit's first parent - the old one when the commit moved it - or `null` when the commit added the file. |
| `commits` | Each commit the runs name, once, newest first, as [log](/furca/reference/log/#json) prints them. |

## Options

| Option | Meaning |
| --- | --- |
| `-C, --repo <PATH>` | A path inside the repository. Defaults to `.`. |
| `REVISION` | The commit to read the file at: an id, a branch, a tag, `abc123^` for the file before a change. Defaults to `HEAD`. |
| `-- PATH` | The file, by its path in that commit. |
| `--json` | Print JSON instead of text. |
