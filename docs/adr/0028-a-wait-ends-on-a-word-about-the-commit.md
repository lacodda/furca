# 0028 — A wait ends on a word about the commit

Date: 2026-12-29
Status: Accepted.

## Context

A release waits for CI for the better part of an hour, and then for a publish. It ended on the first question that got no answer: one broken TLS connection, and `furca release run` said "GitHub did not answer" with everything green behind it. It also ended when GitHub had no machine. A job that waits a quarter of an hour for one is cancelled, the run reads as cancelled - or as failed, when a job of its own sums up the others - and the engine called that a red CI. On one day in December that happened to two releases twice each, and to an ordinary push of this repository.

What a failure was took a browser or a second tool. `furca checks` said `failed` and an address; which job, which step and which line were asked for with `gh run view --log-failed`, hundreds of times a month.

## Decision

- **Only a word about the commit ends a wait.** A question with no answer is asked again. `Unanswered` says whether the trouble passes: a connection that breaks, a timeout, `408`, `429`, `5xx` and a spent rate limit do; `401`, `403` and `404` are answers. The pause doubles from the pace of the wait to five minutes, or is what the forge said; eight silences in a row end it.
- **Patience is put on from outside.** `Patient` wraps a forge, the registries or the web and is one of them itself, so every question a run asks after its commit is asked this way and no step has to know. git goes to a remote through the same patience when it lost the way there (`Error::lost_the_remote`) and not when it was told no. What only shows an address - the links of a manifest - gets a minute, not a quarter of an hour.
- **A run with no machine is a state of its own**, `dropped`: neither green nor red. GitHub says it in one place, a note on the job - "not acquired by Runner" - so that is read, and only for a job no machine took up. A run is dropped when nothing in it failed on its own: a job queued after the machines were given up, which sums up the rest or waited for them, did not.
- **It is waited for.** The repository has ten minutes to start the run again by a workflow of its own; then the wait asks for it, up to the sixth attempt. An attempt that begins has its whole time before it.
- **Why a job failed is read where the failure is told**: in `furca checks`, in `push --wait-ci` and in the step a release stopped at. The lines come from the step that failed, picked by the words compilers, test runners and package managers begin a reason with; the end of the log when there are none. Forty lines at most, of the first four jobs.

## Consequences

**Positive.** A release is not carried on by hand after a broken connection or an hour without machines. An assistant asks once, and gets the reason with the answer.

**Negative.** A forge that is really gone is noticed after a quarter of an hour, not at once. Picking lines out of a log is a guess: a tool that words its failures in its own way shows only the end of its log. Forgejo tells nothing of its jobs over the API this reads, so there a run with no machine still reads as it did.
