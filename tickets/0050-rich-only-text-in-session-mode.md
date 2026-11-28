---
id: "0050"
title: Document that text offered only in a rich or legacy format is left untouched
status: todo
depends_on: ["0021"]
---

# 0050 — Document that text offered only in a rich or legacy format is left untouched

## Why

Session mode replaces a selection only when its owner offers one of the six plain-text
targets that `arboard` asks for (`clipboard/targets.rs`, `TEXT_TARGETS`). A selection that
offers text only as `text/html`, `text/rtf`, `COMPOUND_TEXT`, `text/x-moz-url` or
`text/plain` in another charset counts as "no text" and is left as it is, without a
notice. The README lists files, images and file names as unchanged, and nothing else.

Found by the security review at commit `5feb6b7` (finding 11, medium; guarantee G6), on a
private Xvfb display: with `xclip -selection clipboard -t text/html -i rich.html` as
owner, `read` gave `Ok(Other)`, `on_change` gave `Skipped`, the notices were `[Started]`,
and the HTML with `<a href="https://db1.acme-corp.com/x">` was still readable.

Whether such a selection should be cleared instead is an open point of the review
baseline. This ticket documents today's behaviour and pins it, so that the limit is at
least known.

## Scope

### `README.md`

- Session mode, "Rules and limits": content that offers no plain text is not changed.
  That includes text that a program offers only as HTML, RTF or in a legacy encoding.
  Programs that copy text normally offer plain text as well; a program or web page that
  offers only a rich format is not covered.

### `.claude/skills/sagiri-security-review/references/guarantees.md`

- Accepted limits: the row for files and images names this case and the README section.
- Open points: the entry stays until the second option is decided.

## Out of scope

- Clearing a selection that has a rich text target and no plain one.
- Reading and converting HTML or RTF.

## Design notes

- **Why not clear right away.** A selection with `text/html` only is rare and may be
  content the user wants to keep (a drawing program's own format with an HTML preview).
  Clearing it needs the decision.

## Acceptance criteria

- [ ] The README states the limit in the list of session rules.
- [ ] X11 test `rich_only_selection_is_left_alone` in `tests/session_x11.rs`: an owner
      with only a `text/html` target keeps the selection, and the session's stderr has no
      failure line. The test name and a comment say that this pins a documented limit.
- [ ] `guarantees.md` is updated as described.
- [ ] `scripts/check.sh` and `scripts/x11-test.sh` pass.
