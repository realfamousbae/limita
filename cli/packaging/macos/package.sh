#!/usr/bin/env bash
set -euo pipefail
umask 022

scratch=$(mktemp -d "$RUNNER_TEMP/lcommit.XXXXXXXX")
keychain="$scratch/signing.keychain-db"

identifier=io.github.realfamousbae.lcommit-recap
package="dist/lcommit-recap-$VERSION-macos-universal.pkg"
status=unsigned

cleanup() {
    if [[ -f $keychain ]]; then
        security delete-keychain "$keychain" || true
    fi
    rm -rf "$scratch"
}
trap cleanup EXIT

prepare_signing() {
    if [[ -z $APPLE_CERTIFICATES_P12 && -z $APPLE_CERTIFICATES_PASSWORD &&
          -z $APPLE_APPLICATION_IDENTITY && -z $APPLE_INSTALLER_IDENTITY ]]; then
        return 0
    fi

    : "${APPLE_CERTIFICATES_P12:?Missing certificate bundle}"
    : "${APPLE_CERTIFICATES_PASSWORD:?Missing certificate password}"
    : "${APPLE_APPLICATION_IDENTITY:?Missing Developer ID Application identity}"
    : "${APPLE_INSTALLER_IDENTITY:?Missing Developer ID Installer identity}"

    local password
    local certificates="$scratch/identities.p12"
    password=$(openssl rand -hex 32)
    printf '%s' "$APPLE_CERTIFICATES_P12" | base64 -D > "$certificates"

    security create-keychain -p "$password" "$keychain"
    security unlock-keychain -p "$password" "$keychain"
    security import "$certificates" -k "$keychain" -P "$APPLE_CERTIFICATES_PASSWORD" \
        -T /usr/bin/codesign -T /usr/bin/productbuild -T /usr/bin/productsign
    security set-key-partition-list -S apple-tool:,apple:,codesign: \
        -s -k "$password" "$keychain" > /dev/null
    status=signed
}

sign_executable() {
    local binary=$1
    if [[ $status == signed ]]; then
        codesign --force --timestamp --options runtime --identifier "$identifier" \
            --keychain "$keychain" --sign "$APPLE_APPLICATION_IDENTITY" "$binary"
    else
        # The ARM slice needs a valid local code signature even in CI.
        codesign --force --timestamp=none --identifier "$identifier" --sign - "$binary"
    fi
    codesign --verify --strict --all-architectures "$binary"
}

package_portable() {
    local arch=$1
    local source_dir="incoming/native-macos-$arch/portable"
    local archive="dist/lcommit-recap-$VERSION-macos-$arch.tar.gz"

    chmod 755 "$source_dir/lcommit-recap"
    sign_executable "$source_dir/lcommit-recap"
    bash packaging/portable.sh create "$archive" "$source_dir"
}

assemble_payload() {
    local prefix="$scratch/payload/usr/local"
    local docs="$prefix/share/doc/lcommit-recap"
    local binary="$prefix/bin/lcommit-recap"

    mkdir -p "$prefix/bin" "$docs"
    install -m 644 LICENSE THIRD_PARTY_NOTICES.md README.md README.en.md "$docs/"

    lipo -create incoming/native-macos-{arm64,x64}/pkg/lcommit-recap -output "$binary"
    chmod 755 "$binary"
    lipo "$binary" -verify_arch arm64 x86_64
    sign_executable "$binary"
}

build_installer() {
    pkgbuild --root "$scratch/payload" --ownership recommended --install-location / \
        --identifier "$identifier" --version "$VERSION" "$scratch/cli.pkg"

    cp -R packaging/macos/resources "$scratch/resources"
    cp LICENSE "$scratch/resources/LICENSE.txt"

    local product=(
        productbuild --distribution packaging/macos/distribution.xml
        --package-path "$scratch" --resources "$scratch/resources"
    )
    if [[ $status == signed ]]; then
        product+=(--sign "$APPLE_INSTALLER_IDENTITY" --keychain "$keychain" --timestamp)
    fi
    "${product[@]}" "$package"
}

notarize_installer() {
    if [[ -z $APPLE_NOTARY_KEY && -z $APPLE_NOTARY_KEY_ID && -z $APPLE_NOTARY_ISSUER ]]; then
        return 0
    fi

    if [[ $status != signed ]]; then
        echo 'Notarization requires both Apple Developer ID certificates' >&2
        exit 1
    fi
    : "${APPLE_NOTARY_KEY:?Missing App Store Connect key}"
    : "${APPLE_NOTARY_KEY_ID:?Missing key ID}"
    : "${APPLE_NOTARY_ISSUER:?Missing issuer ID}"

    local key="$scratch/AuthKey_$APPLE_NOTARY_KEY_ID.p8"
    local response="$scratch/notary.json"
    printf '%s' "$APPLE_NOTARY_KEY" | base64 -D > "$key"

    xcrun notarytool submit "$package" --key "$key" --key-id "$APPLE_NOTARY_KEY_ID" \
        --issuer "$APPLE_NOTARY_ISSUER" --wait --timeout 25m --output-format json > "$response"
    jq -e '.status == "Accepted"' "$response"
    xcrun stapler staple "$package"
    status=notarized
}

prepare_signing
mkdir -p dist
package_portable arm64
package_portable x64

assemble_payload
build_installer
notarize_installer

echo "status=$status" >> "$GITHUB_OUTPUT"
