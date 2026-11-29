---
id: "0061"
title: Refuse a control socket in a directory that others can enter
status: done
depends_on: ["0020"]
---

# 0061 — Refuse a control socket in a directory that others can enter

## Why

Whoever can connect to the control socket can send `stop` or `quit` and so end the
protection for the person at the keyboard. The socket is protected by its directory: mode
0700, created by Sagiri. That holds for the default path only.

Found by the security review at commit `5feb6b7` (finding 21, low; guarantee G7, another
user on the same machine), in `session/control.rs` and `sagiri-core/src/paths.rs`:

- `Listener::bind` creates a missing parent with mode 0700 and leaves an existing one as
  it is. A directory with mode 0777 stayed 0777.
- The socket is bound and then tightened to 0600 by path. Under strace with umask 000 the
  order was `bind`, `listen`, `chmod`: a connection made in between is queued and served.
- `XDG_RUNTIME_DIR=/tmp` is accepted, and `--socket` takes any path.
- The client trusts whatever listens at the path and prints up to 256 bytes of an `error`
  reason as they are.

The default path is safe: `$XDG_RUNTIME_DIR/sagiri` inside a runtime directory that is
0700 by specification. A symlink or a regular file at the socket path is refused.

## Scope

### `crates/sagiri/src/session/control.rs`

- `Listener::bind` inspects the parent directory after creating or finding it: it must be
  a directory owned by the current user that group and others cannot enter (no bits of
  `0o077`). Otherwise `bind` fails with a new `BindError` variant whose message names the
  directory and the required mode.
- With such a directory the window between `bind` and `chmod` no longer matters; the
  order stays.
- The client (`request`) prints a server reason only if it is one of the three fixed
  texts; any other reply is `BadReply`.

### `README.md`

- At `--socket`: the directory of the socket must belong to the user and have mode 0700.

## Out of scope

- Checking the directories above the parent.
- Peer credentials on the socket.

## Design notes

- **The owner is read from the directory's metadata and compared with the owner of a file
  Sagiri just created**, or with the metadata of the process's own `/proc/self` where
  available. `libc::getuid` is not available without `unsafe`; `rustix` in the tree has a
  safe `getuid`, and as a direct dependency it would be named in the report.
- `tempfile` 3.27 creates a `TempDir` with the default mode (0755 under umask 022), not
  0700. The tests that bind a socket in a temporary directory therefore create it with
  `tempfile::Builder::permissions(0o700)`.

## Acceptance criteria

Unit tests in `session/control.rs`:

- [ ] `shared_directory_is_refused`: `bind` in a directory with mode 0755 and with mode
      0777 fails with the new variant, and no socket file is left.
- [ ] `socket_directory_is_created_0700` and `socket_file_is_0600` pass unchanged.
- [ ] `unknown_server_reason_is_a_bad_reply`: a fake server that answers
      `error CANARY-7f3a` makes `request` return `BadReply`.

And:

- [ ] `tests/session.rs`: `run --socket` into a 0755 directory exits 1 and names the
      directory.
- [ ] `scripts/check.sh` and `scripts/x11-test.sh` pass.
