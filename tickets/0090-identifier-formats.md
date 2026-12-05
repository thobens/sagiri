---
id: "0090"
title: Identifier rule driven by format descriptions, with the Swiss AHV number and the US SSN
status: todo
depends_on: ["0089"]
---

# 0090 — Identifier rule driven by format descriptions, with the Swiss AHV number and the US SSN

## Why

National identifiers are on the backlog. The rules for cards, IBANs and phone numbers each
repeat the same steps: find groups of digits or letters joined by one separator, strip
the separators, check length and checksum, keep a prefix, redraw the other positions from
`pseudo().stream`, recompute the check characters and put the separators back. Only the
tables and the checksum differ.

A Swiss AHV number (`756.1234.5678.97`) and a US social security number (`219-09-9999`) fit
the same steps:

| | CH AHV | US SSN |
|---|---|---|
| Shape | `756` + 10 digits, groups 3-4-4-2 | 9 digits, groups 3-2-4 |
| Separators | `.`, a group space, or none | `-`, a group space, or none |
| Fixed part | the literal `756` | none |
| Field constraints | none | area not `000`, `666` or `9xx`; group not `00`; serial not `0000` |
| Checksum | EAN-13 (GS1 mod 10) over all 13 digits | none |

Instead of one hand-written rule per country, this ticket adds one rule that reads a
*format description*. A new country is then a new description, a closed set of checksum
algorithms and constraints in code, and golden vectors. Ticket 0091 lets users describe
formats of their own in the config.

## Scope

### `crates/sagiri-core/src/rule.rs`

- New variant `Kind::Identifier`, id `identifier`, label `ID`. It goes **last**, after
  `Kind::Phone`, so that the order of every existing kind, and with it the overlap tiebreak
  of `engine.rs`, stays as it is. `Kind::ALL` grows to 10.

### `crates/sagiri-core/src/rules/ident.rs` (new)

- `IdFormat`: a public description of one format. Fields (names may change, the content
  may not):
  - `id`: stable machine name (`ch_ahv`, `us_ssn`). It is part of the HMAC domain and never
    changes once shipped.
  - `groups`: the canonical value as a sequence of groups; each position is a digit, an
    upper-case letter, a letter or digit, or a literal character (`756`).
  - `separators`: which separators may stand between groups (any of the group spaces of
    `rules/mod.rs`, `-`, `.`, `/`), and whether the contiguous form is allowed. One
    separator style per value, as for cards.
  - `checksum`: a `Checksum` enum. This ticket implements `None` and `Gs1Mod10`. The enum is
    built so that `Luhn`, `Iso7064Mod97`, `Iso7064Mod11_10`, `Mod11` (weights) and
    `Mod23Letter` can be added without changing the format type.
  - `check`: the canonical positions that hold check characters (the last digit for AHV).
  - `constraints`: a list of `Constraint` values over a range of canonical positions:
    *not equal to* a value, and *not in* a numeric range.
  - `bare`: when the contiguous form is detected. `Always`, or `AfterKeyword(&[..])`: only
    when one of the listed words, as a whole word and in any case, ends at most 16
    characters before the value. Separated forms are always detected.
- `IdentifierRule`: holds a list of formats and implements `Rule` for `Kind::Identifier`.
  - `IdentifierRule::new(ids)`: the built-in formats named by `ids`; an unknown id is an
    error that names its position, never the id itself.
  - `IdentifierRule::default()`: the built-in formats that are on by default (see below).
  - `BUILTIN`: the list of built-in formats, public, each with a doc comment.
- **Detection.** Compile each format with its separator styles to one regex per style
  (`LazyLock` or built once in `new`). The character before and after a match is not
  alphanumeric, and a match is not part of a decimal number or of a longer hyphenated or
  dotted number (`<digit>.` / `<digit>-` before, `.<digit>` / `-<digit>` after). Then check
  literals, constraints and the checksum on the canonical form. Two formats that match the
  same range report it once.
- **Canonical form.** The characters without separators, upper case.
- **Replacement.**
  - Literal positions stay. Every other position that is not a check position is drawn
    by class from `pseudo().stream("id/<format id>", canonical)`: `below(10)` for a digit,
    `below(26)` for a letter, `below(36)` for a letter or digit, left to right.
  - If the draw breaks a constraint, the next draw from the same stream replaces the whole
    value. After 32 draws the rule sets each broken field to the smallest allowed value.
    The replacement never breaks a constraint and never equals the original (same identity
    fallback as the card rule).
  - The check characters are recomputed.
  - Separators and letter case are put back as in the original.
- Detection is linear in the length of the text for a fixed set of formats. `tests/cost.rs`
  gets a case with a long run of digit groups.

### Built-in formats

| id | Default | Notes |
|---|---|---|
| `ch_ahv` | on | Literal `756`, then 10 digits; groups 3-4-4-2; `.`, group space or contiguous; `Gs1Mod10` over 13 digits; `bare = Always` |
| `us_ssn` | **off** | 9 digits; groups 3-2-4; `-`, group space or contiguous; no checksum; the constraints in the table above; `bare = AfterKeyword(["SSN", "SSNs", "social security", "social security number", "social security no"])` |

`us_ssn` has no checksum: any `ddd-dd-dddd` with valid fields matches, which also covers
some order and reference numbers. It is therefore off unless the user turns it on.

### `crates/sagiri-core/src/rules/mod.rs`

- `default_rules()` appends `IdentifierRule::default()` after the phone rule.

### `crates/sagiri-core/src/config.rs`

- `RuleToggles` gains `identifier: bool`, default `true`; `[rules] identifier = false`
  switches every identifier format off.
