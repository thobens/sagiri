---
id: "0041"
title: Treat a text read that times out as a failure
status: todo
depends_on: ["0015", "0031"]
---

# 0041 — Treat a text read that times out as a failure

## Why

In session mode a text that cannot be replaced must not stay on the selection: the
selection is cleared and the user is told. A read that times out escapes this rule.

`arboard` waits 4 s for the owner's answer and 10 ms between the chunks of a large (INCR)
transfer. When either runs out it returns `Error::ContentNotAvailable`, the same error as
for a selection without text. `probe` (`clipboard.rs`) maps that error to `Probe::Absent`,
`classify` turns `Offer::Text` with `Probe::Absent` into `Content::Other`, and
`Session::on_change` returns `Outcome::Skipped`: nothing is written, nothing is cleared,
no notice is shown.

Found by the security review at commit `5feb6b7` (finding 2, high; guarantee G6), on a
private Xvfb display with the real `SystemClipboard` and `Session`:

| Owner | `read` | `on_change` | Notices |
|---|---|---|---|
| `xclip -selection clipboard -i` holding 2 MB of text (3 of 3 runs) | `Ok(Other)` after 25 s | `Skipped` | `[Started]` |
| The same with 300 kB | `Text` | `Replaced` | `[Started]` |
| `xsel` holding 2 MB | `Text` | `Replaced` | `[Started]` |
| An owner that lists text targets and never answers | `Ok(Other)` after 4 s | `Skipped` | `[Started]` |

Ticket 0015 accepted "a timed-out read is `Other`" before session mode existed. Ticket
0031 states the opposite for text. The decision after the review: a text read that fails
or times out is a failure.

## Scope

### `crates/sagiri/src/clipboard.rs`

- `classify`: `Offer::Text` with a text probe of `Probe::Absent` is an error with the
  fixed text of `TEXT_READ_FAILED`. The owner said it has text and did not deliver it.
- `Offer::Unknown` with `Probe::Absent`: an error if the selection has an owner,
  `Content::Other` if it has none (an empty clipboard). Where it cannot be told whether
  there is an owner, `Content::Other`, as today.
- `Offer::NoText` stays `Content::Other` without a text request (ticket 0031).
- An empty text (`Probe::Found("")`) stays `Content::Other`.

### `README.md`

- Session mode, "Rules and limits": a text that cannot be read in time is cleared and
  reported like every other failure. A very large copy from a slow program can end that
  way.

Nothing changes in `session/core.rs`: an `Err` from `read` already ends in `fail`.

## Out of scope

- Longer or configurable time-outs. They are constants of `arboard`.
- Reading the selection without `arboard`.
- The time the session thread is blocked by a slow owner.

## Design notes

- **`sagiri-cli --in clipboard`** uses the same `classify`. A timed-out read there now
  exits 1 with "the selection could not be read as text" instead of the message for a
  selection without text. Both are exit status 1.
- **Why the owner matters for `Unknown`.** At session start the clipboard is often empty.
  That must not clear anything or show a notice.
- `classify_no_text_is_other` pins today's rule and is rewritten.
- **Golden vectors are not affected.**

## Acceptance criteria

Unit tests in `clipboard.rs`:

- [ ] `offered_text_that_is_absent_is_an_error`: `classify(Absent, Offer::Text, Absent)`
      is an error whose message is the fixed text and nothing else.
- [ ] `unknown_offer_without_owner_is_other` and `unknown_offer_with_owner_is_an_error`.
- [ ] The table test of ticket 0031 for `Offer::NoText` passes unchanged.

Unit test in `session/core.rs`:

- [ ] `read_failure_clears_and_notifies` passes unchanged.

X11 test in `tests/session_x11.rs`:

- [ ] `silent_text_owner_is_cleared`: an owner that lists `UTF8_STRING` and never answers
      a conversion request; after the session handled the change, the selection has no
      owner or holds no text, and the session's stderr has the line of
      `Notice::ClipboardCleared`.

And:

- [ ] `scripts/check.sh` and `scripts/x11-test.sh` pass.
- [ ] `guarantees.md`: the row of this ticket is removed from "Decided, not yet in the
      code".

## Test plan

- The silent owner is a small x11rb program inside the test; no large transfer and no
  sleep longer than the time-out of `arboard`.
