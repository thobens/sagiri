#!/usr/bin/env bash
# Builds the package from a PKGBUILD and the Linux archive it names, as a user would with
# `makepkg -f`, and checks the result. Used by the job pkgbuild-check of the release
# workflow, in an Arch Linux container without network, and by hand on an Arch machine,
# for example on the output of scripts/release-pkgbuild.sh and a local archive.
#
# Usage: scripts/pkgbuild-check.sh <directory>
#
# <directory> holds a file PKGBUILD and the archive that its source array names for the
# architecture of the machine (`uname -m`). The two files are copied to a temporary
# directory and `makepkg -f --check --nosign` runs there, with PKGEXT=.pkg.tar.zst as in
# the target pkg of the Makefile and PKGDEST and BUILDDIR in the temporary directory.
# <directory> is not written to, and the temporary directory is removed afterwards.
#
# makepkg finds the archive next to the PKGBUILD and downloads nothing. It checks the
# pinned checksum, runs check() and runs package(). The script then requires exactly one
# package, named sagiri-bin with the version <pkgver>-1, whose binaries sagiri,
# sagiri-cli and sagiri-session have the SHA-256 of bin/<name> in the archive.
#
# Installs nothing and needs no root; run as root it fails, as makepkg does. The output is
# that of makepkg and the messages of this script. They name files, never a checksum.
#
# Exit status:
#   0  the package was built and passed the checks
#   1  the PKGBUILD or the archive is missing, makepkg failed, or the package failed a
#      check; or the script runs as root
#   2  wrong usage, <directory> does not exist, or makepkg is not installed
set -euo pipefail

usage() {
    echo "usage: scripts/pkgbuild-check.sh <directory>" >&2
    exit 2
}

if [ "$#" -ne 1 ] || [ -z "$1" ]; then
    usage
fi
dir="$1"
if [ ! -d "$dir" ]; then
    echo "pkgbuild-check.sh: $dir is not a directory" >&2
    exit 2
fi
if ! command -v makepkg >/dev/null 2>&1; then
    echo "pkgbuild-check.sh: makepkg not found; it needs Arch Linux or a derivative" >&2
    exit 2
fi

# Any other failing command ends the script with status 1, so that its status is not
# mistaken for a usage error.
trap 'exit 1' ERR

fail() {
    echo "pkgbuild-check.sh: $1" >&2
    exit 1
}

if [ "$(id -u)" -eq 0 ]; then
    fail "runs as root; makepkg does not build as root, run it as another user"
fi
if [ ! -f "$dir/PKGBUILD" ] || [ ! -r "$dir/PKGBUILD" ]; then
    fail "cannot read $dir/PKGBUILD"
fi

arch="$(uname -m)"

# pkgver and the file name of the one source for $arch, read the way makepkg reads them:
# by sourcing the PKGBUILD, here in a bash of its own. A source is `<url>` or
# `<file name>::<url>`.
if ! fields="$(bash --noprofile --norc -c '
    source "$1" >/dev/null || exit 1
    var="source_$2[@]"
    sources=("${!var}")
    if [ "${#sources[@]}" -ne 1 ]; then
        exit 1
    fi
    entry="${sources[0]}"
    if [[ "$entry" == *::* ]]; then
        name="${entry%%::*}"
    else
        name="${entry##*/}"
    fi
    printf "%s\n%s\n" "$pkgver" "$name"
' pkgbuild-check "$dir/PKGBUILD" "$arch")"; then
    fail "$dir/PKGBUILD does not name exactly one source for $arch"
fi
pkgver="$(sed -n 1p <<<"$fields")"
archive="$(sed -n 2p <<<"$fields")"
if [ -z "$pkgver" ] || [ -z "$archive" ] || [[ "$archive" == */* ]]; then
    fail "$dir/PKGBUILD names no pkgver or no archive for $arch"
fi
if [ ! -f "$dir/$archive" ] || [ ! -r "$dir/$archive" ]; then
    fail "$dir/$archive is missing; $dir/PKGBUILD names it for $arch"
fi

work="$(mktemp -d)"
cleanup() {
    chmod -R u+rwX -- "$work" 2>/dev/null || true
    rm -rf -- "$work"
}
trap cleanup EXIT

mkdir -- "$work/build" "$work/pkg" "$work/archive" "$work/package"
cp -- "$dir/PKGBUILD" "$dir/$archive" "$work/build/"

if ! (cd "$work/build" &&
    PKGDEST="$work/pkg" BUILDDIR="$work/build" PKGEXT=.pkg.tar.zst makepkg -f --check --nosign); then
    fail "makepkg failed for $dir/PKGBUILD"
fi

shopt -s nullglob dotglob
packages=("$work/pkg"/*)
shopt -u nullglob dotglob
if [ "${#packages[@]}" -ne 1 ]; then
    fail "makepkg wrote ${#packages[@]} files, expected one package"
fi
package="${packages[0]}"
expected="sagiri-bin-$pkgver-1-$arch.pkg.tar.zst"
if [ "$(basename -- "$package")" != "$expected" ]; then
    fail "makepkg wrote $(basename -- "$package"), expected $expected"
fi

bsdtar -xf "$package" -C "$work/package"
pkginfo="$work/package/.PKGINFO"
if [ ! -f "$pkginfo" ] ||
    [ "$(grep -c '^pkgname = ' "$pkginfo")" -ne 1 ] ||
    [ "$(grep -cx 'pkgname = sagiri-bin' "$pkginfo")" -ne 1 ] ||
    [ "$(grep -c '^pkgver = ' "$pkginfo")" -ne 1 ] ||
    [ "$(grep -cxF "pkgver = $pkgver-1" "$pkginfo")" -ne 1 ]; then
    fail "$expected is not the package sagiri-bin $pkgver-1"
fi

tar -xzf "$dir/$archive" -C "$work/archive"
archive_dir="$work/archive/${archive%.tar.gz}"
for bin in sagiri sagiri-cli sagiri-session; do
    from="$archive_dir/bin/$bin"
    to="$work/package/usr/bin/$bin"
    if [ ! -f "$from" ]; then
        fail "$archive holds no file bin/$bin"
    fi
    if [ ! -f "$to" ]; then
        fail "$expected holds no file usr/bin/$bin"
    fi
    from_sum="$(sha256sum <"$from")"
    to_sum="$(sha256sum <"$to")"
    if [ "${from_sum%% *}" != "${to_sum%% *}" ]; then
        fail "usr/bin/$bin in $expected differs from bin/$bin in $archive"
    fi
done

echo "pkgbuild-check.sh: $expected built from $dir/PKGBUILD and $archive; its binaries are those of the archive"
