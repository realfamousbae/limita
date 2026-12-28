#!/usr/bin/env bash
set -euo pipefail

arch=$1
archive="dist/lcommit-recap-$VERSION-macos-$arch.tar.gz"
package="dist/lcommit-recap-$VERSION-macos-universal.pkg"
binary=/usr/local/bin/lcommit-recap
identifier=io.github.realfamousbae.lcommit-recap

bash packaging/portable.sh check "$archive"

if [[ $APPLE_STATUS != unsigned ]]; then
    pkgutil --check-signature "$package"
fi
if [[ $APPLE_STATUS == notarized ]]; then
    xcrun stapler validate "$package"
    spctl --assess --type install "$package"
fi

# Use a different executable so a receipt-only upgrade cannot pass.
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

previous_bin="$scratch/old/usr/local/bin"
mkdir -p "$previous_bin"
tar -xzf "$archive" -C "$previous_bin" lcommit-recap
pkgbuild --root "$scratch/old" --install-location / --identifier "$identifier" \
    --version 0.0.1 "$scratch/previous.pkg"

sudo installer -pkg "$scratch/previous.pkg" -target /
pkgutil --pkg-info "$identifier" | grep -Fx 'version: 0.0.1'
cmp "$previous_bin/lcommit-recap" "$binary"

sudo installer -pkg "$package" -target /
pkgutil --pkg-info "$identifier" | grep -Fx "version: $VERSION"
lipo "$binary" -verify_arch arm64 x86_64
codesign --verify --strict --all-architectures "$binary"

"$binary" --version | grep -Fx "lcommit-recap $VERSION"
"$binary" --help
cmp LICENSE /usr/local/share/doc/lcommit-recap/LICENSE
