#!/bin/bash
# Packages Limita as build/Limita-<version>.dmg plus its .sig. Nobody opens this file by
# hand: every installed Limita updates itself from it, so its name must stay as it is.
# New users get the PKG from make-pkg.sh.
#
#     scripts/make-dmg.sh [path/to/Limita.app]     builds the app when none is given
set -euo pipefail

SCRIPTS="$(cd "$(dirname "$0")" && pwd)"
APP="${1:-$("$SCRIPTS/build-app.sh")}"
OUT="$SCRIPTS/../build"
VERSION="$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$APP/Contents/Info.plist")"
DMG="$OUT/Limita-$VERSION.dmg"

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/limita-dmg.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
ditto "$APP" "$STAGE/Limita.app"
mkdir -p "$OUT"
hdiutil create -srcfolder "$STAGE" -volname "Limita $VERSION" -fs HFS+ -format UDZO -imagekey zlib-level=9 -ov "$DMG" -quiet

# The updater only offers a release whose DMG is signed.
if [ -f "${LIMITA_SIGNING_KEY:-$HOME/.limita-signing/macos-ed25519.key}" ]; then
    "$SCRIPTS/sign-update.sh" "$DMG" >/dev/null
else
    echo "warning: no signing key, $DMG.sig not written; the updater will not offer this DMG" >&2
fi
echo "$DMG"
