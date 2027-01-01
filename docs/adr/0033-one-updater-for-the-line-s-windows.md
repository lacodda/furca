# 0033 — One updater for the line's windows

Date: 2027-01-01
Status: Accepted.

## Context

The window has gone without installers since v0.7: nobody could install it but by building it. Put out as they are, they would bring the next problem with them - a window that somebody installed in January is the January one until they think of it. So it has to hear of a newer version and put it in place.

Several windows of the line need the same: whether a newer version is out on the channel somebody chose, what every version on the way brings, an installer brought down and held to its signature, a restart. Written in each, it is written differently in each, and the part that fails is the one nobody sees failing: an updater that is broken is found out by the release after it, on every machine that has it.

And it has two halves. What a product reads - `channels.json`, `latest.json` - is written where releases are made, and that is furca too.

## Decision

**The updater is a crate of its own, `lacodda-update`, in this repository.** furca's window is its first user; the others take it from crates.io. It has its own version: a crate other products depend on must not make them move because furca shipped. It is built on `tauri-plugin-updater`, which knows how each system replaces a program, and adds what that leaves to everybody: the channels, a look once a day, the notes of every version on the way, what this copy can and cannot do by itself, refusals in words.

**`latest.json` is written by the release engine**, `furca release feed`, from `[updates]` in `release.toml`. It is refused, every problem at once, unless each bundle is there and carries a signature made with the key the product is built with, for this very version. What a product would refuse is refused before the release goes out. One test reads with the crate what the engine writes.

**Nothing is installed unasked.** The window looks once a day, and that can be turned off; a newer version is a number in the status line, and a press is what installs it.

**The signature covers the version.** An old installer is truly signed, and offering it under a new number would put its old faults back. The updater takes an installer only for the version it was signed as.

**Without a key nothing replaces itself.** The public half of the key is compiled into the program. Until there is one, and for a copy that was not put where it is by its installer, the window says that a newer version is out and shows the command that installs it.

**A way back is made before the first early build.** The crate has the program copy what it keeps, and without the copy there is no update. Where the person runs the command themselves, the copy is made before the command is shown - nobody comes back to the window in between - and the command names the early build, since an installer left to itself brings the newest finished version.

**What goes out is what can be updated**: the per-user setup on Windows, the AppImage on Linux, the application itself on macOS. An `.msi` installs for the whole machine and needs an administrator; a `.deb`, an `.rpm` and a disk image are replaced by nobody but the person. Each has a one-line install script, which is also the command shown above.

**The key is used in one job of CI and nowhere else**, after the jobs that run what every dependency brings.

## Consequences

**Positive.** A product gets updates with a table in its `release.toml`, a crate and its own dialogs. A mistake in the feed stops a release instead of a product.

**Negative.** The crate follows Tauri's majors, and so does everybody who takes it. macOS applications are signed without a name and not notarised: the script installs them, a browser's download is stopped by Gatekeeper. An AppImage runs on systems no older than the one it was built on.
