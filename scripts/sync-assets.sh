#!/bin/bash
# Sync artwork into the macOS, Windows and website build inputs.
# CI uses --check to detect drift without writing files.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SHARED="$ROOT/assets/shared"
CATALOG="$ROOT/macos/Limita/Resources/Assets.xcassets"
WEB="$ROOT/windows/app/public"
APP_ICON="$CATALOG/AppIcon.appiconset"
WIN_ICONS="$ROOT/windows/app/src-tauri/icons"

# Shared source name -> installed destinations
PAIRS=(
    "$SHARED/prime-time.webp|$ROOT/macos/Limita/Resources/prime-time.webp"
    "$SHARED/prime-time.webp|$WEB/prime-time.webp"
    "$SHARED/status-18.png|$CATALOG/StatusIcon.imageset/status.png"
    "$SHARED/status-36.png|$CATALOG/StatusIcon.imageset/status@2x.png"
    "$SHARED/status.png|$CATALOG/StatusIcon.imageset/status@3x.png"
    "$SHARED/status.png|$ROOT/site/assets/status.png"
    "$SHARED/status.png|$WEB/status.png"
    "$SHARED/status.png|$ROOT/windows/app/src-tauri/assets/status.png"
    "$SHARED/logos/claude.png|$CATALOG/ClaudeLogo.imageset/claude-logo@3x.png"
    "$SHARED/logos/claude.png|$WEB/logos/claude.png"
    "$SHARED/logos/codex.png|$CATALOG/CodexLogo.imageset/codex-logo@3x.png"
    "$SHARED/logos/codex.png|$WEB/logos/codex.png"
    "$SHARED/logos/deepseek.png|$CATALOG/DeepSeekLogo.imageset/deepseek-logo@3x.png"
    "$SHARED/logos/deepseek.png|$WEB/logos/deepseek.png"


    # Sizes already rendered for macOS are also used by Windows and the site.
    "$APP_ICON/icon_32x32.png|$WIN_ICONS/32x32.png"
    "$APP_ICON/icon_128x128.png|$WIN_ICONS/128x128.png"
    "$APP_ICON/icon_256x256.png|$WIN_ICONS/128x128@2x.png"
    "$APP_ICON/icon_512x512.png|$WIN_ICONS/icon.png"
    "$APP_ICON/icon_32x32@2x.png|$ROOT/site/assets/favicon-64.png"
    "$APP_ICON/icon_256x256.png|$ROOT/site/assets/icon-256.png"
)

check=false
[[ "${1:-}" == "--check" ]] && check=true
drift=0
for pair in "${PAIRS[@]}"; do
    src="${pair%%|*}" dst="${pair##*|}"
    if cmp -s "$src" "$dst"; then continue; fi
    if $check; then
        echo "out of sync: ${dst#"$ROOT"/} (from ${src#"$ROOT"/})"
        drift=1
    else
        cp "$src" "$dst"
        echo "updated ${dst#"$ROOT"/}"
    fi
done
exit $drift
