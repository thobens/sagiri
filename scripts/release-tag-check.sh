#!/usr/bin/env bash
# Checks that a tag may be released. Used by .github/workflows/release.yml.
#
# Usage: scripts/release-tag-check.sh <tag> [<commit>]
#
# - <tag> must be `v` followed by a version X.Y.Z as scripts/set-version.sh accepts it,
#   not lower than the workspace version from `cargo metadata` (compared number by
#   number). An equal version was set by hand before the tag; a higher one is set by the
#   release workflow with scripts/set-version.sh.
# - <commit> (default HEAD, the tagged commit in the workflow) must be an ancestor of
#   origin/master.
#
# Exit status:
#   0  the tag may be released
#   1  the tag is not v<X.Y.Z>, its version is lower than the workspace version, or the
#      commit is not on origin/master
#   2  wrong usage (including a <commit> or origin/master that does not exist), or the
#      workspace version could not be read or is not X.Y.Z
set -euo pipefail

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ] || [ -z "$1" ]; then
    echo "usage: scripts/release-tag-check.sh <tag> [<commit>]" >&2
    exit 2
fi
tag="$1"
commit="${2:-HEAD}"

cd "$(dirname "$0")/.." || exit 2

number='(0|[1-9][0-9]*)'
if ! [[ "$tag" =~ ^v$number\.$number\.$number$ ]]; then
    echo "release-tag-check.sh: tag $tag is not v<X.Y.Z>" >&2
    exit 1
fi
tag_version="${tag#v}"

if ! version="$(cargo metadata --format-version 1 --no-deps --locked |
    jq -r '.packages[] | select(.name == "sagiri") | .version')" || [ -z "$version" ]; then
    echo "release-tag-check.sh: could not read the workspace version" >&2
    exit 2
fi
if ! [[ "$version" =~ ^$number\.$number\.$number$ ]]; then
    echo "release-tag-check.sh: the workspace version $version is not X.Y.Z" >&2
    exit 2
fi

# Prints -1, 0 or 1 as the version $1 is lower than, equal to or higher than $2. Both are
# X.Y.Z without leading zeros, so a longer number is the higher one, and numbers of the
# same length compare as text. The same function is in scripts/release-record.sh; a change
# to one is made to both.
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

order="$(compare_versions "$tag_version" "$version")"
if [ "$order" = -1 ]; then
    echo "release-tag-check.sh: tag version $tag_version is lower than the workspace version $version" >&2
    exit 1
fi

for ref in "$commit" origin/master; do
    if ! git rev-parse --verify --quiet "$ref^{commit}" >/dev/null; then
        echo "release-tag-check.sh: $ref does not name a commit" >&2
        exit 2
    fi
done

if ! git merge-base --is-ancestor "$commit" origin/master; then
    echo "release-tag-check.sh: $commit is not an ancestor of origin/master" >&2
    exit 1
fi

if [ "$order" = 0 ]; then
    echo "release-tag-check.sh: $tag matches the workspace version $version and is on origin/master"
else
    echo "release-tag-check.sh: $tag is on origin/master; the release sets the workspace version $version to $tag_version"
fi
