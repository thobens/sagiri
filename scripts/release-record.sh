#!/usr/bin/env bash
# Brings the working tree to the state that master has after the release <version>. Used
# by the job `record` of .github/workflows/release.yml, after the release is published.
#
# Usage: scripts/release-record.sh <version> <SHA256SUMS file>
#
# <version> is X.Y.Z as scripts/set-version.sh accepts it. <SHA256SUMS file> is the file
# SHA256SUMS of that release, as `sha256sum` writes it (text or binary mode).
#
# - Cargo.toml and Cargo.lock: if <version> is higher than the workspace version,
#   scripts/set-version.sh <version> sets it. Otherwise they are left alone.
# - packaging/arch/PKGBUILD: if <version> is not lower than pkgver, the lines pkgver,
#   pkgrel, sha256sums_x86_64 and sha256sums_aarch64 are set to <version>, 1 and the
#   checksums of the two Linux archives in <SHA256SUMS file>. No other line changes.
#   The file is rendered by scripts/release-pkgbuild.sh, which also checks
#   <SHA256SUMS file> and the four assignments.
#
# Versions are compared number by number. Everything is checked before the first file is
# written, so a run that fails changes nothing. Edits files only: no network, no git
# command that writes. Prints the files it changed, one per line, and nothing of their
# content. A second run with the same arguments changes nothing.
#
# Exit status:
#   0  the tree is in the state of the release (possibly unchanged)
#   1  <SHA256SUMS file> has no line, or more than one, for a Linux archive, or a
#      checksum that is not 64 lowercase hexadecimal digits; the PKGBUILD does not hold
#      each of the four assignments exactly once; the workspace version could not be
#      read; or setting it failed
#   2  wrong usage, or <SHA256SUMS file> cannot be read
set -euo pipefail

usage() {
    echo "usage: scripts/release-record.sh <version> <SHA256SUMS file>" >&2
    exit 2
}

if [ "$#" -ne 2 ]; then
    usage
fi
version="$1"
sums="$2"
number='(0|[1-9][0-9]*)'
if ! [[ "$version" =~ ^$number\.$number\.$number$ ]]; then
    usage
fi
if [ ! -f "$sums" ] || [ ! -r "$sums" ]; then
    echo "release-record.sh: cannot read $sums" >&2
    exit 2
fi
# The PKGBUILD is rendered and the input checked on every run, before the directory
# changes so that a relative path works, and before the first file is written.
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# Its messages name files, archives and assignments, never content; they are passed on
# under the name of this script, so that the output stays as it was.
status=0
"$(dirname "$0")/release-pkgbuild.sh" "$version" "$sums" "$work/PKGBUILD" \
    2>"$work/messages" || status=$?
sed 's/^release-pkgbuild\.sh: /release-record.sh: /' "$work/messages" >&2
if [ "$status" -ne 0 ]; then
    exit "$status"
fi

cd "$(dirname "$0")/.." || exit 1

fail() {
    echo "release-record.sh: $1" >&2
    exit 1
}

# Prints -1, 0 or 1 as the version $1 is lower than, equal to or higher than $2. Both are
# X.Y.Z without leading zeros, so a longer number is the higher one, and numbers of the
# same length compare as text. The same function is in scripts/release-tag-check.sh; a
# change to one is made to both.
compare_versions() {
    local a b x y i
    IFS=. read -r -a a <<<"$1"
    IFS=. read -r -a b <<<"$2"
    for i in 0 1 2; do
        x="${a[$i]}"
        y="${b[$i]}"
        if [ "${#x}" -ne "${#y}" ]; then
            if [ "${#x}" -lt "${#y}" ]; then echo -1; else echo 1; fi
            return
        fi
        if [[ "$x" < "$y" ]]; then
            echo -1
            return
        fi
        if [[ "$x" > "$y" ]]; then
            echo 1
            return
        fi
    done
    echo 0
}

# Checks everything before the first write. scripts/release-pkgbuild.sh has checked that
# the PKGBUILD holds each of the four assignments exactly once.

pkgbuild=packaging/arch/PKGBUILD
pkgver="$(sed -n 's/^pkgver=//p' "$pkgbuild")"
if ! [[ "$pkgver" =~ ^$number\.$number\.$number$ ]]; then
    fail "pkgver in $pkgbuild is not X.Y.Z"
fi

if ! workspace="$(cargo metadata --format-version 1 --no-deps --locked |
    jq -r '.packages[] | select(.name == "sagiri") | .version')" || [ -z "$workspace" ]; then
    fail "could not read the workspace version"
fi
if ! [[ "$workspace" =~ ^$number\.$number\.$number$ ]]; then
    fail "the workspace version is not X.Y.Z"
fi

update_pkgbuild=0
if [ "$(compare_versions "$version" "$pkgver")" != -1 ]; then
    if ! cmp -s "$work/PKGBUILD" "$pkgbuild"; then
        update_pkgbuild=1
    fi
fi

# Writes.

if [ "$(compare_versions "$version" "$workspace")" = 1 ]; then
    cp Cargo.toml Cargo.lock "$work/"
    scripts/set-version.sh "$version" >&2 || exit 1
    for file in Cargo.toml Cargo.lock; do
        if ! cmp -s "$file" "$work/$file"; then
            echo "$file"
        fi
    done
fi

if [ "$update_pkgbuild" -eq 1 ]; then
    # Written with cat, not moved, so that the file keeps its mode.
    cat "$work/PKGBUILD" >"$pkgbuild"
    echo "$pkgbuild"
fi
