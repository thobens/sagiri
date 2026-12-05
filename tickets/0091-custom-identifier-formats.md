---
id: "0091"
title: Identifier formats of the user's own in the config
status: done
depends_on: ["0090"]
---

# 0091 — Identifier formats of the user's own in the config

## Why

Ticket 0090 makes an identifier format a description that one rule reads. Many
identifiers that end up in pasted text are not national ones: employee numbers, customer
numbers, contract and policy numbers, internal asset tags. Each organisation has its own,
and Sagiri cannot ship them. With the format description in place, a user can write such
a format in the config instead of asking for a new rule.

## Scope

### `crates/sagiri-core/src/config.rs`

- `[identifiers]` gains `custom`, an array of tables:

  ```toml
  [[identifiers.custom]]
  id = "acme_employee"      # [a-z0-9_]{1,32}, unique, not the id of a built-in format
  pattern = "EMP-######"    # '#' digit, 'A' upper-case letter, '?' letter or digit,
                            # ' ', '-', '.', '/' group boundary, '\A' the literal letter
                            # A; any other ASCII letter or digit is literal
  separators = ["-", ""]    # optional; "" allows the contiguous form; default: the
                            # boundary character of the pattern, or [""] without one
  checksum = "luhn"         # optional; "none", "gs1_mod10" or "luhn"; default "none"
  keep = 0                  # optional; leading non-literal positions kept; default 0
  keywords = []             # optional; with no checksum, the contiguous form is detected
                            # only after one of these words (as `bare` in 0090); needed
                            # when there is no checksum and only that form is allowed
  ```

- In `pattern`, a space, `-`, `.` or `/` is a group boundary, not a literal:
  `"756 #### #### ##"` and `"756.####.####.##"` are both the AHV format with groups
  3-4-4-2, and `"EMP-######"` has the groups `EMP` and `######`. Without a boundary
  character the pattern is one group. Which separators a value may use between groups
  comes from `separators` only, one style per value as in 0090: with
  `separators = ["-", ""]`, `"EMP-######"` matches `EMP-123456` and `EMP123456`. When
  `separators` is omitted, the default is the boundary character the pattern uses (a
  space meaning the group spaces), or `[""]` if the pattern has none.
- Literals are ASCII letters or digits only. `\` is valid only before `A` (`\A` is the
  literal letter `A`); a literal backslash is not allowed.
- Every custom format runs when `[rules] identifier` is on; `enabled` applies to built-in
  formats only.
- Checksums are the closed `Checksum` enum of 0090, with every algorithm it has at this
  point, plus `Checksum::Luhn`, added by this ticket: the last digit is the Luhn check
  digit over all digit positions; digits only. It reuses the Luhn routine of
  `rules/card.rs`. Config names: `none`, `gs1_mod10`, `luhn`. The config never defines
  arithmetic.
- Validation, each a `ConfigError::Invalid` that names the key
  (`identifiers.custom[2].pattern`) and a fixed text, never a value from the file:
  - `id` malformed, duplicate, or equal to a built-in id;
  - `pattern` empty, longer than 64 characters, with no `#`, `A` or `?`, with fewer than
    6 non-literal positions, or with a trailing `\`;
  - `pattern` with `\` before any character other than `A`; a character that is neither
    an ASCII letter or digit nor a pattern character; a boundary at the start or end;
    more than one kind of boundary character (`"AB-##.##"`); two boundaries in a row;
  - `separators` with an entry other than `""`, `"-"`, `"."`, `"/"`, `" "`;
  - unknown `checksum`, or a checksum that does not fit the pattern (for example
    `luhn` on a pattern with letters);
  - `keep` not below the number of non-literal positions that are not check positions;
  - no `checksum` and no `keywords` while only the contiguous form is allowed (a pattern
    with one group, or `separators = [""]`): it could never be detected. The error names
    `identifiers.custom[N].keywords`.
- `Debug` of `Config` shows the number of custom formats, not their content: a pattern can
  carry an internal prefix.

### `crates/sagiri-core/src/rules/ident.rs`

- `IdFormat` can be built from a parsed custom entry (`IdFormat::parse` or a
  `TryFrom`); the parser is public with a doc test.
- `IdFormat::keep` (leading non-literal positions kept) is supported for every format;
  the built-ins keep 0.
- The HMAC domain of a custom format is `id-custom/<id>`, distinct from every built-in
  domain.
- `IdentifierRule::new` takes the built-in ids and the custom formats.

### `crates/sagiri/src/setup.rs`

- Pass the custom formats to `IdentifierRule::new`.

### Documentation

- `README.md` "Configuration": the `[[identifiers.custom]]` table with one example, the
  pattern syntax, and a warning that a broad pattern without a checksum replaces
  unrelated numbers.
- `guarantees.md`, Identifier row: a custom format keeps its literal characters and its
  first `keep` positions, as the user chose; the rest as for built-in formats.

## Out of scope

- Regular expressions in the config.
- Constraints in the config (only built-in formats have them).
- Per-format colours or labels in the TUI.

## Design notes

- **A small pattern language instead of a regex.** A regex can describe values that the
  replacement cannot rebuild (alternations, optional parts, lengths that vary). The
  pattern fixes length and class at each position, so every match has a replacement of
  the same shape, and the config cannot slow down detection.
- **At least 6 non-literal positions.** With fewer, a pattern matches common short
  numbers and the replacement space is small enough to guess from the output.
- **Literal characters are kept.** They are the user's own prefix (`EMP-`) and the reason
  a reader recognises the value. A user who wants a literal hidden adds it as a term.

## Acceptance criteria

- [ ] `custom_format_replaced`: with the example table above, `EMP-123456` and `EMP123456`
      (when `""` is allowed) are detected; the replacement keeps `EMP`, the separator and
      the length, and passes Luhn when `checksum = "luhn"`.
- [ ] `custom_format_keep`: with `keep = 2`, the first two non-literal digits stay.
- [ ] Every validation case above fails with the expected key; no error text contains a
      value from the file (one test per case, table-driven).
- [ ] A custom format and a built-in format with the same shape get different
      replacements for the same value (domain separation).
- [ ] `Debug` of a config with a custom format contains neither its `id` nor its
      `pattern`.
- [ ] Every new public function, the pattern parser included, has an example that runs as
      a doc test; `tests/doc_examples.rs` passes without a new entry in `EXCEPTIONS`.
- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
