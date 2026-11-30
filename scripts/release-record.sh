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
# The file is read before the directory changes, so that a relative path works.
if ! sums_text="$(cat -- "$sums")"; then
    echo "release-record.sh: cannot read $sums" >&2
    exit 2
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

# The checksum of the archive $1 in the SHA256SUMS file. A line is `<checksum>  <name>`
# (text mode) or `<checksum> *<name>` (binary mode).
checksum_of() {
    local archive="$1" line found=0 checksum=""
    while IFS= read -r line; do
        if [[ "$line" =~ ^([^\ ]*)\ [\ *](.*)$ ]] && [ "${BASH_REMATCH[2]}" = "$archive" ]; then
            found=$((found + 1))
            checksum="${BASH_REMATCH[1]}"
        fi
    done <<<"$sums_text"
    if [ "$found" -ne 1 ]; then
        fail "$sums has $found lines for $archive, expected 1"
    fi
    if ! [[ "$checksum" =~ ^[0-9a-f]{64}$ ]]; then
        fail "the checksum of $archive in $sums is not 64 lowercase hexadecimal digits"
    fi
    printf '%s\n' "$checksum"
}

# Checks everything before the first write.

sum_x86_64="$(checksum_of "sagiri-$version-x86_64-unknown-linux-gnu.tar.gz")"
sum_aarch64="$(checksum_of "sagiri-$version-aarch64-unknown-linux-gnu.tar.gz")"

pkgbuild=packaging/arch/PKGBUILD
for name in pkgver pkgrel sha256sums_x86_64 sha256sums_aarch64; do
    count="$(grep -c "^$name=" "$pkgbuild" || true)"
    if [ "$count" -ne 1 ]; then
        fail "$pkgbuild holds $count assignments of $name, expected 1"
    fi
done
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

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

update_pkgbuild=0
if [ "$(compare_versions "$version" "$pkgver")" != -1 ]; then
    awk -v version="$version" -v x86_64="$sum_x86_64" -v aarch64="$sum_aarch64" '
        /^pkgver=/ { print "pkgver=" version; next }
        /^pkgrel=/ { print "pkgrel=1"; next }
        /^sha256sums_x86_64=/ { print "sha256sums_x86_64=(\047" x86_64 "\047)"; next }
        /^sha256sums_aarch64=/ { print "sha256sums_aarch64=(\047" aarch64 "\047)"; next }
        { print }
    ' "$pkgbuild" >"$work/PKGBUILD"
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
