---
id: "0051"
title: Let a person merge updates of the public suffix list
status: done
depends_on: ["0036"]
---

# 0051 — Let a person merge updates of the public suffix list

## Why

The crate `psl` carries the public suffix list. The hostname rule uses it twice: a bare
name is reported only if the list knows its suffix (`hostname.rs`, `has_public_suffix`),
and the kept suffix of a replacement begins where the list says (`suffix_of`). Every list
update is a patch release of `psl`, and Renovate merges patch updates automatically after
seven days when all checks pass.

The README says: "The golden vector tests are what keeps an automatic update from changing
replacements: an update that changes any output fails them." For `psl` that is not so. The
tests pin `com`, `co.uk`, `github.io`, `io`, `de` and `*.ck`.

Found by the security review at commit `5feb6b7` (finding 11a, medium; guarantee G8). In a
scratch copy of `psl` 2.1.251, three of about 10,400 rules were changed: the private
suffix `herokuapp.com` and the top-level domain `ch` removed, a top-level domain `yaml`
added. `cargo test -p sagiri-core` passed completely. With the test key:

| Input | Before | After |
|---|---|---|
| `acme.herokuapp.com` | `kepe.herokuapp.com` | `kepe.pegutigep.com` |
| `intra.acme.ch` | `fesap.mide.ch` | `intra.acme.ch` (not detected) |
| `config.yaml` | `config.yaml` | `sasevu.yaml` |

The decision after the review: Sagiri follows the list, a person merges its updates, and
the stability contract states the exception.

## Scope

### `.github/renovate.json5`

- A `packageRules` entry for `psl` and `psl-types` with `automerge: false`, after the two
  automerge rules so that it wins, with a comment that says why.
- Their pull requests carry a note (`prBodyNotes`): a list update can change which names
  are detected and where the kept suffix of a hostname begins; the release notes mention
  it.

### `README.md`, "Dependency updates"

- The sentence about the golden vectors is corrected: they catch a change of a
  derivation. They do not catch a change of the public suffix list, which is why `psl`
  is merged by a person.
- One sentence for users, in the section that ticket 0048 adds or under "Usage" if that
  ticket is not merged yet: after an update of Sagiri, a hostname under a suffix whose
  status in the public suffix list changed can get a different replacement.

### `tickets/README.md`

- "How consistency works", stability contract: the same exception in one bullet.
- "Dependency update rules": `psl` is merged by a person.

### `crates/sagiri-core/tests/`

- A test `psl_version_is_recorded` that compares the version of `psl` in `Cargo.lock`
  with a constant in the test. A bump fails it, and the person who merges updates the
  constant in the same pull request. The failure message says what to check.

## Out of scope

- Pinning `psl` to one version, or shipping a list of Sagiri's own.
- A corpus test over the whole list.
- Renovate's handling of security advisories.

## Design notes

- **Why a version test on top of `automerge: false`.** The Renovate rule is a setting
  that a later edit of the config can drop without anyone noticing. The test fails in
  `scripts/check.sh` whoever raises the version.
- **The test reads `Cargo.lock` as text.** No new dependency.
- **Golden vectors are not affected.**

## Acceptance criteria

- [ ] `.github/renovate.json5` has the rule; `renovate-config-validator` accepts the file
      if it is available, otherwise the report says that it was not run.
- [ ] `psl_version_is_recorded` passes, and fails when the constant is changed by hand.
- [ ] The README no longer claims that the golden vectors catch every update, and names
      the exception.
- [ ] `tickets/README.md` is updated in the two places.
- [ ] `guarantees.md`: the row of this ticket is removed from "Decided, not yet in the
      code", and the accepted-limits row names the README section.
- [ ] `scripts/check.sh` passes.
