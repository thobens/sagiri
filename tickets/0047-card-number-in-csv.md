---
id: "0047"
title: Detect a card number between commas
status: done
depends_on: ["0008"]
---

# 0047 — Detect a card number between commas

## Why

The card rule does not report a number that has `,` or `.` with a digit on the other side
(`card.rs`, `decimal_before` and `decimal_after`). The guard protects decimal fractions:
`12.4111111111111111`, and `12,4111…` where a comma is the decimal sign. It also rejects a
card number in an unquoted CSV line next to a numeric column.

Found by the security review at commit `5feb6b7` (finding 8, high; guarantee G5):

```
kept     | 1001,4111111111111111,12/26
kept     | 4111111111111111,123
kept     | amount 12.50,4111111111111111
changed  | 1001;4111111111111111;123
      -> | 1001;4304232033165444;123
```

The full number gets out of a comma-separated export, the most common export format.

## Scope

### `crates/sagiri-core/src/rules/card.rs`

- The guard for `.` is unchanged.
- The guard for `,` no longer applies when the candidate is a complete field: the run of
  digits has 13 to 19 digits without a separator inside, passes the Luhn check and has a
  known brand prefix. A fraction with that many digits that is also a valid card number is
  not a realistic number.
- A grouped number (`4111 1111 1111 1111`) keeps the comma guard as it is.

## Out of scope

- A card number next to another group of digits separated by a space
  (`4111 1111 1111 1111 123`). That is a design decision of ticket 0008; ticket 0048
  states it in the README.
- Other separators: `.` between groups, a no-break space (ticket 0055).

## Design notes

- **Golden vectors are not affected**: detection only.
- **Why the Luhn check is enough.** One in ten digit strings passes it, and the brand
  prefix and the length narrow that further. A decimal number with 13 or more digits
  after the comma is rare in itself.
- `card.rs::rejects_non_cards` pins `12.4111111111111111` and stays; a row for
  `12,4111111111111111` changes from rejected to detected, and the report names it.

## Acceptance criteria

Unit tests in `card.rs`:

- [ ] `card_between_commas_is_detected`: each of `1001,4111111111111111,12/26`,
      `4111111111111111,123` and `7,4111111111111111` reports exactly the 16 digits.
- [ ] `fraction_after_a_dot_is_still_rejected`: `12.4111111111111111` reports nothing.
- [ ] `grouped_number_after_a_comma_is_still_rejected`: `12,4111 1111 1111 1111` reports
      nothing.

And:

- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
