---
id: "0076"
title: Replace an IP address in a name that is only a wildcard public suffix
status: todo
depends_on: ["0070"]
---

# 0076 — Replace an IP address in a name that is only a wildcard public suffix

## Why

Found in the review of ticket 0070. A name that is only a public suffix is kept whole.
Through wildcard entries of the Public Suffix List, that includes names that carry an
address:

```
kept     | ec2-198-51-100-7.compute-1.amazonaws.com
kept     | 1.2.3.4.compute-1.amazonaws.com          (the 4 is part of the suffix)
```

`*.compute-1.amazonaws.com` makes `ec2-198-51-100-7.compute-1.amazonaws.com` a suffix, so
the address stays in the clear under both scheme labels. Real EC2 public DNS names have
exactly this form, so ticket 0070's goal (an address inside a name gets the replacement of
the bare address) does not reach them. The behaviour is the same before and after 0070.

## Scope

### `crates/sagiri-core/src/rules/hostname.rs`

- Under `sagiri/v2`, a label that a wildcard suffix entry matches and that holds an
  address in one of 0070's notations is not kept as part of the suffix: the address is
  replaced as 0070 does, and the rest of the label like any other replaced label.
- The suffix to its right (`compute-1.amazonaws.com`) is kept as today.
- `sagiri/v1` output does not change.

### Documentation

- The Hostname rows of the README section "What is replaced, and what is not" and of
  `guarantees.md`.

## Out of scope

- Wildcard suffix labels that hold no address.
- IPv6 and hex notations inside names.

## Acceptance criteria

- [ ] `hostname.rs`, `address_under_wildcard_suffix`: under `sagiri/v2`,
      `ec2-198-51-100-7.compute-1.amazonaws.com` has the mapped address in place of
      `198-51-100-7` and keeps `.compute-1.amazonaws.com`.
- [ ] The same input under `sagiri/v1` is unchanged (pinned).
- [ ] A golden vector in `tests/golden_v2.rs` for the example.
- [ ] Every other golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
