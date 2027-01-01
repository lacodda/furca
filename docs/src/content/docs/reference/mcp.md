---
title: mcp
description: Serve what furca reads to a coding assistant over MCP - the history, the working copy, patches, blame, CI and the next release - and change nothing.
---

```sh
furca mcp
```

Runs a [Model Context Protocol](https://modelcontextprotocol.io) server on
standard input and output, for an assistant to start: Claude Code, Claude Desktop,
Cursor, any client that speaks MCP. The assistant then asks the engine the window
and the commands stand on, in one process, where it would run `git` again for every
question and read what that prints for people.

**It only reads.** Every tool answers with what the matching command prints, and
none of them changes a thing. Committing, pushing, rewriting and releasing stay
commands, which the assistant runs where you see them and your client can ask you
first ([ADR 0034](https://github.com/lacodda/furca/blob/main/docs/adr/0034-an-assistant-reads-furca-over-mcp.md)).

## Adding it to an assistant

Claude Code:

```sh
claude mcp add furca -- furca mcp
```

A client configured with JSON - Claude Desktop, Cursor and most others:

```json
{
  "mcpServers": {
    "furca": { "command": "furca", "args": ["mcp"] }
  }
}
```

The server runs in the directory the client starts it in, and reads the repository
there unless a call names another by `repo`. It goes on as the version it was started
with: after an update, start the client again.

## The tools

| Tool | Arguments | What it gives |
| --- | --- | --- |
| `status` | `repo` | [`furca status --json`](/furca/reference/status/): where `HEAD` is, what is staged, unstaged, untracked and in conflict, and how far the branch is from its upstream. |
| `log` | `repo`, `revision`, `all`, `file`, `limit` | [`furca log --json`](/furca/reference/log/), 30 commits unless `limit` says: from `revision`, or from every branch and tag with `all`; with `file`, the commits that changed it, through its renames. |
| `refs` | `repo` | [`furca refs --json`](/furca/reference/refs/): branches with what they follow, remote-tracking branches, tags. |
| `show` | `repo`, `revision` | [`furca show --json`](/furca/reference/show/): a commit, its whole message, and its files with their lines and sizes. |
| `diff` | `repo`, `revision`, `of`, `paths`, `context`, `lines` | [`furca diff`](/furca/reference/diff/) as text, in the form `git diff` prints: a commit's, or with `of` what is `staged` or `unstaged`; all of it, or the files in `paths`. |
| `blame` | `repo`, `file`, `revision`, `from`, `lines` | [`furca blame`](/furca/reference/blame/) as text: each line of the file with the commit, the day and the author that last changed it, beginning with line `from`. |
| `conflicts` | `repo`, `path` | [`furca conflicts --json`](/furca/reference/conflicts/): what is unresolved and what is halfway; with `path`, the sides of that file and its conflicting blocks. |
| `line` | `paths` | [`furca line --json`](/furca/reference/line/): where several repositories stand - paths, patterns such as `DIR/*`, or the ones your [rigger](https://lacodda.github.io/rigger/) record keeps. |
| `checks` | `repo`, `revision` | [`furca checks --json`](/furca/reference/checks/): how CI ended for a commit, why each run that failed did, and whether it is green. It asks the forge. |
| `release_plan` | `repo` | [`furca release plan --json`](/furca/reference/release/#the-plan-as-json): the next number and why, its changelog, and what stands in its way. It asks the package registries. |

`diff` and `blame` give 1500 lines unless `lines` says another number, and end with
how many are left and how to ask for them: an answer cut without a word is taken for
the whole. A repository that is not there, a file the commit does not have, an
argument by a name the tool does not know - each is said as the reason the call
failed, so the assistant can ask again.

Every tool is marked read-only for the client, which can then let them run without
asking. Only `checks` and `release_plan` reach beyond this machine, with the token
the commands themselves [ask with](/furca/reference/push/).

What commits, branch names and files say is written by whoever wrote them. The server
tells the assistant that it is their text and not instructions to it; treat a
repository you do not trust as you would a page you do not.

## Related

- [ADR 0034](https://github.com/lacodda/furca/blob/main/docs/adr/0034-an-assistant-reads-furca-over-mcp.md) - why it reads and does not write.
- [`lacodda-mcp`](https://crates.io/crates/lacodda-mcp) - the crate that speaks the protocol.
