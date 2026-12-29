# 0031 — The list of channels is on the latest stable release

Date: 2026-12-29
Status: Accepted.

## Context

A product with early builds has two kinds of users, and its updater has to know what is new for each. A forge has an address for the latest stable release and none for the latest early one: that takes reading the list of releases, which GitHub gives sixty times an hour to an address without a token - one office behind one router uses that up. Every product of the line would also write its own reading of it, and its own idea of what follows an early build once the version it led to is out.

## Decision

A file, `channels.json`, says which version each channel offers now, and it is made by the engine that puts releases out:

```json
{
  "format": 1,
  "project": "app",
  "channels": {
    "stable": { "version": "1.9.0", "tag": "v1.9.0", "page": "https://…/releases/tag/v1.9.0" },
    "alpha": { "version": "2.0.0-alpha.3", "tag": "v2.0.0-alpha.3", "page": "https://…/releases/tag/v2.0.0-alpha.3" }
  }
}
```

- **It is on the page of the latest stable release**, where a forge keeps one address for it: `/releases/latest/download/channels.json`. No server, no branch of generated files, no question that is counted.
- **`alpha` is the newest version of either line.** An early build, until the version it leads to is out, and that version from then on. Nobody is left on an early build that has been overtaken.
- **It is made from what is out, never edited.** Each release makes it anew from the forge's own list, so a release deleted by hand or a page marked early afterwards is right in it the next time.
- **A project asks for it by listing it** among the files of its page, `[page] assets`. A run puts it out after the publish, and `verify` reads it the way a product does.
- **A new list comes in beside the old one** and takes its name once it is whole, so the moment without a list is two short requests and not an upload.

## Consequences

**Positive.** An updater reads one small file and compares one number. The rule on what follows an early build is written once.

**Negative.** An early build changes a file on the page of a stable release, after that release is out. A repository with GitHub's immutable releases switched on refuses it. Until a project's first stable release there is no page to put the list on.
