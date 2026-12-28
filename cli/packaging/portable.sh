#!/usr/bin/env bash
set -euo pipefail

action=$1
archive=$2
files=(lcommit-recap LICENSE THIRD_PARTY_NOTICES.md README.md README.en.md)
export LC_ALL=C

case "$action" in
    create)
        directory=$3

        # macOS tar can otherwise add AppleDouble entries beside the files.
        COPYFILE_DISABLE=1 tar -czf "$archive" -C "$directory" "${files[@]}"
        ;;
    check)
        scratch=$(mktemp -d)
        trap 'rm -rf "$scratch"' EXIT

        printf '%s\n' "${files[@]}" | sort > "$scratch/expected"
        tar -tzf "$archive" | sort > "$scratch/actual"
        diff -u "$scratch/expected" "$scratch/actual"

        tar -xzf "$archive" -C "$scratch"
        for doc in "${files[@]:1}"; do
            cmp "$doc" "$scratch/$doc"
        done

        "$scratch/lcommit-recap" --version | grep -Fx "lcommit-recap $VERSION"
        "$scratch/lcommit-recap" --help
        ;;
    *)
        echo 'Expected create or check' >&2
        exit 1
        ;;
esac
