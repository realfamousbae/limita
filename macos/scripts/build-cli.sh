#!/bin/bash
# Xcode build phase: builds the `limita` command from ../cli for the app's architectures
# and puts it, signed, into Limita.app/Contents/Helpers. It cannot sit in Contents/MacOS:
# there, `limita` and `Limita` are the same file on a case-insensitive disk.
set -euo pipefail

CLI="$(cd "$(dirname "$0")/../../cli" && pwd)"
CONTENTS="$TARGET_BUILD_DIR/$CONTENTS_FOLDER_PATH"
HELPER="$CONTENTS/Helpers/limita"

# Xcode started from the Dock does not have the shell's PATH. Its own PATH is left out: it
# starts with a bare `cc` that, unlike /usr/bin/cc, does not know where the SDK is.
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/opt/homebrew/opt/rustup/bin:/usr/local/bin:/usr/local/opt/rustup/bin:/usr/bin:/bin:/usr/sbin:/sbin"
if ! command -v cargo >/dev/null; then
    if [ "$CONFIGURATION" = Release ]; then
        echo "error: Rust is needed to build the limita command: https://rustup.rs" >&2
        exit 1
    fi
    echo "warning: Rust not found, so this build has no limita command and no Git view"
    exit 0
fi

if [ "$CONFIGURATION" = Release ]; then
    PROFILE=release FLAGS=(--release) TARGET_ARCHS="$ARCHS"
else
    PROFILE=debug FLAGS=() TARGET_ARCHS="$(uname -m)"
fi

BINARIES=()
for arch in $TARGET_ARCHS; do
    case "$arch" in
        arm64) triple=aarch64-apple-darwin ;;
        x86_64) triple=x86_64-apple-darwin ;;
        *) echo "error: unknown architecture $arch" >&2; exit 1 ;;
    esac
    # Xcode's own variables confuse the C compiler checks of some crates. The flag keeps the
    # builder's home folder out of the program.
    if ! (cd "$CLI" && env -i PATH="$PATH" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
        ${CARGO_HOME:+CARGO_HOME="$CARGO_HOME"} ${RUSTUP_HOME:+RUSTUP_HOME="$RUSTUP_HOME"} \
        ${DEVELOPER_DIR:+DEVELOPER_DIR="$DEVELOPER_DIR"} \
        CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~" \
        SDKROOT="$(xcrun --sdk macosx --show-sdk-path)" \
        MACOSX_DEPLOYMENT_TARGET="$MACOSX_DEPLOYMENT_TARGET" \
        cargo build --locked --quiet --target "$triple" ${FLAGS[@]+"${FLAGS[@]}"}); then
        echo "error: the limita command did not build; if Rust lacks this architecture, run: rustup target add $triple" >&2
        exit 1
    fi
    BINARIES+=("$CLI/target/$triple/$PROFILE/limita")
done

mkdir -p "$CONTENTS/Helpers" "$CONTENTS/Resources"
rm -f "$HELPER"
lipo -create "${BINARIES[@]}" -output "$HELPER"
chmod 755 "$HELPER"
cp -X "$CLI/THIRD_PARTY_NOTICES.md" "$CONTENTS/Resources/THIRD_PARTY_NOTICES_CLI.md"
if [ "${CODE_SIGNING_ALLOWED:-YES}" != NO ]; then
    xattr -c "$HELPER"
    codesign --force --timestamp=none --identifier com.limita.cli --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" "$HELPER"
fi
