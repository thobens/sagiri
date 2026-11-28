---
id: "0062"
title: Harden the systemd user unit
status: todo
depends_on: ["0033"]
---

# 0062 — Harden the systemd user unit

## Why

The session process holds the key and every text that is copied while it runs. Its unit
(`packaging/systemd/sagiri-session.service.in`) carries one hardening directive,
`NoNewPrivileges=yes`.

Found by the security review at commit `5feb6b7` (finding 22, low; guarantees G1, G2 and
G7). `systemd-analyze security --user --offline=true` on the rendered unit reports
"Overall exposure level: 9.0 UNSAFE". Two gaps matter for Sagiri:

- **Core dumps.** A core of `sagiri-session` holds the key and clipboard text. An abort
  (stack overflow, failed allocation, a panic while panicking) produces one. With
  `systemd-coredump` it is stored under `/var/lib/systemd/coredump`. Nothing in the
  repository limits it.
- **Address families.** "Local only" is a property of the code and of the dependency
  tree. Nothing enforces it at run time.

Ticket 0033 left sandboxing out because most of it "needs privileges a user manager does
not have". That is true for directives that need namespaces. Resource limits and system
call filters work in a user manager once `NoNewPrivileges` is set.

## Scope

### `packaging/systemd/sagiri-session.service.in`

Added to `[Service]`, each only if the start test below passes with it:

- `LimitCORE=0`
- `RestrictAddressFamilies=AF_UNIX`
- `MemoryDenyWriteExecute=yes`
- `LockPersonality=yes`
- `SystemCallArchitectures=native`
- `RestrictRealtime=yes`
- `RestrictSUIDSGID=yes`
- `UMask=0077`

A comment above the block says what each group is for.

### `README.md`, "Starting with systemd"

- One sentence: the unit switches core dumps off and allows only Unix sockets. A session
  process started from the window manager config has neither; `ulimit -c 0` in the start
  line is the equivalent for core dumps.

## Out of scope

- Directives that need a mount or user namespace: `PrivateNetwork`, `ProtectSystem`,
  `ProtectHome`, `PrivateTmp`.
- `SystemCallFilter`: the set that `arboard`, `x11rb` and `notify-send` need is not
  established.
- Limiting core dumps of `sagiri` and `sagiri-cli` from inside the process.

## Design notes

- **`notify-send` is a child of the service** and inherits every restriction. It talks to
  the session bus over a Unix socket, so `AF_UNIX` is enough. The start test covers it.
- **`RestrictAddressFamilies=AF_UNIX` and a forwarded display** exclude each other; ticket
  0060 refuses such a display anyway.
- A directive that makes the service fail on one of the tested systems is left out, and
  the report names it and the error.

## Acceptance criteria

- [ ] The unit renders (`make install DESTDIR=<tmp>`) and `systemd-analyze verify --user`
      accepts the rendered file.
- [ ] Start test, by hand, on a machine with a user manager and X11: the service starts,
      `sagiri-session toggle` prints `active`, a copy is replaced, and a notification
      appears. The report names the distribution and the systemd version.
- [ ] `systemd-analyze security --user --offline=true` on the rendered unit: the exposure
      level before and after is in the report.
- [ ] `scripts/check.sh` passes, and the `Makefile` test of the unit rendering, if there
      is one, passes.
