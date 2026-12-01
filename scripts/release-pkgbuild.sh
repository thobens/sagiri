#!/usr/bin/env bash
# Writes the PKGBUILD of the release <version> to <output file>. Used by
# scripts/release-record.sh.
#
# Usage: scripts/release-pkgbuild.sh <version> <SHA256SUMS file> <output file>
#
# <version> is X.Y.Z as scripts/set-version.sh accepts it. <SHA256SUMS file> is the file
# SHA256SUMS of that release, as `sha256sum` writes it (text or binary mode); lines for
# other files than the two Linux archives are ignored. Both paths may be relative to the
# current directory; the directory of <output file> must exist, and a file that is there
# is replaced.
#
# The result is packaging/arch/PKGBUILD of the checkout this script is in, with the lines
# pkgver, pkgrel, sha256sums_x86_64 and sha256sums_aarch64 set to <version>, 1 and the
# checksums of sagiri-<version>-x86_64-unknown-linux-gnu.tar.gz and
# sagiri-<version>-aarch64-unknown-linux-gnu.tar.gz in <SHA256SUMS file>. No other line
# changes. <version> is rendered whatever pkgver the checkout holds.
#
# Everything is checked and rendered before <output file> is opened, so a run that fails
# leaves an existing <output file> as it was and creates none. No other file is written.
# No network, cargo, makepkg or git. Prints nothing on success, and never a checksum or a
# line of a file it read. The same arguments give the same bytes.
#
# Exit status:
#   0  <output file> holds the PKGBUILD of <version>
#   1  <SHA256SUMS file> has no line, or more than one, for a Linux archive, or a
#      checksum that is not 64 lowercase hexadecimal digits; the PKGBUILD does not hold
#      each of the four assignments exactly once; or <output file> could not be written
#   2  wrong usage, or <SHA256SUMS file> cannot be read
set -euo pipefail

usage() {
    echo "usage: scripts/release-pkgbuild.sh <version> <SHA256SUMS file> <output file>" >&2
    exit 2
}

if [ "$#" -ne 3 ]; then
    usage
fi
version="$1"
sums="$2"
out="$3"
number='(0|[1-9][0-9]*)'
if ! [[ "$version" =~ ^$number\.$number\.$number$ ]]; then
    usage
fi
if [ ! -f "$sums" ] || [ ! -r "$sums" ]; then
    echo "release-pkgbuild.sh: cannot read $sums" >&2
    exit 2
fi
if ! sums_text="$(cat -- "$sums")"; then
    echo "release-pkgbuild.sh: cannot read $sums" >&2
    exit 2
fi

# Any other failing command ends the script with status 1, so that its own status is not
# mistaken for a usage error.
trap 'exit 1' ERR

fail() {
    echo "release-pkgbuild.sh: $1" >&2
    exit 1
}

# The directory does not change, so that relative paths of the caller work. The template
# is found through the path of this script.
root="$(dirname "$0")/.."
pkgbuild_name=packaging/arch/PKGBUILD
pkgbuild="$root/$pkgbuild_name"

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

sum_x86_64="$(checksum_of "sagiri-$version-x86_64-unknown-linux-gnu.tar.gz")"
sum_aarch64="$(checksum_of "sagiri-$version-aarch64-unknown-linux-gnu.tar.gz")"

if [ ! -f "$pkgbuild" ] || [ ! -r "$pkgbuild" ]; then
    fail "cannot read $pkgbuild_name"
fi
for name in pkgver pkgrel sha256sums_x86_64 sha256sums_aarch64; do
    count="$(grep -c "^$name=" "$pkgbuild" || true)"
    if [ "$count" -ne 1 ]; then
        fail "$pkgbuild_name holds $count assignments of $name, expected 1"
    fi
done

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

awk -v version="$version" -v x86_64="$sum_x86_64" -v aarch64="$sum_aarch64" '
    /^pkgver=/ { print "pkgver=" version; next }
    /^pkgrel=/ { print "pkgrel=1"; next }
    /^sha256sums_x86_64=/ { print "sha256sums_x86_64=(\047" x86_64 "\047)"; next }
    /^sha256sums_aarch64=/ { print "sha256sums_aarch64=(\047" aarch64 "\047)"; next }
    { print }
' "$pkgbuild" >"$work/PKGBUILD"

# The rendering is complete; only now is <output file> opened. The message of bash or cat
# is dropped, so that the only message is the one of this script.
if ! { cat "$work/PKGBUILD" >"$out"; } 2>/dev/null; then
    fail "cannot write $out"
fi
