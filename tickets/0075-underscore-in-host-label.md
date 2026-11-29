---
id: "0075"
title: Accept an underscore in a host label under sagiri/v2
status: done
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

- [x] `hostname.rs`, `underscore_is_part_of_a_label`: under `sagiri/v2`,
      `my_build.acme-corp.com` is found as one name and replaced with `_` kept in place.
- [x] `hostname.rs`, `identifiers_stay_untouched` covers `std::net_util.io` under
      `sagiri/v2`.
- [x] Under `sagiri/v1` the outputs of both examples above are unchanged (pinned):
      `underscore_under_v1_is_unchanged`.
- [x] Every golden vector passes unchanged.
- [x] `scripts/check.sh` passes.

### Notes on the implementation

- **Scheme in detection.** `Rule` gains `detect_for(text, scheme)`, which the engine
  calls with the scheme of its key; the default is `detect`. `HostnameRule::detect` is
  the `sagiri/v1` detection. The other rules are unchanged.
- **Where `_` may stand.** Under `sagiri/v2` every label but the last may hold `_` where it
  may hold `-` (not first, not last). The last label has none, so `acme-corp.com_old`
  still ends at `com`, and `_ldap._tcp.acme-corp.com` still starts at `tcp`.
- **A candidate with `_` that is no name** (`build.acme-corp.com_backup.tar.gz`) is cut
  before the first `_` of a label, from the right, until a name is left
  (`build.acme-corp.com`). If no cut gives one, the `sagiri/v1` detection runs over it,
  so the names that `sagiri/v1` finds in it are still found, except after `::`. A
  differential run over about 9500 fictional lines found no name that `sagiri/v1`
  replaces and `sagiri/v2` leaves in the clear, other than those after `::`.
- **Identifiers.** `snake_case.rs`, `my_module.py` and `foo_bar.name` are kept by the
  ambiguous top-level domains, which apply to the whole name as to a name without `_`:
  a name with `_` under one of them stays in the clear, as one without `_` does. A name
  with `_` directly after `::` that follows a letter, a digit or `_` (`std::net_util.io`,
  `ns::my_build.acme-corp.com`) is a path in code and not reported at all, also not the
  part after the `_` that `sagiri/v1` reports. A name without `_` after `::`
  (`acme::db.acme-corp.com`) is reported as under `sagiri/v1`.
- **Dashed address after `_`.** A `_` ends a part of a label as a `-` does when an IPv4
  address is looked for inside it, so `ip_10-20-30-40.ec2.internal` gets the address
  mapping under `sagiri/v2`; the four numbers must still be joined by `-`.
- **Email.** `email.rs` is unchanged: in `jane@my_build.acme-corp.com` the domain is
  replaced as a hostname, now as a whole under `sagiri/v2`, and `jane` stays, as before.
