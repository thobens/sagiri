---
id: "0055"
title: Accept a no-break space between the groups of a number
status: todo
depends_on: ["0008", "0009"]
---

# 0055 — Accept a no-break space between the groups of a number

## Why

The phone, card and IBAN rules accept only an ASCII space, and for some of them `-` or
`.`, between the groups of a number (`phone.rs`, `card.rs`, `iban.rs`). Web pages and
word processors typeset numbers with a no-break space so that they do not wrap. A number
copied from there is not detected.

Found by the security review at commit `5feb6b7` (finding 15, medium; guarantee G5). With
U+00A0 between the groups:

```
kept     | +41 79 123 45 67
kept     | 4111 1111 1111 1111
kept     | DE89 3704 0044 0532 0130 00
```

In session mode this is the plausible case: text copied from a browser.

## Scope

### `crates/sagiri-core/src/rules/phone.rs`, `card.rs`, `iban.rs`

- U+00A0 (no-break space) and U+202F (narrow no-break space) are accepted wherever an
  ASCII space is accepted between groups today.
- The canonical form is unchanged (digits only, or the IBAN without spaces), so a number
  gets the same replacement whichever space it is written with.
- The output keeps the separator characters of the original.
- The rule that a card number uses one kind of separator throughout stays.

## Out of scope

- Other separators: `/` in a phone number, `-` in an IBAN, `.` in a card number,
  parentheses around a country code.
- Other space characters (thin space, figure space).
- Text in scripts without spaces and internationalised names. Ticket 0048 states them in
  the README.

## Design notes

- **Both characters are multi-byte in UTF-8.** The rules walk bytes today; the ranges
  they report must stay on character boundaries. The engine drops a range that is not,
  which would turn a mistake into a silent miss, so the tests check the reported ranges.
- **Golden vectors are not affected**: no vector has these characters, and the canonical
  forms do not change.

## Acceptance criteria

Unit tests, one per rule file:

- [ ] `no_break_space_is_a_separator`: for U+00A0 and U+202F, the line above for that
      rule reports one range that covers the whole number.
- [ ] `no_break_space_maps_like_a_space`: the output equals the output for the same
      number with ASCII spaces after replacing the separators.
- [ ] A mix of ASCII space and no-break space in one card number is not reported.

And:

- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
