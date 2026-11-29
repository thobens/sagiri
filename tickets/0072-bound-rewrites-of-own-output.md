---
id: "0072"
title: Bound the rewrites of Sagiri's own output that other programs copy back
status: done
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
- When the bound is reached, the other program keeps the selection with what it offers.
  A program that re-offers what it read from Sagiri offers text only. A program that
  re-owns after every change of owner and adds rich formats of its own keeps them: no
  bounded number of writes can end with Sagiri's write last against such a program
  (decided by the user, see "Decision" below).
- Text that is not one of Sagiri's outputs is never affected by the bound: it is obfuscated
  as before.

### Tests

- Unit tests with the fake clipboard: an owner that re-owns the selection with the same
  text after every write ends after a bounded number of writes; an owner that copies the
  output back once is taken over once; new text from the same owner is still obfuscated.
- A test for the text with a finding: the clipboard does not drift into the replacement of
  the replacement.
- An X11 test under `scripts/x11-test.sh` with a small x11rb owner that copies
  `UTF8_STRING` with `text/html`, and takes the selection back after each change of owner,
  offering the targets it read from the current owner (like a clipboard manager or a
  selection synchroniser).
- A test that an owner which always re-offers its own `text/html` after every change gets
  at most the bounded number of writes.
- G6 in `guarantees.md` and the README section "Session mode" state the exception as an
  accepted limit.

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
  stop and report it: it is a decision about G6. It was impossible; see "Decision".
- **No content in memory longer than needed.** Recent outputs are kept in memory only, like
  the last write today, and never logged or written to disk.

## Decision

Decided by the user during implementation. Against a program that re-owns the selection
after every change of owner and always offers `text/html` of its own, every write of
Sagiri, and every clear, is answered by one more takeover, so the selection can end without
that `text/html` only if Sagiri writes without end. The bound wins: such a program gets the
bounded number of writes and its formats stay. This is an accepted limit of G6, stated in
`guarantees.md` and in the README. The X11 test for "no `text/html` afterwards" uses a
realistic owner that re-offers the targets it read from the current owner.

Second decision by the user, after review round 1. A count alone also stopped cleaning a
person's repeated copies: a link whose label has no finding (`Dashboard`) is an output
after its first write, so the fourth copy-back of a link with that label kept its
`text/html` and the link target in it, and only a text that was not an output reset the
counts. Therefore:

- The session reads the rich data of each copy-back (every target but the plain-text and
  meta targets) and keeps, in memory only, a keyed hash of it per selection and per
  output. A copy-back whose rich data differs from the last one seen for that output is a
  new copy and starts the count again; one whose rich data cannot be read counts as
  different. A program that re-offers the same rich data still reaches the bound.
- Any text other than the last one read from the selection resets the counts, not only a
  text that is not an output.
- README "Session mode", G6 and the budget row state what still keeps rich formats: an
  owner that offers the same output with identical rich data more than `MAX_TAKEOVERS`
  times in a row, text without a finding included; rich formats can carry content that is
  not in the text (link targets).

Third decision, by the coordinator after review round 2. Rich data that cannot be read
or differs every round never reached the bound, and the read of the rich data had no
overall time limit:

- A hard backstop: after `HARD_TAKEOVERS` = 16 rewrites in a row of the same output on
  one selection, with any rich data and no other text in between, the output counts as
  own. Pinned by `takeovers_end_at_backstop`.
- The whole read of the rich data ends after one second (`RICH_TIMEOUT`) and is then
  unknown. Pinned by the X11 test `x11_slow_rich_owner_is_taken_over_in_time`.
- README, G6 and the budget row state both numbers, what is always cleaned, what ends at
  3, what ends at 16, and what then stays; G6 names the keyed hash of the last text read.

## Acceptance criteria

- [ ] `reowning_owner_ends_after_bound`: a fake owner that takes the selection back with the
      same text after each write causes at most the bounded number of writes.
- [ ] `output_copied_back_once_is_taken_over_once`: the 0040 behaviour for a single copy
      stays.
- [ ] `output_with_finding_does_not_drift`: the text with a finding that comes back is not
      obfuscated a second time.
- [ ] `new_text_from_reowning_owner_is_obfuscated`: the bound does not affect new text.
- [ ] An X11 test under `scripts/x11-test.sh` with an owner that re-owns after each change
      of owner and re-offers the targets it read ends, and the selection offers no
      `text/html` afterwards.
- [ ] A test shows that an owner which always re-offers its own `text/html` after every
      change gets at most the bounded number of writes.
- [ ] The open point "A program that keeps taking the selection back" is removed from
      `guarantees.md`, G6 states the bound and the exception, and the README section
      "Session mode" states the exception.
- [ ] Tests pin the reset rules: a different text, also another recent output, resets the
      counts (`different_text_resets_the_counts`); text without a finding reaches the bound
      (`output_without_finding_reaches_bound`); different rich data resets
      (`different_rich_data_resets_the_count`, X11
      `x11_same_label_with_new_link_is_always_cleaned`); identical rich data reaches the
      bound (`identical_rich_data_reaches_bound`, X11
      `x11_same_link_copied_again_reaches_bound`); unreadable rich data counts as different
      (`unknown_rich_data_counts_as_different`).
- [ ] Unknown and always-different rich data end at the backstop of 16 rewrites
      (`takeovers_end_at_backstop`), and the read of the rich data ends after one second
      in all (`x11_slow_rich_owner_is_taken_over_in_time`).
- [ ] `scripts/check.sh` and `scripts/x11-test.sh` pass.

## Test plan

- Unit tests next to the tests of 0040 in `session/core.rs`, with a fake-clipboard switch
  that re-owns the selection after each write.
- The X11 test on a private Xvfb display started by `scripts/x11-test.sh`, never on the real
  desktop clipboard.
