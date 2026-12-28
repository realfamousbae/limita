#!/usr/bin/env bash
set -euo pipefail

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

export XDG_RUNTIME_DIR="$scratch"
export XDG_DATA_HOME="$scratch/data"
mkdir -p "$XDG_DATA_HOME"

openssl rand -hex 32 | gnome-keyring-daemon --unlock --components=secrets > /dev/null
gnome-keyring-daemon --start --components=secrets > /dev/null

cargo test --locked vault::tests::disposable_keychain_roundtrip -- --ignored --exact
