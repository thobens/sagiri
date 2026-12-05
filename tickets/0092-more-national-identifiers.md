---
id: "0092"
title: Built-in formats for the Dutch BSN, the French NIR and the UK National Insurance number
status: done
depends_on: ["0090"]
---

# 0092 — Built-in formats for the Dutch BSN, the French NIR and the UK National Insurance number

## Why

Ticket 0090 adds the identifier rule with two formats. More national identifiers are
needed. The three here fit the format description of 0090 with at most one new checksum
each and no new kind of constraint, so each is a description, a checksum and golden
vectors.

## Scope

### `crates/sagiri-core/src/rules/ident.rs`

New checksums in `Checksum`:

- `Mod11Weighted` (the Dutch "11-proof"): weights 9, 8, … 2, −1 over the 9 digits; the
  sum is divisible by 11.
- `Mod97Key`: the last two digits equal `97 − (number formed by the other digits mod 97)`.

New position class in `Pos`: `LetterIn(first, last)`, a letter from a range (`A` to `D`
for the last letter of the NINO), drawn with `below(n)` for the `n` letters of the range.
The existing classes and how they are drawn do not change.

A draw for which `Mod11Weighted` has no check digit (the weighted sum of the other digits
leaves 10) is drawn again, like a draw that breaks a constraint.

Choice of the format that replaces a value: the first format, in the order of the rule,
that accepts the value without a keyword; only if there is none, the first that accepts
it after a keyword (the contiguous form of a format with `Bare::AfterKeyword`). With
`us_ssn` and `nl_bsn` both enabled, a contiguous BSN is replaced as a BSN, the same as its
separated forms.

New built-in formats:

| id | Default | Shape | Checksum | Notes |
|---|---|---|---|---|
| `nl_bsn` | on | 9 digits; `.`, group space or contiguous; groups 4-2-3 or 3-3-3 | `Mod11Weighted` | `bare = Always`. First digit not `0`. One description per grouping, both under the id `nl_bsn` |
| `fr_nir` | on | 15 digits; group space or contiguous; groups 1-2-2-2-3-3-2 | `Mod97Key` | First digit `1` or `2`; month `00` to `12`, `20` to `42` or `50` to `99`, as listed in the DGFiP "Nomenclature des codes, annexe 2 : NIR" (January 2023), which reproduces the rules of the INSEE register; the doc comment of the format names that source. The Corsican department codes `2A`/`2B` are out of scope |
| `uk_nino` | **off** | 2 letters, 6 digits, 1 letter `A`-`D` (`LetterIn('A', 'D')`); group space or contiguous; groups 2-2-2-2-1 | none | Constraints: first letter not `D F I Q U V`, second not `D F I O Q U V`; prefixes `BG GB KN NK NT TN ZZ` excluded, all as *not equal* on the prefix field. `bare = AfterKeyword(["NINO", "NI number", "NI no", "national insurance", "national insurance number", "national insurance no"])`. Off by default: no checksum |

The constraints of `fr_nir` and `uk_nino` must fit the constraint kinds of 0090 (*not
equal*, *not in range*). A constraint that does not fit is a reason to stop and report,
not to add a new constraint kind in this ticket.

### Documentation

- `README.md` "What is replaced" and "What each kind keeps": the three formats.
- `guarantees.md`, Identifier row: `fr_nir` replaces sex, year and month of birth and the
  place of birth along with the rest; nothing but the length and separators is kept.

## Out of scope

- The German Steuer-ID: its rule on repeated digits (in the first ten digits exactly one
  digit occurs twice or three times) is a constraint kind that 0090 does not have.
- The Swedish personnummer and other numbers that start with a birth date: a replacement
  must be a valid date, which needs a date constraint.
- The Spanish DNI/NIE (`Mod23Letter`), the Italian codice fiscale.
- Corsican NIR numbers (`2A`, `2B`).

These stay on the backlog until a ticket adds the constraint kinds they need.

## Design notes

- **NIR keeps nothing.** The first 13 digits encode sex, year and month of birth, and
  place of birth. Keeping any of them reveals personal data.
- **NINO is off by default.** Without a checksum, `AB 12 34 56 C` shaped strings in other
  contexts match. For the same reason its contiguous form needs a keyword, as for
  `us_ssn`. A bare `NI` is not a keyword: it is too common a word and abbreviation.
- **BSN groupings.** A format description has one list of groups, so the groupings 4-2-3
  and 3-3-3 are two descriptions under the id `nl_bsn`. They share the domain, so a
  number gets the same replacement in either grouping; only the first takes the
  contiguous form.
- **NINO last letter as a range class.** With *not equal* constraints for `E` to `Z`, 22 of
  26 draws of the last letter were rejected and about 5.7 % of replacements fell back to
  the smallest allowed values after 32 draws. A letter drawn from `A` to `D` needs no
  rejection; only the prefix is rejected (303 of 676 pairs), so the fallback runs with a
  probability of (303/676)^32, about 7·10^-12. For the NIR (sex and month) it is about
  0.24 %, and for the BSN (first digit and the 11-proof) about 2·10^-24.
- **Keyword-gated formats come last when replacing.** A contiguous BSN is also a
  contiguous SSN after a keyword. Taking `us_ssn` first, by the order of `BUILTIN`, gave
  a replacement that fails the 11-proof and differs from that of the spaced form.
- **Test data.** BSN: `111222333` and `123456782`, widely used test numbers that pass the
  11-proof. NIR: made-up numbers whose key is computed in the test. NINO:
  `QQ 12 34 56 C` is excluded by its prefix and serves as a negative case; positive cases
  are made up and use a prefix that the rules allow.

## Acceptance criteria

- [ ] For each format: detected and replaced in every allowed separator style; the
      replacement keeps length and separators, passes the checksum and breaks no
      constraint; the spaced and contiguous forms get the same replacement.
- [ ] Negative cases per format: checksum fails (BSN, NIR), a constraint fails (each
      constraint at least once), wrong length, next to a letter or digit.
- [ ] `uk_nino` is off by default and detected with `enabled` listing it.
- [ ] Property tests per format: the replacement is valid and differs from the original.
- [ ] Golden vectors in `golden_ident.rs`: three per format, under both schemes.
- [ ] Every existing golden vector passes unchanged, those of 0090 included.
- [ ] `scripts/check.sh` passes.
