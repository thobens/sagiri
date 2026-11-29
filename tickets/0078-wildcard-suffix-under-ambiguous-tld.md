---
id: "0078"
title: Detect a bare name below a wildcard suffix under an ambiguous top-level domain
status: todo
depends_on: ["0076"]
---

# 0078 — Detect a bare name below a wildcard suffix under an ambiguous top-level domain

## Why

Found in the review of ticket 0076. A bare name whose public suffix is a wildcard entry
under an ambiguous top-level domain is not detected at all, on master and after 0076:

```
kept     | ec2-198-51-100-7.run.app
```

The ambiguous TLDs involved are `app`, `cloud`, `dev`, `link`, `live`, `network`, `new`,
`one`, `pub`, `run`, `site`, `top` and `zone`. They cover 67 of the 314 wildcard entries of
the bundled Public Suffix List (2.1.251). The same names as a URL host or an email domain
are replaced, so only the bare form is missed.

The ambiguous-TLD list exists so that code and file names (`main.rs`, `index.app`) are not
taken for names. A name whose suffix is a multi-label wildcard entry (`*.run.app`) is
unlikely to be code.

## Scope

### `crates/sagiri-core/src/rules/hostname.rs`

- Under `sagiri/v2`, a bare candidate whose public suffix is a wildcard entry with at least
  two labels is detected even when its top-level domain is ambiguous. 0076's address
  mapping then applies.
- `sagiri/v1` detection does not change.
- Names under an ambiguous TLD that do not match a multi-label wildcard entry stay as
  today.

### Documentation

- The Hostname rows of the README section "What is replaced, and what is not" and of
  `guarantees.md`.

## Acceptance criteria

- [ ] `wildcard_suffix_under_ambiguous_tld`: under `sagiri/v2`, `ec2-198-51-100-7.run.app`
      is found and its address mapped; `main.rs` and `index.app` are not found.
- [ ] The same inputs under `sagiri/v1` are unchanged (pinned).
- [ ] A differential run of a v1 key against master is byte-identical.
- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
