---
id: "0068"
title: Three small detection edges of the URL and hostname rules
status: done
depends_on: ["0006"]
---

# 0068 — Three small detection edges of the URL and hostname rules

## Why

Three forms that are possible but uncommon leave a part of a value in the clear or break
the consistency of a replacement.

Found by the security review at commit `5feb6b7` (finding 27, low; guarantees G5 and G4):

```
kept     | http://2001:db8:42::17/x
changed  | my_build.acme-corp.com
      -> | my_ovone.fase-efup.com
changed  | "hosts":"build.acme-corp.com\ngit.acme-corp.com\n"
      -> | "hosts":"ovone.fase-efup.com\isos.fase-efup.com\n"
```

1. **An IPv6 address as URL host without brackets.** `replace_host_port` (`url.rs`) reads
   the last group as a port, the rest does not parse, and the URL shadows the IPv6 rule,
   which alone would replace the address. The form is invalid as a URL and still shows up
   in logs and configs.
2. **An underscore in a host label.** The chain regex of `hostname.rs` has no `_`, so the
   name starts after it and `my_` stays. Underscores are not allowed in host names, and
   they are common in internal names and in service records.
3. **A JSON escape before a name.** The `n` of `\n` is taken as the first letter of the
   name. The escape is destroyed, the output is no longer valid JSON, and the name is
   mapped as `ngit` instead of `git` (the bare name gives `epi.fase-efup.com`).

## Scope

### `crates/sagiri-core/src/rules/url.rs`

- A host with two or more `:` that parses as an IPv6 address as a whole is replaced as
  that address, without brackets, before the port rule is tried.

### `crates/sagiri-core/src/rules/hostname.rs`, `email.rs`

- A label may contain `_` where it may contain `-`. The canonical form and the seed are
  as for every other label; the `_` is copied like a `-`.
- The two characters `\n`, `\t` and `\r` directly before a chain or an email address are
  a boundary: the name starts after them. This mirrors the percent-escape boundary that
  `chains` already has.

## Out of scope

- `build\.acme-corp\.com` (a name inside a regular expression) and `dc=acme-corp,dc=com`
  (a name as LDAP components).
- A zero-width or filler character inside a name.

## Design notes

- **Underscore: check the golden vectors first.** `golden_email` has
  `first_last+tag-1@mail.acme.co.uk`, where the underscore is in the local part and not
  in the domain. A name such as `snake_case.rs` must stay untouched; `rs` is an ambiguous
  top-level domain, and the test below pins more of them. If accepting `_` changes the
  replacement of a name that is replaced today (`my_build.acme-corp.com` gives
  `my_ovone…` today and something else afterwards), that is a changed replacement for an
  existing key: then this part moves to the scheme label of ticket 0071 and the report
  says so.
- **Escapes.** `C:\new\table.com` is the false positive to look at: `\n` and `\t` are
  also path separators followed by a letter on Windows. The report states how such paths
  come out before and after.

## Acceptance criteria

Unit tests:

- [x] `url.rs`, `unbracketed_ipv6_host_is_replaced`: the output for
      `http://2001:db8:42::17/x` has the replacement of the bare address as host.
- [x] `hostname.rs`, `escape_before_a_name_is_a_boundary`: in the JSON line above, both
      names get the replacements of the bare names and both `\n` are unchanged.
- [x] `hostname.rs`, `underscore_is_part_of_a_label`, or the note in the report that this
      part moved to ticket 0071.
- [x] `hostname.rs`, `identifiers_stay_untouched`: nothing is reported for
      `snake_case.rs`, `my_module.py`, `foo_bar.name` and `std::net_util.io`. Done for the
      first three; `std::net_util.io` moved with the underscore part (note below).

And:

- [x] Every golden vector passes unchanged.
- [x] `scripts/check.sh` passes.

### Notes on the implementation

- **Underscore part and `std::net_util.io` moved out.** Both change `sagiri/v1`
  replacements: `my_build.acme-corp.com` gives `my_ovone.fase-efup.com` today, and
  `util.io` in `std::net_util.io` is reported today, with the same structure as
  `acme.com` in `my_acme.com`. Under a new scheme alone they need a scheme-aware
  detection, and `Rule::detect` does not know the scheme. Ticket 0075 (underscore in a host label under a scheme-aware detect) takes them.
- **IPv6 host: after the port split, not before.** Deviating from the scope ("before the
  port rule is tried"), the whole host is tried as an IPv6 address only when the split
  into host and port does not give an address. So this part changes no replacement that
  `sagiri/v1` gives today:
  `http://2001:db8:42::17:80/x` stays address `2001:db8:42::17` plus port `:80`, and
  `http://2001:db8:42::17/x` gets the replacement of the bare address. The test pins both.
- **Escapes.** A name or address after `\n`, `\t` or `\r` now starts after the escape.
  On Windows paths that changes `sagiri/v1` outputs (test key): `C:\new\table.com` gave
  `C:\new\detem.com` and gives `C:\new\tdufi.com` (the name is `able.com`);
  `C:\ntable.com` gave `C:\urukar.com` and gives `C:\ndetem.com`. Nothing more stays in
  the clear than the letter of the escape.
