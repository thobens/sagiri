#!/usr/bin/env bash
# Sets the workspace version. Used by .github/workflows/release.yml with the version of the
# tag, and by scripts/release-record.sh.
#
# Usage: scripts/set-version.sh <version>
#
# <version> is X.Y.Z: three decimal numbers without leading zeros, nothing else (no `v`,
# no pre-release part, no build metadata). The script sets `version` in the table
# [workspace.package] of Cargo.toml and lets `cargo update --workspace` bring the entries
# of the workspace packages in Cargo.lock along; no other package of Cargo.lock changes.
# It then reads the version back with `cargo metadata --locked`. With the version already
# set it changes nothing. A run that fails leaves both files as they were.
#
# Exit status:
#   0  the workspace version is <version>
#   1  Cargo.toml has not exactly one version in [workspace.package], Cargo.lock could not
#      be updated, or the version read back is not <version>
#   2  wrong usage; no file was changed
set -euo pipefail

usage() {
    echo "usage: scripts/set-version.sh <version>   (<version> is X.Y.Z)" >&2
    exit 2
}

if [ "$#" -ne 1 ]; then
    usage
fi
version="$1"
number='(0|[1-9][0-9]*)'
if ! [[ "$version" =~ ^$number\.$number\.$number$ ]]; then
    usage
fi

cd "$(dirname "$0")/.." || exit 1

fail() {
    echo "set-version.sh: $1" >&2
    exit 1
}

# Lines of Cargo.toml that set `version` in [workspace.package]. A table ends at the next
# line that starts a table.
count="$(awk '
    /^[ \t]*\[/ { in_table = ($0 ~ /^[ \t]*\[workspace\.package\][ \t]*(#.*)?$/) }
    in_table && /^[ \t]*version[ \t]*=/ { n++ }
    END { print n + 0 }
' Cargo.toml)"
if [ "$count" -ne 1 ]; then
    fail "[workspace.package] in Cargo.toml holds $count version lines, expected 1"
fi

backup="$(mktemp -d)"
restore=1
cleanup() {
    if [ "$restore" -eq 1 ]; then
        # Written with cat, not moved, so that the files keep their modes.
        cat "$backup/Cargo.toml" >Cargo.toml
        cat "$backup/Cargo.lock" >Cargo.lock
    fi
    rm -rf "$backup"
}
cp Cargo.toml Cargo.lock "$backup/"
trap cleanup EXIT

awk -v version="$version" '
    /^[ \t]*\[/ { in_table = ($0 ~ /^[ \t]*\[workspace\.package\][ \t]*(#.*)?$/) }
    in_table && /^[ \t]*version[ \t]*=/ {
        # A line that already holds the version is kept as it is.
        if (index($0, "\"" version "\"") == 0) { $0 = "version = \"" version "\"" }
    }
    { print }
' "$backup/Cargo.toml" >"$backup/Cargo.toml.new"
# Written only when it differs, so that a version already set leaves the file untouched.
if ! cmp -s "$backup/Cargo.toml.new" Cargo.toml; then
    cat "$backup/Cargo.toml.new" >Cargo.toml
fi

if ! cargo update --workspace >&2; then
    fail "cargo update --workspace failed"
fi

if ! versions="$(cargo metadata --format-version 1 --no-deps --locked |
    jq -r '.packages[] | select(.name == "sagiri" or .name == "sagiri-core") | .version')"; then
    fail "could not read the workspace version back"
fi
# Two lines, both <version>.
if [ "$(printf '%s\n' "$versions" | grep -cxF -- "$version" || true)" -ne 2 ] ||
    [ "$(printf '%s\n' "$versions" | grep -c . || true)" -ne 2 ]; then
    fail "sagiri and sagiri-core do not both report version $version"
fi

restore=0
