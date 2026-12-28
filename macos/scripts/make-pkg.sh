#!/bin/bash
# Packages Limita as build/Limita-<version>.pkg, the installer for new users: the app in
# /Applications and the `limita` command in /usr/local/bin.
#
#     scripts/make-pkg.sh [path/to/Limita.app]     builds the app when none is given
set -euo pipefail

SCRIPTS="$(cd "$(dirname "$0")" && pwd)"
INSTALLER="$SCRIPTS/../installer"
APP="${1:-$("$SCRIPTS/build-app.sh")}"
OUT="$SCRIPTS/../build"
VERSION="$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$APP/Contents/Info.plist")"
PKG="$OUT/Limita-$VERSION.pkg"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/limita-pkg.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/root/Applications" "$OUT"
ditto "$APP" "$WORK/root/Applications/Limita.app"

# Otherwise the installer looks for another copy of Limita and updates that one instead,
# for example a developer's build folder.
pkgbuild --analyze --root "$WORK/root" "$WORK/components.plist" >/dev/null
/usr/libexec/PlistBuddy -c 'Set :0:BundleIsRelocatable false' "$WORK/components.plist"

pkgbuild --root "$WORK/root" --component-plist "$WORK/components.plist" --install-location / \
    --ownership recommended --scripts "$INSTALLER/scripts" \
    --identifier com.limita.app.pkg --version "$VERSION" "$WORK/Limita.pkg" >/dev/null
productbuild --distribution "$INSTALLER/distribution.xml" --resources "$INSTALLER/resources" \
    --package-path "$WORK" "$PKG" >/dev/null
echo "$PKG"
