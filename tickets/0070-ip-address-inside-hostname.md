---
id: "0070"
title: Replace an IP address inside a hostname as that address
status: todo
depends_on: ["0071"]
---

# 0070 — Replace an IP address inside a hostname as that address

## Why

A value inside a value of another kind follows the rule that wins the overlap. An address
written inside a hostname is replaced as hostname labels: digits become digits, one for
one. The number of digits of every octet survives, and the result has nothing to do with
the replacement of the same address standing alone.

Listed as an open point of the security review baseline and confirmed at commit `5feb6b7`:

```
changed  | 10.20.30.40.nip.io
      -> | 43.82.68.32.dun.io
changed  | 40.30.20.10.in-addr.arpa
      -> | 83.31.82.93.in-addr.arpa
changed  | ip-10-20-30-40.ec2.internal
      -> | ip-57-93-41-50.em5.internal
changed  | 10.20.30.40
      -> | 10.2.29.47
```

Two consequences. A reader who sees the bare address and the name in one text cannot tell
that they belong together, although Sagiri promises that the same value gets the same
replacement everywhere. And because each label is seeded with what is to its right, a
reader who can get chosen text obfuscated recovers the address label by label in at most
4 × 256 tries, instead of one try per address.

The decision after the review: an address inside a hostname gets the replacement of the
bare address.

**This ticket changes replacements for existing keys.** It may only be merged under the
new scheme label that ticket 0071 introduces.

## Scope

### `crates/sagiri-core/src/rules/hostname.rs`

Under the new scheme label, `pseudonymize` recognises three notations of an IPv4 address
that the IPv4 rule would replace, and writes the mapped address (`pseudonymize_v4`) in the
same notation:

| Notation | Example | Output |
|---|---|---|
| Four leading numeric labels | `10.20.30.40.nip.io` | the four octets of the mapped address as labels |
| Four reversed labels before `in-addr.arpa` | `40.30.20.10.in-addr.arpa` | the mapped address, reversed |
| Four numbers joined by `-` inside one label | `ip-10-20-30-40.ec2.internal` | the same label with the octets of the mapped address |

- The other labels are replaced as before. Their seed is the original text to their
  right, as today.
- An address that the IPv4 rule never replaces (`127.0.0.1.nip.io`) is kept.
- The shape of the address labels is not kept: the mapped octets have their own number of
  digits.
- Under `sagiri/v1` nothing changes.

### `.claude/skills/sagiri-security-review/references/guarantees.md`

- The hostname row already states the rule. The row of this ticket is removed from
  "Decided, not yet in the code".

### `README.md`

- The section of ticket 0048, hostname row: an address inside a name is replaced like the
  address alone.

## Out of scope

- IPv6 inside a name (`ip6.arpa`, dashed forms).
- Hexadecimal or decimal forms (`0a141e28.nip.io`).
- A hostname inside an address-like label that is no address (`build-10-2.acme-corp.com`).

## Design notes

- **Dashed labels need a strict pattern**: exactly four decimal numbers from 0 to 255,
  joined by single `-`, at the start of the label or after a `-`, at the end of the label
  or before a `-`. `v1-2-3-4-rc1` has a letter prefix on the first number and is not an
  address; `node-10-20-30-40` is one. The test pins both directions.
- **The block is visible**, as for a bare address: that is in the budget.
- **Golden vectors of `sagiri/v1` are unchanged.** The new label gets vectors for the
  three notations.

## Acceptance criteria

Under the new label:

- [ ] `address_in_name_maps_like_the_bare_address`: for the three notations, the address
      read back from the output equals `pseudonymize_v4` of the original address.
- [ ] `kept_address_in_name_is_kept`: `127.0.0.1.nip.io` keeps its four labels.
- [ ] `not_an_address`: `v1-2-3-4-rc1.acme-corp.com` and `300.1.2.3.acme-corp.com` are
      replaced as ordinary labels.
- [ ] New golden vectors for the three example lines.

And:

- [ ] Under `sagiri/v1`, every golden vector passes unchanged.
- [ ] `guarantees.md` and the README are updated as described.
- [ ] `scripts/check.sh` passes.
