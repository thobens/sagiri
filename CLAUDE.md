# Sagiri

Obfuscates pasted text with consistent, key-derived fake values. Rust workspace, Unix only.

## Commands

- Build: `cargo build`
- Run: `cargo run -p sagiri --bin sagiri -- <args>` (or `--bin sagiri-cli`)
- Release build and install: `make release`, `make install PREFIX=~/.local` (install does not build); add `TARGET=<triple>` to both for another platform
- Quality gate: `scripts/check.sh` (fmt, dependency invariants via `scripts/check-deps.sh`, clippy with `-D warnings`, tests)
- Single test: `cargo test -p <crate> <test_name>`
- Vulnerability check: `scripts/audit.sh` (`cargo auditable` release build, `cargo audit bin`; needs network, not in `check.sh`)
- Release: push the tag `v<version>`; the release workflow sets the workspace version and `pkgver` from the tag (`scripts/set-version.sh`, `scripts/release-record.sh`), so they are not edited by hand

## Layout

- `crates/sagiri-core`: library with detection and pseudonymization. No terminal or
  clipboard I/O, no printing.
- `crates/sagiri`: library plus the `sagiri` binary. CLI, filter mode, TUI, clipboard.

## Hard rules

- Never log, print or persist pasted text or key material. Error messages name files, keys
  and positions, never content.
- No `unsafe` (forbidden by workspace lint).
- No `rand` crate in `sagiri-core`. All randomness comes from `Pseudonymizer`.
- Golden vectors are a compatibility contract. Changing one is a breaking change.
- Test data is fictional: documentation IP ranges, published test card numbers.
- Every public item of `sagiri-core` has a doc comment, and a new public entry point comes
  with an example that runs as a doc test. `crates/sagiri-core/tests/doc_examples.rs`
  checks that every public function has an example in its own doc comment.

## Security review

- `/sagiri-security-review [full | <ticket id or branch> | <path or area>]` reviews a change
  or the code base for leaks of content and key material and for what the output gives
  away. It is defined in `.claude/skills/sagiri-security-review/SKILL.md`.
- The guarantees, the adversaries and the leakage budget it reviews against are in
  `.claude/skills/sagiri-security-review/references/guarantees.md`. A change that alters
  what a rule keeps or what the output reveals updates that file.

## Tickets

- Tickets live in `tickets/`. Start with `tickets/README.md`.
- Branch naming: `ticket/NNNN`. Default branch: `master`.
