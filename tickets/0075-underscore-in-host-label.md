---
id: "0075"
title: Accept an underscore in a host label under sagiri/v2
status: todo
depends_on: ["0068", "0071"]
---

# 0075 — Accept an underscore in a host label under sagiri/v2

## Why

Ticket 0068 left one of its three detection edges unbuilt. The chain regex of
`rules/hostname.rs` has no `_`, so a name starts after the last underscore:

```
changed  | my_build.acme-corp.com
      -> | my_ovone.fase-efup.com        (sagiri/v1, test key)
changed  | std::net_util.io
      -> | std::net_apam.io
```

`my_` stays in the clear, and `build.acme-corp.com` is mapped instead of the whole name.
Underscores are not allowed in host names, but they are common in internal names and in
service records (`_ldap._tcp.acme-corp.com`).

Accepting `_` changes the detected range of names that are replaced today, so it changes
the `sagiri/v1` replacement of every such name. As 0068's design note says, that part goes
under the scheme label of ticket 0071. It cannot be built that way today:
`Rule::detect(&self, text)` does not know the scheme, and here the detected range itself
changes, not only the replacement.

`std::net_util.io` has the same structure as `my_acme.com`: any rule that stops the one
stops the other. It belongs to this ticket, not to 0068.

`sagiri/v2` is in no release tag yet. If this ticket is merged before `sagiri/v2` is
released, v2 keys get the new detection from the start.

## Scope

### `crates/sagiri-core/src/rule.rs`, `engine.rs`

- Detection gets access to the key's scheme (for example a scheme argument to `detect`,
  or a rule set built per scheme). `sagiri/v1` detection stays byte for byte as today.

### `crates/sagiri-core/src/rules/hostname.rs`

- Under `sagiri/v2`, a label may contain `_` where it may contain `-`. The canonical form
  and the seed are as for every other label; the `_` is copied like a `-`.
- Under `sagiri/v2`, `snake_case.rs`, `my_module.py`, `foo_bar.name` and
  `std::net_util.io` are not reported. Decide in the design how identifiers with an
  underscore and an ambiguous top-level domain are told apart from names; the report
  says what was chosen and which names it keeps in the clear.

### Documentation

- README section "What is replaced, and what is not" and the Hostname row of
  `guarantees.md`, if they change.

## Out of scope

- Any change to `sagiri/v1` detection or replacements.
- Other forms 0068 lists as out of scope.

## Acceptance criteria

- [ ] `hostname.rs`, `underscore_is_part_of_a_label`: under `sagiri/v2`,
      `my_build.acme-corp.com` is found as one name and replaced with `_` kept in place.
- [ ] `hostname.rs`, `identifiers_stay_untouched` covers `std::net_util.io` under
      `sagiri/v2`.
- [ ] Under `sagiri/v1` the outputs of both examples above are unchanged (pinned).
- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
