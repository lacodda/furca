# 0032 — furca goes out in the run that checked it

Date: 2026-12-29
Status: Accepted. Amends ADR 0007 for furca's own repository: the tag is set by CI.

## Context

A release of furca was checked by one workflow and built by another. CI ran on the release commit for about half an hour, macOS included; then the tag started `release.yml`, which built the same commit again and measured its budgets again on the same three systems. What was measured on the page was not what had been checked, and a release waited for the scarce macOS machines twice. In December that was twenty hours one day. Every push stood in that queue as well, for a check that mostly told nothing new.

Two repositories of the line had already moved the release into the checking run, each with a script of its own that says whether a commit is a release.

## Decision

**One pass.** `ci.yml` checks a commit, and on a release commit it also builds the CLI's archives, takes the measurements it has just made, lays out the page as a draft, compares every file's digest with what was built, tags the commit and puts the page out. `release.yml` is gone. `publish.yml` stays a workflow of its own - crates.io trusts that file - and is started by name, since a tag pushed with a workflow's token starts nothing.

**furca says whether a release is due**, with `furca release due`, so the rule is written once: a number without a tag, a release commit that says it, and nothing of the next version since. furca's own CI builds the command from the commit it checks, and only when the number is new; other repositories use the released action.

**macOS is for releases, the daily run, and whoever asks.** An ordinary push is checked on Linux and Windows. What does not measure or install runs on GitHub's Intel machines, which are free, and on the arm64 ones when it is started again and once a day.

**A run that lost its machine is started again by GitHub.** `rerun.yml` reads why a run ended; when every job that failed was dropped for want of a machine, it starts them again after five minutes, up to five times. Nobody's computer has to be on for a release to go out.

**A run on a branch is never cut short** by the next push: it may be a release.

## Consequences

**Positive.** A release takes one wait instead of two, and the page carries the very build and the very numbers that passed. `furca release run` on the owner's machine only starts it and proves the end of it; closed halfway, the release still goes out.

**Negative.** A push that breaks macOS alone is seen the next morning or at the release, not at once. A release with a red check has to be mended by a commit on top; the tag was never there to begin with, so nothing is taken back.
