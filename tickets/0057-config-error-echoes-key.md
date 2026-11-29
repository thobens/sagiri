---
id: "0057"
title: Do not echo an unknown config key as it was typed
status: done
depends_on: ["0012"]
---

# 0057 — Do not echo an unknown config key as it was typed

## Why

Error messages name files, keys and positions, never content. For an unknown key the
message of the `toml` crate is passed through (`config.rs`, the branch for
`unknown field`), and that message quotes whatever stands in key position. A value typed
on the wrong side of `=`, or a term pasted into the file without a key, is printed. Control
characters in it reach the terminal unchanged.

Found by the security review at commit `5feb6b7` (finding 17, low; guarantee G1, reader of
diagnostics):

```
$ printf 'CANARY-7f3a = "x"\n' > config.toml
sagiri: …/config.toml: line 1, column 1: unknown field `CANARY-7f3a`, expected one of `allow`, `terms`, `rules`, `session`
```

A key written as `"\u001b[31mRED"` reaches stderr with the raw escape character. Under
systemd the line lands in the journal on each of the five restarts.

The echo is intended, so that a typo can be found
(`structural_errors_name_the_key_and_hide_values`). The position already finds it.

## Scope

### `crates/sagiri-core/src/config.rs`

- The message for an unknown key is built by Sagiri: `unknown key`, followed by the
  expected keys of that table. The key as typed is shown only if it consists of ASCII
  letters, digits, `_` and `-` and has at most 32 characters; otherwise the message says
  `unknown key` and relies on line and column.
- The list of expected keys comes from the same place as today or from a fixed table per
  section; it never comes from the file.

## Out of scope

- Other messages of the config loader: they already name the key and hide the value.

## Design notes

- **Why still show a short plain key.** `term = [...]` instead of `terms` is the common
  mistake, and seeing `term` helps. A key of that form cannot carry a control character,
  and 32 characters bound what a misplaced value can leak.

## Acceptance criteria

Unit tests in `config.rs`:

- [ ] `unknown_key_is_named_when_plain`: `term = ["x"]` gives a message with line,
      column and `term`.
- [ ] `unknown_key_is_hidden_when_not_plain`: for a key with a space, with an escape
      character, with a non-ASCII letter and with 40 letters, the message contains line
      and column and no part of the key.
- [ ] `structural_errors_name_the_key_and_hide_values` passes, adjusted to the new text.

And:

- [ ] `tests/config.rs::unknown_key_exits_1_with_empty_stdout` passes.
- [ ] `scripts/check.sh` passes.
