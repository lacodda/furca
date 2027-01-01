#!/bin/sh
# The furca window's installer for macOS (Apple silicon) and Linux (x86_64):
#   curl -fsSL https://raw.githubusercontent.com/lacodda/furca/main/tools/install-window.sh | sh
#
# Installs - or updates - the window for the current user, and puts
# `furca-desktop` on the command line. The command line `furca` is installed
# apart, by install.sh.
set -eu

REPO="lacodda/furca"

case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) PLATFORM="linux" ;;
    Darwin-arm64) PLATFORM="macos" ;;
    # Git Bash, MSYS2 and Cygwin run this script happily on Windows, where it
    # has no business being: the Windows build is installed by
    # install-window.ps1. Saying so beats the generic "no build" dead end, since
    # a Windows release does exist - just not for this installer.
    MINGW*|MSYS*|CYGWIN*)
        echo "This is the macOS/Linux installer, but you are on Windows ($(uname -s))." >&2
        echo "Install with PowerShell instead:" >&2
        echo "  irm https://raw.githubusercontent.com/$REPO/main/tools/install-window.ps1 | iex" >&2
        exit 1
        ;;
    *)
        echo "No build of the furca window for $(uname -s)/$(uname -m); build it from source:" >&2
        echo "  https://github.com/$REPO/blob/main/CONTRIBUTING.md" >&2
        exit 1
        ;;
esac

# Where the releases are: GitHub's page of them, unless FURCA_RELEASES names
# another - a mirror, or the test that serves a release from the machine it runs
# on.
RELEASES="${FURCA_RELEASES:-https://github.com/$REPO/releases}"

# The tag comes from the /releases/latest redirect rather than the REST API:
# unauthenticated API calls are capped at 60 per hour per IP, and an installer
# that fails because someone else on the same address ran it is no installer.
# FURCA_VERSION pins a specific release.
TAG="${FURCA_VERSION:-}"
if [ -z "$TAG" ]; then
    LOCATION=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$RELEASES/latest" || true)
    TAG="${LOCATION##*/}"
fi
case "$TAG" in
    v[0-9]*) ;;
    *)
        echo "Cannot resolve the latest release of $REPO - set FURCA_VERSION to a release tag (vX.Y.Z)" >&2
        exit 1
        ;;
esac
VERSION="${TAG#v}"

# An open window may be halfway through a commit, and replacing the program under
# it would mean closing it. That is the person's to do, not ours.
if pgrep -x furca-desktop >/dev/null 2>&1 || pgrep -f 'Furca\.AppImage' >/dev/null 2>&1; then
    echo "The furca window is open - close it, and run the installer again" >&2
    exit 1
fi

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
BIN_DIR="$HOME/.local/bin"

# To a file and not into tar: a transfer that broke is asked for again whole.
fetch() {
    echo "Downloading $RELEASES/download/$TAG/$1"
    curl -fsSL --retry 3 -o "$TMP/$1" "$RELEASES/download/$TAG/$1"
}

if [ "$PLATFORM" = "macos" ]; then
    FILE="Furca_${VERSION}_aarch64.app.tar.gz"
    fetch "$FILE"
    tar xzf "$TMP/$FILE" -C "$TMP"
    [ -d "$TMP/Furca.app" ] || { echo "The archive did not contain Furca.app" >&2; exit 1; }
    APPS="$HOME/Applications"
    mkdir -p "$APPS"
    # Replaced whole rather than merged: files a new version dropped must not
    # linger inside the bundle.
    rm -rf "$APPS/Furca.app"
    mv "$TMP/Furca.app" "$APPS/Furca.app"
    # The build is not notarised; downloaded by curl it carries no quarantine
    # mark, but a copy fetched by a browser earlier might.
    xattr -dr com.apple.quarantine "$APPS/Furca.app" 2>/dev/null || true
    INSTALLED=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APPS/Furca.app/Contents/Info.plist")
    if [ "$INSTALLED" != "$VERSION" ]; then
        echo "Installed $APPS/Furca.app, but it is version $INSTALLED rather than $VERSION" >&2
        exit 1
    fi
    PROGRAM="$APPS/Furca.app/Contents/MacOS/furca-desktop"
    WHERE="$APPS/Furca.app"
else
    DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
    FILE="Furca_${VERSION}_amd64.AppImage"
    fetch "$FILE"
    PLACE="$DATA/furca"
    mkdir -p "$PLACE"
    install -m 755 "$TMP/$FILE" "$PLACE/Furca.AppImage"
    PROGRAM="$PLACE/Furca.AppImage"
    WHERE="$PROGRAM"

    # A launcher entry, so the window is in the applications menu. The picture
    # is fetched beside it, and a menu without one still opens the program.
    mkdir -p "$DATA/applications" "$DATA/icons/hicolor/512x512/apps"
    curl -fsSL -o "$DATA/icons/hicolor/512x512/apps/furca.png" \
        "https://raw.githubusercontent.com/$REPO/$TAG/src-tauri/icons/icon.png" 2>/dev/null || true
    cat > "$DATA/applications/furca.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Furca
Comment=A fast git client that stays out of your way.
Exec="$PROGRAM" %F
Icon=furca
Terminal=false
Categories=Development;RevisionControl;
EOF
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$DATA/applications" >/dev/null 2>&1 || true
    fi
fi

# A link to the program rather than a copy, so the next update cannot leave it
# behind.
mkdir -p "$BIN_DIR"
ln -sf "$PROGRAM" "$BIN_DIR/furca-desktop"
echo "Installed the furca window $TAG to $WHERE"
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) echo "Note: add $BIN_DIR to your PATH to start it as furca-desktop." ;;
esac
if [ "$PLATFORM" = "linux" ]; then
    # Many distributions no longer ship the FUSE 2 library an AppImage mounts
    # itself with. Looked for as a file: `ldconfig` is often outside a user's
    # PATH, and its absence is not the library's.
    FUSE=""
    for lib in /lib/libfuse.so.2* /lib64/libfuse.so.2* /usr/lib/libfuse.so.2* /usr/lib64/libfuse.so.2* \
        /lib/*-linux-gnu/libfuse.so.2* /usr/lib/*-linux-gnu/libfuse.so.2*; do
        [ -e "$lib" ] && FUSE="$lib" && break
    done
    if [ -z "$FUSE" ]; then
        echo "Note: the window needs FUSE 2 to start (Debian/Ubuntu: sudo apt install libfuse2)."
    fi
fi
