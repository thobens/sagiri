#!/usr/bin/env bash
# Checks invariants of the dependency tree that no compiler error would catch. Offline: it
# reads Cargo.lock and the registry cache that the build has already filled.
#
# Exit status: 0 if every invariant holds, 1 if one is broken (each broken invariant is
# printed with the crate it names), other values if `cargo tree` itself fails.
set -euo pipefail
cd "$(dirname "$0")/.."

# Crates that open connections or bring a network stack or an async runtime. Sagiri has no
# network access at run time. The list catches the common crates; it is not a proof.
deny=(
    reqwest
    hyper
    ureq
    curl
    rustls
    native-tls
    openssl
    tokio
    async-std
    hickory-resolver
    trust-dns-resolver
)

tree() {
    cargo tree --locked --offline --prefix none "$@"
}

failed=0
fail() {
    echo "check-deps: $*" >&2
    failed=1
}

# One line per package: `<name> <version> [...]|<features>`, for every target and every
# kind of dependency, so that a feature turned on anywhere in the workspace is seen.
all="$(tree --workspace --target all -e normal,build,dev -f '{p}|{f}')"

# x11rb forbids unsafe code unless this feature is on (tickets/README.md).
x11rb_features="$(awk -F'|' '{ split($1, p, " ") } p[1] == "x11rb" { sub(/ \(\*\)$/, "", $2); print "," $2 "," }' <<<"$all")"
if grep -q ',allow-unsafe-code,' <<<"$x11rb_features"; then
    fail "x11rb has the feature allow-unsafe-code"
fi

# One version each, the one that arboard and crossterm already bring in.
for crate in x11rb signal-hook; do
    versions="$(awk -F'|' -v c="$crate" '{ split($1, p, " ") } p[1] == c { print p[2] }' <<<"$all" | sort -u)"
    count="$(grep -c . <<<"$versions" || true)"
    if [ "$count" -gt 1 ]; then
        fail "$crate appears in $count versions: $(paste -sd ' ' - <<<"$versions")"
    fi
done

# Name of every package in a tree, one per line.
names() {
    tree "$@" -f '{p}' | awk '{ print $1 }' | sort -u
}

# All randomness of the derivation comes from Pseudonymizer. The trees are read into
# variables first: `grep -q` stops reading early, which under pipefail would fail the
# pipeline and hide a match.
core_names="$(names -p sagiri-core -e normal --target all)"
if grep -qx rand <<<"$core_names"; then
    fail "rand is a normal dependency of sagiri-core"
fi

# Build dependencies count too: a build script that downloads is a connection as well.
sagiri_names="$(names -p sagiri -e normal,build --target all)"
for crate in "${deny[@]}"; do
    if grep -qx -- "$crate" <<<"$sagiri_names"; then
        fail "$crate is a dependency of sagiri (deny list in scripts/check-deps.sh)"
    fi
done

exit "$failed"
