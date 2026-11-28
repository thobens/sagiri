---
id: "0072"
title: Bound the rewrites of Sagiri's own output that other programs copy back
status: todo
depends_on: ["0040"]
---

# 0072 — Bound the rewrites of Sagiri's own output that other programs copy back

## Why

Since ticket 0040, session mode counts a change as its own write only if the text matches
its last write and the selection still has the owner it had right after that write. A
program that copies the same text again becomes a new owner, and the session writes again,
so that rich formats such as `text/html` do not survive (G6).

Some programs take the selection back on every change: clipboard managers and selection
synchronisers. Before 0040, their copy of Sagiri's output was answered with `Own`. Now each
takeover leads to one more write, and the cycle need not end:

- with any text, if the program reacts to each change of owner: every round is one more
  write of the same text;
- with a text that has a finding, also if the program reacts only to new text: each round
  obfuscates the replacement of the previous round, so the text changes every time and
  drifts away from "the same original always gets the same replacement".

Found by the reviewer of ticket 0040 and recorded as an open point in
`.claude/skills/sagiri-security-review/references/guarantees.md` ("A program that keeps
taking the selection back"). No test covers it; `x11_does_not_loop` covers Sagiri's own
write only.

## Scope

### `crates/sagiri/src/session/core.rs`

- The session stops rewriting text that is one of its own outputs when another owner keeps
  offering it back. The bound is per selection.
- A copy of Sagiri's output by another program is still taken over at least once, so that
  its rich formats do not survive (the behaviour of 0040 for the common case of a person
  copying the output again in an editor).
- When the bound is reached, the selection keeps text only: the session never leaves
  another program's `text/html` or other rich format of that text in place. If keeping that
  promise needs one more write than the bound allows, the design notes below say which wins.
- Text that is not one of Sagiri's outputs is never affected by the bound: it is obfuscated
  as before.

### Tests

- Unit tests with the fake clipboard: an owner that re-owns the selection with the same
  text after every write ends after a bounded number of writes; an owner that copies the
  output back once is taken over once; new text from the same owner is still obfuscated.
- A test for the text with a finding: the clipboard does not drift into the replacement of
  the replacement.
- An X11 test under `scripts/x11-test.sh` with a small x11rb owner that takes the selection
  back after each change, offering `UTF8_STRING` and `text/html`.

## Out of scope

- Detecting specific clipboard managers by name or window class.
- Wayland and macOS behaviour, beyond keeping the existing tests green.
- The race fallback of 0040, where the owner after a write reads unchanged ("A write whose
  owner reads unchanged" in `guarantees.md`).

## Design notes

- **Recognise output, not owners.** The session knows what it wrote. A text equal to one of
  its recent outputs (for example the last few per selection) is output, whoever offers it.
  Output that comes back from another owner is taken over to drop its rich formats, but it
  is not obfuscated again: the session writes the same text, so a text with a finding does
  not drift.
- **The bound.** Writing the same text again ends the cycle for a program that reacts only
  to new text. For a program that reacts to every change of owner, a count of takeovers of
  the same output per selection ends it. The implementer picks the number and states it in
  the doc comment; a small one (two or three) is enough.
- **What wins at the bound.** If the other owner still offers `text/html` when the bound is
  reached, the session clears the rich formats by one final text-only write and then answers
  `Own` for that text until a new text arrives. If that is impossible without another round,
  stop and report it: it is a decision about G6.
- **No content in memory longer than needed.** Recent outputs are kept in memory only, like
  the last write today, and never logged or written to disk.

## Acceptance criteria

- [ ] `reowning_owner_ends_after_bound`: a fake owner that takes the selection back with the
      same text after each write causes at most the bounded number of writes.
- [ ] `output_copied_back_once_is_taken_over_once`: the 0040 behaviour for a single copy
      stays.
- [ ] `output_with_finding_does_not_drift`: the text with a finding that comes back is not
      obfuscated a second time.
- [ ] `new_text_from_reowning_owner_is_obfuscated`: the bound does not affect new text.
- [ ] An X11 test under `scripts/x11-test.sh` with an owner that re-owns after each change
      ends, and the selection offers no `text/html` afterwards.
- [ ] The open point "A program that keeps taking the selection back" is removed from
      `guarantees.md`, and G6 states the bound.
- [ ] `scripts/check.sh` and `scripts/x11-test.sh` pass.

## Test plan

- Unit tests next to the tests of 0040 in `session/core.rs`, with a fake-clipboard switch
  that re-owns the selection after each write.
- The X11 test on a private Xvfb display started by `scripts/x11-test.sh`, never on the real
  desktop clipboard.
