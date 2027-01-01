# 0034 — An assistant reads furca over MCP, and does not write

Date: 2027-01-01
Status: Accepted. Amends ADR 0002: the third door is `furca mcp`, a command of the CLI.

## Context

The plan has had an MCP server as the third door onto the engine since ADR 0002. Assistants already work with git by running it: a process a question, and answers written for people. They read `furca ... --json` no differently from `git`. What a server adds is that the repository is asked by one process, that arguments have a schema, and that a client can tell a tool that reads from one that changes.

The line has a crate for the protocol, `lacodda-mcp`, which its other servers stand on.

## Decision

**`furca mcp` serves ten tools, and all of them read.** Each answers with what the matching command prints with `--json`, from the same function: there is no second shape to keep in step. `diff` and `blame` answer with text, because a patch written as JSON is several times as long and says nothing more.

**Nothing that changes a repository is a tool.** A commit, a push, a rebase and a release are already commands an assistant can run, where the person sees the words of the command and the client asks about it by its own rules. A tool named `push` would take them out of that, for no gain: what it saves is the reading of a few lines of output.

**An answer that was cut says so,** with the count of what is left and the argument that asks for it.

**It is a subcommand, `furca mcp`,** as in the other programs of the line, and not a flag.

## Consequences

- A new reading command is a tool by one line in the list and one in the match, and a row on the page, which a test asks for.
- The server goes on as the version it was started with. For a server that only reads this costs an old answer and no harm; handing calls to a newer program, as rigger's does, can come with the crate.
- What a repository says reaches the assistant as data. The server says so in its instructions, and can promise no more than that.
