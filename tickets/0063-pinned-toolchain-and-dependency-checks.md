---
id: "0063"
title: Pin the Rust toolchain and check the dependency invariants
status: done
depends_on: ["0036"]
---

# 0063 — Pin the Rust toolchain and check the dependency invariants

## Why

Every build input is meant to arrive through a pull request that waits and passes the
checks. Two inputs do not, and four invariants of the dependency tree hold today without
anything that keeps them.

Found by the security review at commit `5feb6b7` (finding 23, low; guarantee G8):

- **The toolchain.** `rust-toolchain.toml` says `channel = "stable"`, and the workflows
  run `rustup toolchain install`. The compiler and `std` of a release are whatever is
  stable on that day. `std` carries the Unicode tables behind `char::is_alphanumeric`,
  which the rules use at every boundary, so a new table can change what is detected. The
  macOS runner is `macos-latest`.
- **The invariants.** `x11rb` without `allow-unsafe-code`; one version each of `x11rb` and
  `signal-hook`; no `rand` in the normal tree of `sagiri-core`; no HTTP, TLS, DNS or async
  crate in the tree. Cargo unifies features, so a patch release of `arboard` that turns
  `x11rb/allow-unsafe-code` on passes CI and is merged automatically. Renovate only adds a
  note to the pull request, and automerged pull requests are not read.

## Scope

### `rust-toolchain.toml`, `.github/renovate.json5`

- `channel` names a version (`1.x.y`), the one `scripts/check.sh` passes with today.
- Renovate keeps it current under the existing rules (a custom manager for the file, or
  the manager that supports it); the report says which.

### `.github/workflows/*.yml`

- The macOS runner is named by version instead of `macos-latest`.

### `scripts/check-deps.sh`, called by `scripts/check.sh`

Offline (`cargo tree --locked --offline`). It fails, naming the crate, when:

- the features of `x11rb` include `allow-unsafe-code`;
- `x11rb` or `signal-hook` appears in more than one version;
- `rand` appears in `cargo tree -p sagiri-core -e normal`;
- a crate of a deny list appears in `cargo tree -p sagiri -e normal --target all`. The
  list is in the script: `reqwest`, `hyper`, `ureq`, `curl`, `rustls`, `native-tls`,
  `openssl`, `tokio`, `async-std`, `hickory-resolver`, `trust-dns-resolver`.

### `README.md`, "Checks"

- One paragraph on the new script.

## Out of scope

- `cargo deny` or `cargo vet`.
- Reproducible archives.

## Design notes

- **Offline.** `scripts/check.sh` stays offline and repeatable; `cargo tree --offline`
  needs only the registry cache that the build already filled.
- **A deny list is not a proof.** It catches the common crates; the strace check of the
  security review stays the evidence for "no connection".

## Acceptance criteria

- [ ] `scripts/check-deps.sh` exits 0 on `master`.
- [ ] For each of the four checks, the report shows a run on a scratch copy of the
      workspace in which the invariant is broken on purpose, with exit status 1 and the
      crate named.
- [ ] `rust-toolchain.toml` names a version; `scripts/check.sh` passes with it.
- [ ] No workflow uses `macos-latest`.
- [ ] `scripts/check.sh` passes.
