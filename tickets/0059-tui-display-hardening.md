---
id: "0059"
title: Sanitize every line the review screen draws, and test the panic hook
status: done
depends_on: ["0011"]
---

# 0059 — Sanitize every line the review screen draws, and test the panic hook

## Why

The review screen shows pasted text. Characters that act on the terminal or change how
text is displayed must not reach it, so that the screen shows what will be copied.
`ui.rs` has `is_unsafe` and `sanitize` for that. Three gaps remain.

Found by the security review at commit `5feb6b7` (finding 19, low; guarantee G1 and the
terminal channel):

- The status line `Cannot read the clipboard: {e}` (`tui/app.rs`) is drawn without
  `sanitize`. In a test with `TestBackend`, ESC, BEL and U+202E in a message were dropped,
  but by `ratatui`, not by Sagiri, and no Sagiri test covers it.
- `is_unsafe` misses characters that reach the cell buffer and are invisible or change
  the layout: U+2028, U+2029, U+FE0F, the variation selectors from U+E0100, U+17B4,
  U+180B, U+0338, U+2800, U+FFFC, U+070F. U+FFA0, U+1D173 and U+2065 are hidden silently
  instead of shown as `·`.
- The panic hook (`tui/mod.rs`, `install_panic_hook`) withholds the panic message, because
  it could quote text from the buffer. Nothing tests that.

## Scope

### `crates/sagiri/src/tui/ui.rs`, `app.rs`

- Every string that is drawn passes through `sanitize`: the status line and any error
  text included.
- `is_unsafe` covers the characters above. Where a Unicode property describes the set
  (default-ignorable code points, line and paragraph separators), a range table derived
  from it is preferred over single characters; the comment names the property.

### `crates/sagiri/src/tui/mod.rs`

- The body of the panic hook becomes a function that takes the panic info and a writer,
  so that a test can call it.

## Out of scope

- Width of East Asian and combining characters.
- Bracketed paste: what a terminal that does not strip the end marker lets a paste do.

## Acceptance criteria

Unit tests in `tui/ui.rs`:

- [ ] `status_line_is_sanitized`: a message with ESC, BEL and U+202E is drawn with `·`
      in their places.
- [ ] `invisible_characters_are_shown`: each character listed above is drawn as `·`.
- [ ] `control_characters_are_not_rendered` and `format_characters_are_not_rendered` pass
      unchanged.

Unit test in `tui/mod.rs`:

- [ ] `panic_report_withholds_the_message`: the function called with a panic whose
      message is `CANARY-7f3a` writes text that does not contain `CANARY` and does
      contain the location.

And:

- [ ] `scripts/check.sh` passes.
