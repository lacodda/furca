# 0030 — A number is the next free one, and `next` puts out early builds

Date: 2026-12-29
Status: Accepted. Amends ADR 0006: a stage whose number cannot be used no longer stops a release.

## Context

The plan took the number from the record's stage and judged it: taken, leaving a hole, too small for the commits - each was a refusal. The owner's record plans several versions ahead, though, and each refusal turned out to mean the same thing by hand: rename the stage to the next free number and start again. When two or three assembled versions waited for one release, a script joined them in the record first. The number was never in doubt; only the record's idea of it was out of date.

Beside the stable line a milestone is now built on a branch of its own, `next`, and its builds go to whoever asks for them. Nothing in the engine knew of it. A pre-release tag was skipped when looking for the last release, but the plan on `next` still proposed a stable number, moved the installation examples in the README, asked the registries, and would have installed an unfinished build over the owner's working one.

## Decision

**The number is the next free one, always.** The record says how big the step is and what goes out; when its number can be used it is used, and when it cannot - it is out already, a stage before it never went out, the commits hold more than it says - the release takes the next free number of the bigger of the two steps. The plan says so as a warning. Once the release is out, the record's stage is given that number.

**Assembled versions go out together.** What is built is on the branch, so a release carries it whether it says so or not. The plan lists every stage the record holds as assembled, the release has the first one's number, and the record is told that the others are part of it.

**On the branch `next` a release is an early build**, `2.0.0-alpha.3`: the next number of the milestone the tags before it, the files or the record name, or of the next major version when nothing does.

- Its page is marked as a pre-release, and `verify` checks that both ways: an early build offered as the latest release is a mistake, and so is a stable one offered to nobody.
- It goes to no registry. A number there cannot be taken back, and `latest` would move. A publish workflow whose filter would take the tag fails the plan.
- It leaves the texts at the stable release, installs nothing, deploys nothing and closes no stage of the record.
- Its changelog section tells what neither the last early build nor the last stable release has told.
- Its page is not held to files for macOS: those machines are few, and a stable release is checked on them.

The branch's name is a constant. A key in `release.toml` would be refused by every reader older than it, and there is one line that has such a branch.

**A crate nobody can take may count for itself.** On the first real `next` a private member of a workspace, `publish = false`, stood at `0.1.0` beside a product at `2.0.0-alpha.2`. Where the root is a package, a member with another version is a forgotten bump, unless it cannot go out at all.

## Consequences

**Positive.** A release is never stopped over a number again, and the record follows what went out rather than the other way round. An early build is one command, the same as a stable release.

**Negative.** A number in the record is a plan, not a promise: whoever wrote `v0.8.0` in a text before its release may find it out as `v0.7.0`. The plan's `texts` check names such a version as a later one. A second milestone built at the same time would need a second branch, and there is no name for it.
