#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --all --check
# The crates of every target, as pinned by Cargo.lock. The build only fetches those of the
# host, and check-deps.sh reads the tree of all targets offline. Needs no network once the
# cache holds them.
cargo fetch --locked
scripts/check-deps.sh
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
RUSTDOCFLAGS='-D warnings' cargo doc -p sagiri-core --no-deps --locked
