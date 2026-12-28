#!/usr/bin/env bash
set -euo pipefail

tools=$(mktemp -d)
trap 'rm -rf "$tools"' EXIT

fetch_tool() {
    local url=$1
    local checksum=$2
    local binary=$3
    local archive="$tools/$binary.tar.gz"

    curl --fail --silent --show-error --location --retry 3 "$url" -o "$archive"
    printf '%s  %s\n' "$checksum" "$archive" | sha256sum --check -
    tar -xzf "$archive" -C "$tools" "$binary"
}

fetch_tool https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_linux_amd64.tar.gz \
    8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8 actionlint

fetch_tool https://github.com/gitleaks/gitleaks/releases/download/v8.30.0/gitleaks_8.30.0_linux_x64.tar.gz \
    79a3ab579b53f71efd634f3aaf7e04a0fa0cf206b7ed434638d1547a2470a66e gitleaks

"$tools/actionlint" .github/workflows/*.yml
shellcheck packaging/*.sh packaging/linux/*.sh packaging/macos/*.sh
node --check packaging/native.mjs
node --check packaging/release.mjs

"$tools/gitleaks" git --redact --no-banner --log-opts='--all' .
