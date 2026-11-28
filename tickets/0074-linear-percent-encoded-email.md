---
id: "0074"
title: Make the percent-encoded email detection linear, and keep never-replaced addresses after an escape
status: todo
depends_on: ["0045"]
---

# 0074 — Make the percent-encoded email detection linear, and keep never-replaced addresses after an escape

## Why

Ticket 0045 added `%40` as an email separator and made a percent escape a boundary for the
IP rules. Its last review found two problems that were left when the fix rounds ran out.

**The email rule is quadratic in the length of the input.** `%`, digits and letters are
local-part characters, so a `%40` sits inside a run of local-part characters, unlike `@`.
For every `%40`, `local_start` (`rules/email.rs`) walks back over the whole run, and
`local_from` runs `rfind("..")` over it. The look-ahead that keeps `a%40b.com@c.org` as
one address also trims forward over the rest of the run and calls `local_start` again.
Measured with a debug build:

| Input | Time |
|---|---|
| `a%40` × 5,000 | 1.8 s |
| `a%40` × 10,000 | 7.5 s |
| `a%40` × 20,000 (80 kB) | 29.9 s |
| `a@` × 20,000 | 0.04 s |

A URL-encoded JSON query value with 2,000 `%40` addresses (65 kB) takes 8.9 s; the same
text with `@` takes 0.17 s. Ticket 0043 classed such paths as high severity: in session
mode the original stays on the clipboard while `obfuscate` runs. `tests/cost.rs` has no
`%40` case to catch it.

**A never-replaced address before an escape is now partly replaced.** The doc comment of
`Ipv4Rule` says that when the escape's digits and the text after them form an address,
that longer match wins. The code lets it win only when it is a *reported* address. When
the whole run is an address that is never replaced, the part after the escape is replaced:

```
%127.0.0.1         -> %12112.13.244.64     (master: unchanged)
%255.255.255.255   -> %25158.106.247.142   (master: unchanged)
%ff02::1           -> %ff2:719:…           (master: unchanged)
```

Nothing leaks, but text that master kept is changed, and the public doc says otherwise.

## Scope

### `crates/sagiri-core/src/rules/email.rs`

- Each run of local-part characters is scanned a bounded number of times, whatever the
  number of `%40` in it: the run start, the last `..` and the last separating escape are
  computed once per run (or tracked incrementally) instead of once per separator.
- Every behaviour pinned by the tests of 0045 stays: `percent_encoded_separator_is_detected`,
  `percent_encoded_address_maps_like_the_plain_one`, `separating_escape_ends_the_local_part`,
  `lone_address_keeps_its_escapes` and `allowed_address_is_kept_in_both_spellings`.
- `u8::try_from(hi * 16 + lo).unwrap_or(0)` in the escape decoding says what is meant
  (the value cannot exceed 255; a fallback of 0 must not count as a separating escape).

### `crates/sagiri-core/src/rules/ip.rs`

- When the escape's digits and the text after them form an address, that whole run wins
  whether or not it is reported: an address after the escape is not reported where the
  whole run is a never-replaced address. Same rule for IPv4 and IPv6, matching the doc
  comments.

### `crates/sagiri-core/tests/cost.rs`

- A case `a%40` × n (about 400 kB) and a case of an encoded address list joined by `%2C`,
  under the same limit as the other cases.

## Out of scope

- Any change to which `%40` or `@` addresses are detected, or to their replacements.
- Other encodings than percent escapes.

## Acceptance criteria

- [ ] `worst_case_inputs_finish` includes the two new `%40` cases and passes.
- [ ] Every test of 0045 passes unchanged.
- [ ] `never_replaced_run_before_escape_is_kept` in `ip.rs`: `%127.0.0.1`,
      `%255.255.255.255` and `%ff02::1` are left unchanged, and `%2010.0.0.1` still
      reports `10.0.0.1`.
- [ ] Golden vectors unchanged.
- [ ] `scripts/check.sh` passes.
- [ ] The report gives the release-build time for `a%40` × n at 1 MB.

## Test plan

- Cost cases in `tests/cost.rs`, unit tests in `ip.rs` next to `escape_is_a_boundary`.
