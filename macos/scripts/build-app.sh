#!/bin/bash
# Builds Limita.app in Release for both architectures and prints its path.
set -euo pipefail

cd "$(dirname "$0")/.."
# Built outside the project folder: codesign rejects extended attributes that
# files there can pick up.
BUILD="${TMPDIR:-/tmp}/limita-release"
# Coverage off on the command line, which beats scheme and project: an instrumented
# binary writes default.profraw into every folder Claude Code runs the status line in.
xcodebuild -project Limita.xcodeproj -scheme Limita -configuration Release \
    -destination 'generic/platform=macOS' -derivedDataPath "$BUILD/DerivedData" build -quiet \
    ENABLE_CODE_COVERAGE=NO CLANG_COVERAGE_MAPPING=NO >&2
APP="$BUILD/DerivedData/Build/Products/Release/Limita.app"
codesign --verify --deep --strict "$APP" >&2
for binary in "$APP/Contents/MacOS/Limita" "$APP/Contents/Helpers/limita"; do
    lipo "$binary" -verify_arch arm64 x86_64
done
echo "$APP"
