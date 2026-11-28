---
id: "0040"
title: Recognise the session's own write by ownership, not by text
status: done
depends_on: ["0019", "0021"]
---

# 0040 — Recognise the session's own write by ownership, not by text

## Why

Session mode promises that copied text comes back as plain text, because a rich format can
carry originals (link targets, for example). A second copy with the same visible text
breaks that promise.

`Session::on_change` (`session/core.rs`) decides that a change is its own write by
comparing the text of the selection with `last_written`. A text without a finding is
written back unchanged and remembered. When any program then copies the same plain text
again, the comparison matches, `on_change` returns `Outcome::Own` and writes nothing. That
program stays the owner of the selection, and its `text/html` target survives.

Found by the security review at commit `5feb6b7` (finding 1, high; guarantee G6) and
reproduced on a private Xvfb display with a throwaway program that drives the real
`SystemClipboard` and `Session`:

| Step | Result |
|---|---|
| Owner offers `UTF8_STRING` = `Dashboard` and `text/html` = `<a href="https://grafana.db1.acme-corp.com/d/CANARY-7f3a">Dashboard</a>`; the session starts | plain text only, HTML gone |
| The owner copies the same content again | `on_change` = `Own`, notices `[Started]`, targets `TARGETS UTF8_STRING text/html`, the HTML with the link target is readable |
| Control: plain text `Dashboard on db1.acme-corp.com` | `Replaced`, HTML gone |

It needs no crafted input and no setting: a link label copied twice, or two links with the
same label, pasted into a program that takes HTML.

## Scope

### `crates/sagiri/src/clipboard.rs`, `clipboard/targets.rs`

- A way to ask which X11 window owns a selection, next to `offer`. It returns nothing where
  the owner cannot be determined (no X11, a failed request, no owner).
- `SelectionClipboard` gains what the session needs to tell "the owner is still the one
  that held the selection right after the last `write_text`" from "another program owns
  it". The fake clipboard of the tests models an owner that changes with every `set` and
  with every write.

### `crates/sagiri/src/session/core.rs`

- A change is `Outcome::Own` only if the text equals `last_written` **and** the selection
  is still owned by the window that owned it right after the session's last write.
- Where the owner cannot be determined, the comparison by text stays as it is. Writing
  again in that case would produce a change event per write and never end.
- Everything else is unchanged: `last_written` holds obfuscated text only, per selection.

## Out of scope

- Keeping rich formats that hold no finding (backlog).
- Wayland and macOS: session mode does not run there.

## Design notes

- **Why the owner and not the list of targets.** Sagiri's own offer comes from `arboard`
  and can change with an update. The owner window is the fact the question is about.
- **The owner is read after the write**, not taken from `arboard`, which does not expose
  its window.
- **Golden vectors are not affected.** No derivation changes.
- `recopied_output_is_not_reprocessed` pins the comparison by text. It is rewritten to
  the new rule: the same text from another owner is replaced again.

## Acceptance criteria

Unit tests in `session/core.rs`:

- [ ] `same_text_from_another_owner_is_written_again`: after a `Replaced` of a text
      without a finding, a `set` of the same text by another owner gives `Replaced`, and
      the write count is 2.
- [ ] `own_write_is_not_reprocessed` passes unchanged.
- [ ] `unknown_owner_falls_back_to_text`: with a clipboard that reports no owner, the
      second change with the same text gives `Own`.

X11 test in `tests/session_x11.rs`, run by `scripts/x11-test.sh`:

- [ ] `repeated_rich_copy_loses_html`: an owner that offers plain text without a finding
      and a `text/html` target copies twice; after the second copy the selection offers
      no `text/html` target.

And:

- [ ] `scripts/check.sh` and `scripts/x11-test.sh` pass.
- [ ] `guarantees.md`: the row of this ticket is removed from "Decided, not yet in the
      code".

## Test plan

- The X11 test needs an owner with two targets. `xclip` serves one target per process; a
  small x11rb owner inside the test is the expected route.
