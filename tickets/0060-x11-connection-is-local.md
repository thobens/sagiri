---
id: "0060"
title: Refuse an X display that is reached over TCP in session mode
status: todo
depends_on: ["0021"]
---

# 0060 — Refuse an X display that is reached over TCP in session mode

## Why

Sagiri promises to be local only: no process opens a network connection. For the X11
connection that depends on `DISPLAY`. `x11rb` (`RustConnection::connect(None)`, called in
`session/x11.rs`, `session/x11_tray.rs` and `clipboard/targets.rs`) connects like this:

- `DISPLAY=:N`: the Unix socket `/tmp/.X11-unix/XN` first, and if that fails, TCP to
  `localhost:6000+N`.
- `DISPLAY=host:N`: TCP only. `ssh -X` sets `localhost:10.0`.

Found by the security review at commit `5feb6b7` (finding 20, low; guarantee G7, another
user on the same machine). Read from the source of `x11rb-protocol` 0.13.2
(`parse_display/connect_instruction.rs`) and `x11rb` 0.13.2 (`rust_connection/stream.rs`);
not reproduced by running.

When the Unix socket of a local display cannot be reached (a stale `DISPLAY`, a container
without `/tmp/.X11-unix`), the session process connects to whoever listens on that TCP
port of the loopback interface. Any local user can listen there, feed chosen text into the
session and read its obfuscation.

## Scope

### `crates/sagiri/src/session/backend.rs` (`detect`)

- `sagiri-session run` accepts a `DISPLAY` of the forms `:N`, `:N.S`, `unix:N` and
  `unix:N.S`. Any other value ends `run` with status 1 and a message that names the
  reason (a display with a host part is reached over the network) and not the value.
- The session's own connections are opened with the explicit protocol form `unix/:N`
  (`unix/:N.S` to keep the screen), which has no TCP fallback in `x11rb`, in the three
  places named above. Every accepted `DISPLAY` form is turned into that form. Plain
  `unix:N` cannot be passed on: `x11rb-protocol` 0.13.2 reads it as the path of a socket
  file `N` relative to the working directory.

### `README.md`

- Session mode, "Rules and limits": session mode needs a local X display; a forwarded
  display (`ssh -X`) is refused.

### `.claude/skills/sagiri-security-review/references/guarantees.md`

- G7 names the X display as the one connection, over a Unix socket. "Network" in
  `channels.md` already notes the host form.

## Out of scope

- `sagiri` and `sagiri-cli` with a clipboard: `arboard` opens that connection itself and
  cannot be given a display without changing the environment, which needs `unsafe`. The
  README states that their clipboard access follows `DISPLAY`.
- `RestrictAddressFamilies=AF_UNIX` in the systemd unit (ticket 0062).

## Design notes

- `targets.rs` is also used by `sagiri-cli`. There the explicit form is used when
  `DISPLAY` has one of the local forms, and the query returns `Offer::Unknown` otherwise.
- `x11rb` 0.13.2 resolves `unix/:0` to `Socket("/tmp/.X11-unix/X0")` only, and `:0` to
  that socket plus `Hostname("localhost", 6000)` (checked by running against the
  workspace's `x11rb`). A unit test pins the conversion of each accepted form.

## Acceptance criteria

- [ ] Unit test `display_forms` in `session/backend.rs`: the four local forms are
      accepted; `localhost:10.0`, `host:0` and `tcp/host:0` are refused.
- [ ] `tests/session.rs`: `run` with `DISPLAY=localhost:10.0` exits 1, stdout is empty,
      and stderr does not contain `localhost:10.0`.
- [ ] `scripts/x11-test.sh` passes (its display has the form `:N`).
- [ ] `guarantees.md` and the README are updated as described.
- [ ] `scripts/check.sh` passes.
