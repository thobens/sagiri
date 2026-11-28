---
id: "0045"
title: Detect email addresses and IP addresses next to percent escapes
status: done
depends_on: ["0006", "0007"]
---

# 0045 — Detect email addresses and IP addresses next to percent escapes

## Why

The leakage budget says that the query values of a URL are replaced. A value is replaced
as a whole only when no other rule finds anything in it: `replace_query` (`url.rs`) runs
the engine on the value and falls back to `mimic` only if that changed nothing. When
another rule replaces a part, the rest stays.

Found by the security review at commit `5feb6b7` (finding 6, high; guarantee G4):

```
changed  | https://build.acme-corp.com/?email=jane.doe%40acme-corp.com
      -> | https://ovone.fase-efup.com/?email=jane.doe%40fase-efup.com
changed  | https://build.acme-corp.com/?dsn=admin:hunter2@10.20.30.40:5432
      -> | https://ovone.fase-efup.com/?dsn=admin:hunter2@10.2.29.47:5432
```

`%40` is how every browser and form encodes `@`, so the local part of an email address in
a query survives regularly. The same happens outside a URL:
`jane.doe%40acme-corp.com` gives `jane.doe%40fase-efup.com`, and `%2F10.20.30.40` is kept.

This ticket closes the part that needs no change of an existing replacement. The rest is
listed under "Out of scope".

## Scope

### `crates/sagiri-core/src/rules/email.rs`

- An address whose separator is written `%40` is detected, in a URL and in plain text.
  The canonical form is the address with `@`; the output keeps `%40`.
- The replacement equals the replacement of the same address written with `@`, apart
  from the separator.

### `crates/sagiri-core/src/rules/ip.rs`

- A percent escape (`%` and two hex digits) directly before an address is a boundary: the
  address after `%2F`, `%3D` or `%20` is detected. This mirrors what the hostname rule
  does for chains (`chains` in `hostname.rs`).

### `README.md`

- No change here. Ticket 0048 states what a query value keeps.

## Out of scope

- **Replacing the rest of a query value that another rule replaced in part** (the
  password in the `dsn` line above). It changes `url_escape_vector` and replacements for
  existing keys, so it is a breaking change. It is a candidate for the scheme label of
  ticket 0071.
- Other encodings: JSON escapes, HTML entities, double percent-encoding.
- `%2B` in front of a phone number.

## Design notes

- **Golden vectors are not affected.** `url_escape_vector` has no `%40` and no address
  after an escape. `url.rs::escape_boundary_does_not_cover_ip_rules` pins today's miss
  for the IP rules and is rewritten.
- **Detecting more is not a changed replacement.** The domain of the `%40` address is
  mapped as before; the local part is replaced in addition.

## Acceptance criteria

Unit tests in `email.rs`:

- [ ] `percent_encoded_separator_is_detected`: `jane.doe%40acme-corp.com` is reported as
      one range, in plain text and inside `https://a.test/?email=…`.
- [ ] `percent_encoded_address_maps_like_the_plain_one`: the outputs for
      `jane.doe%40acme-corp.com` and `jane.doe@acme-corp.com` are equal after replacing
      `%40` by `@`.

Unit tests in `ip.rs`:

- [ ] `escape_is_a_boundary`: `%2F10.20.30.40` and `x%3D2001:db8:42::17` each report the
      address; `%2F10.20.30.40` maps the address like the bare one.
- [ ] `rejection_table` passes with its other rows unchanged.

And:

- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
