---
title: checks
description: Show the CI runs on a commit, wait for them, read why one failed and start it again.
---

```sh
furca checks [REVISION] [--wait] [--rerun] [-C PATH] [--json]
```

Asks the forge the current branch's remote points at for the workflow runs on
a commit - `HEAD` unless a revision names another: an id, a branch, a tag.
For each workflow, event and branch or tag it shows the newest run, and under
them why each that did not end well did not:

```console
$ furca checks
CI on 4c3ea3f
  failed     ci.yml    push (main)  https://github.com/acme/app/actions/runs/101
  passed     docs.yml  push (main)  https://github.com/acme/app/actions/runs/102

ci.yml
  `ubuntu-latest` failed at `Test`
    test reads_a_folder ... FAILED
    failures:
    thread 'reads_a_folder' (36030) panicked at tests/read.rs:29:9:
    assertion `left == right` failed
      left: 2
     right: 3
    test result: FAILED. 83 passed; 1 failed; 0 ignored
    error: test failed, to rerun pass `--test read`

Red.
```

The job, the step and the lines of its log that say why: of what the failing
step printed, the ones that look like a reason, forty at most, and its last
lines when none does. GitHub shows a log only to a token.

A branch that follows no remote is read against `origin`. Which forge, and
which token it is asked with, is the same as for
[push](/furca/reference/push/#forges).

## A workflow with no run on the commit

A commit that only touches the docs goes past a workflow with `paths-ignore`, a
commit pushed together with others above it starts nothing, and `[skip ci]`
starts nothing either. The runs that are there can all be green while the tests
below are red. So furca reads the workflows of the commit, and for each that a
push to the branch starts and that has no run here it shows its last run on a
commit under this one:

```console
$ furca checks
CI on 4c3ea3f
  passed     docs.yml  push (main)                           https://github.com/acme/app/actions/runs/102
  failed     ci.yml    push (main), not here but on 1a2b3c4  https://github.com/acme/app/actions/runs/98

ci.yml
  `ubuntu-latest` failed at `Test`
    error: test failed, to rerun pass `--test read`

Not green: ci.yml has no run here and failed on 1a2b3c4.
```

A commit is no greener than that: one that failed, or is still running, keeps the
answer from being green. With `--wait` the run that is still going is waited for
too, once the commit's own are green. A workflow that never ran says `no run`,
and holds nothing up; one switched off on GitHub is not shown. Only GitHub is
asked about this.

## Waiting

`--wait` stays until every run has ended, or one has failed, and says each
change on standard error in a line. There is no need to ask in a loop:

```console
$ furca checks --wait
  ci         ci.yml running, docs.yml running
  ci         ci.yml running, docs.yml passed
  ci         ci.yml passed, docs.yml passed
CI on 4c3ea3f
  passed     ci.yml    push (main)  https://github.com/acme/app/actions/runs/101
  passed     docs.yml  push (main)  https://github.com/acme/app/actions/runs/102
Green.
```

What says nothing of the commit does not end the wait:

- **The connection breaks**, or the forge is down or has had enough questions
  for now. The question is asked again, after a pause that grows to five
  minutes, or when the forge said to come back. Eight silences in a row, about
  a quarter of an hour, end the wait with exit status `2`; so does a refusal -
  `401`, `403`, `404` - at once.
- **There is no machine.** GitHub cancels a job it finds no machine for within
  a quarter of an hour, and the run then reads as cancelled, or as failed when
  a job of its own sums up the others. furca calls it `no machine` and waits for
  it to be started again: ten minutes for the repository to do that by a
  workflow of its own, and then it asks for it itself, up to the sixth attempt.
  A job that failed on its own beside it is a failure all the same.
- **A newer push replaced the run.** A workflow whose `concurrency` has
  `cancel-in-progress` drops the run of the commit before, and that run reads as
  cancelled. The newer commit holds this one, so its run of the same workflow is
  waited for and shown in place of the cancelled one, with the commit it is on:

  ```text
    passed     audit.yml  push (main, newer 1a2b3c4)  https://github.com/acme/app/actions/runs/108
    passed     ci.yml     push (main)                 https://github.com/acme/app/actions/runs/101
  ```

  Without `--wait` it is shown as well. A run cancelled with nothing pushed
  since was cancelled by hand, and is not green. Only GitHub is asked about this.

The runs have five minutes to appear and two hours to finish; a run started
again has its two hours anew.

## Starting again

`--rerun` starts the jobs that failed, or had no machine, again; those that
passed stay as they are. With `--wait` it then waits for the outcome.

```console
$ furca checks --rerun --wait
  ci         ci.yml is started again
  ci         ci.yml running, docs.yml passed
```

It takes a token that can write to the repository's Actions. Forgejo has no
way to ask for this over its API.

## JSON

```console
$ furca checks --json
{
  "commit": "4c3ea3f…",
  "runs": [
    { "id": 101, "attempt": 1, "workflow": "ci.yml", "name": "CI", "event": "push", "reference": "main", "state": "failure", "url": "https://github.com/acme/app/actions/runs/101",
      "jobs": [ { "id": 7, "name": "ubuntu-latest", "state": "failure", "step": "Test", "url": "https://github.com/acme/app/actions/runs/101/job/7", "log": ["test reads_a_folder ... FAILED", "…"] } ] }
  ],
  "silent": [
    { "workflow": "docs.yml", "reference": "main", "commit": "1a2b3c4…",
      "last": { "id": 97, "attempt": 1, "workflow": "docs.yml", "name": "Docs", "event": "push", "reference": "main", "state": "success", "url": "https://github.com/acme/app/actions/runs/97", "jobs": [] } }
  ],
  "green": false
}
```

| Field | Meaning |
| --- | --- |
| `runs[].attempt` | Which time it runs: a run started again keeps its id. |
| `runs[].workflow` | The workflow's file name. |
| `runs[].reference` | The branch or tag the run was started for. |
| `runs[].state` | `pending`, `success`, `skipped`, `cancelled`, `dropped` - it had no machine - or `failure`. |
| `runs[].newer_commit` | The commit the run is on, when a newer push replaced the run on the one asked about; absent otherwise. |
| `runs[].jobs[]` | The jobs that did not end well; empty for a run that did, and on Forgejo. |
| `runs[].jobs[].step` | The step the job failed at, or `null`. |
| `runs[].jobs[].log` | The lines of its log that say why, for the first four jobs that failed. |
| `silent[]` | The workflows that a push to the branch starts and that have [no run on the commit](#a-workflow-with-no-run-on-the-commit). |
| `silent[].commit` | The commit under this one that the workflow last ran on, or `null`. |
| `silent[].last` | That run, in the shape of `runs[]`, or `null`. |
| `green` | At least one run, every run ended, and none failed, was cancelled by hand or had no machine - and neither did the last run of a silent workflow. |

## Exit status

`0` when the commit is green, `1` when it is not - a run failed, had no
machine, is still going, or there are none, or a workflow with no run here is not
green below - and `2` when the forge could not
be asked. `--rerun` without `--wait` is `0` once the runs are started.

## Options

| Option | Meaning |
| --- | --- |
| `REVISION` | The commit to read. Defaults to `HEAD`. |
| `--wait` | Wait until every run has ended or one has failed. |
| `--rerun` | Start the jobs that failed, or had no machine, again. |
| `-C, --repo <PATH>` | A path inside the repository. Defaults to `.`. |
| `--json` | Print JSON instead of text. |

## Related

- [push](/furca/reference/push/) - push, then wait for these runs.
- [release](/furca/reference/release/) - a release waits for its CI the same way.
