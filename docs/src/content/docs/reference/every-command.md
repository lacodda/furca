---
title: What every command shares
description: The repository a command reads, JSON output, exit status, and where credentials come from - the same for every furca command.
---

## The repository

A command reads the repository around the directory you are in, walking up through the
parents as `git` does. `-C PATH` reads another one without going there; the path may be
anywhere inside it.

```sh
furca status -C ~/code/ledger
```

[line](/furca/reference/line/) is the exception: it reads several repositories, named
as arguments.

## Output

Text is for people, and may change between versions. For a script or an assistant every
command that answers with data takes `--json` and prints one document on standard
output; each command's page lists its fields. A field may be added in any version; before
1.0 the changelog says when one is renamed or removed.

What is said along the way - the steps of a release, the progress of a fetch - goes to
standard error, so a pipe gets the answer alone. An assistant that would ask many
questions in a row is better served by [`furca mcp`](/furca/reference/mcp/).

## Exit status

| Code | Meaning |
| --- | --- |
| `0` | It did what was asked, or the answer is yes. |
| `1` | It could answer, and the answer is no: a release plan with something in its way, a run that stopped, CI that is not green, a repository with work not pushed. |
| `2` | It could not do it or could not answer: git refused, there is no repository, the arguments make no sense. |

The pages say what `1` and `2` mean for each command.

## Credentials

furca keeps none of its own. Whatever talks to a remote runs your `git`, with its
credential helper and your ssh agent, and without a terminal to ask at: a credential
that is missing fails at once instead of waiting for input nobody gives.

What a forge is asked beyond git - how CI went, the page of a release - uses a token
of the forge: which one, and what works without it, is on the page of
[push](/furca/reference/push/#forges).