- New table `[identifiers]` with one key `enabled`: the ids of the built-in formats to
  run. Missing means the formats that are on by default. An empty list runs none. An
  unknown id is a `ConfigError::Invalid` with the key `identifiers.enabled[N]` and a fixed
  text; the id itself is not echoed (ticket 0057).
- `Config`'s hand-written `Debug` shows the number of enabled ids, as for `allow`.

### `crates/sagiri/src/setup.rs` and the TUI

- `setup.rs` replaces the default `IdentifierRule` with `IdentifierRule::new` when the
  config names `[identifiers] enabled`, and drops it when `[rules] identifier = false`.
- `tui/ui.rs`: a colour for `Kind::Identifier` that differs from every other kind.

### Documentation

- `README.md`: "What is replaced, and what is not" (list, "What each kind keeps", remove
  national identifiers from "What is not replaced" where AHV and SSN are now covered, and
  say which other identifiers still are not), and "Configuration" (`[identifiers]`,
  `[rules] identifier`, SSN off by default and why).
- `.claude/skills/sagiri-security-review/references/guarantees.md`: an Identifier row in
  the leakage budget. Kept: the literal positions (`756`), the length, the grouping and the
  separators, the letter case. Replaced: every other position; check characters
  recomputed. Same replacement for: the canonical form, per format. Also: a format without
  a checksum that is off by default is an accepted limit (an SSN stays in the clear until
  `us_ssn` is enabled), and the SSN value space is small enough to enumerate with the key,
  as for IPv4.

## Out of scope

- User-defined formats in the config (ticket 0091).
- Built-in formats other than `ch_ahv` and `us_ssn` (ticket 0092).
- Moving the card, IBAN or phone rule onto `IdFormat`.
- Showing the format (`AHV`, `SSN`) next to the kind in the TUI or in `Finding`.
- A scheme gate: the new kind runs under every scheme. It changes no replacement that an
  existing key produced, it only replaces values that stayed in the clear before, and
  `[rules] identifier = false` gives the old output back.

## Design notes

- **One kind, many formats.** Each format as its own `Kind` would grow `Kind`,
  `Kind::ALL`, `RuleToggles`, `[rules]` and the TUI colours with every country. One kind with
  a list of formats keeps all of them fixed; formats are chosen in `[identifiers]`.
- **Domain per format.** `id/<format id>` keeps the streams of two formats apart and cannot
  collide with the existing domains (`card`, `iban`, `phone`, ...). A user format of ticket
  0091 gets its own prefix.
- **The stream is drawn left to right, one `below(n)` per position.** This is the order the
  card and IBAN rules use, so that they could later move onto this rule without changing a
  golden vector.
- **AHV keeps only `756`.** It is the country prefix and identical in every AHV number;
  nothing else is kept.
- **SSN keeps nothing.** The area number once told the state of issue.
- **Constraint fallback.** Rejection sampling keeps the output uniform over the valid
  values; the bound of 32 draws keeps `replace` bounded. For SSN one draw fails with a
  probability of about 11 %, so the fallback practically never runs, but it is tested.
- **Test data.** AHV: `756.1234.5678.97`, the example number used in descriptions of the
  AHV number format. SSN: `078-05-1120` and `219-09-9999`, numbers printed in advertising that the
  Social Security Administration has voided.

## Acceptance criteria

- [ ] `ahv_detected_and_replaced`: `756.1234.5678.97`, `756 1234 5678 97` (also with
      U+00A0 and U+202F) and `7561234567897` are detected; each replacement starts with
      `756`, keeps length and separators, and passes the EAN-13 check.
- [ ] The dotted, spaced and contiguous AHV of one number get the same digits.
- [ ] Not detected: `756.1234.5678.98` (check fails), `757.1234.5678.97` (wrong prefix),
      `756.1234.5678.97.1`, `1.756.1234.5678.97`, `A756.1234.5678.97`,
      `756.1234-5678.97` (mixed separators).
- [ ] `ssn_off_by_default`: with the default config `078-05-1120` stays.
- [ ] `ssn_detected_when_enabled`: with `enabled = ["us_ssn"]`, `078-05-1120`,
      `219 09 9999` and `SSN: 219099999` are detected and replaced; every replacement keeps
      the separators and breaks no constraint.
- [ ] Not detected with `us_ssn` enabled: `000-12-3456`, `666-12-3456`, `912-34-5678`,
      `123-00-4567`, `123-45-0000`, `219099999` without a keyword before it,
      `2024-01-1234`, `12-219-09-9999`.
- [ ] `constraint_fallback_is_valid`: a format whose constraints reject nearly every draw
      gets a valid replacement that differs from the original.
- [ ] Property tests: for random valid AHV numbers and random valid SSNs the replacement is
      valid, keeps the shape and differs from the original.
- [ ] `[identifiers] enabled = ["xx_unknown"]` fails with the key `identifiers.enabled[0]`
      and an error text that does not contain `xx_unknown`.
- [ ] `[rules] identifier = false` turns off AHV and SSN.
- [ ] Golden vectors in `crates/sagiri-core/tests/golden_ident.rs`, with the test key, for
      three AHV numbers and three SSNs, under `sagiri/v1` and under `sagiri/v2`.
- [ ] Every existing golden vector passes unchanged.
- [ ] `tests/cost.rs` covers a long run of digit groups.
- [ ] Every new public function has an example that runs as a doc test;
      `tests/doc_examples.rs` passes without a new entry in `EXCEPTIONS`.
- [ ] `scripts/check.sh` passes.
