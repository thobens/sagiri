---
id: "0083"
title: Start the enabled systemd unit in an X session that never reaches graphical-session.target
status: done
depends_on: ["0033", "0062", "0081", "0082"]
---

# 0083 — Start the enabled systemd unit in an X session that never reaches graphical-session.target

## Why

Reported by the owner: after a restart of the laptop `sagiri-session` was not running,
although the unit was enabled, and `systemctl start` offered no unit of that name.

Seen on that machine (Manjaro, systemd 262, LightDM, plain i3 on X11, Sagiri installed with
`sudo make install`):

- `systemctl --user is-enabled sagiri-session.service` prints `enabled`, the unit is
  `inactive (dead)`, and its journal has no entry since the boot.
- `systemctl --user is-active graphical-session.target` prints `inactive`. The only
  `[Install]` line of the unit is `WantedBy=graphical-session.target`. A window manager
  session that never starts that target never starts the unit. The process had been
  running before the restart only because it was started by hand.
- The user manager does have `DISPLAY` and `XAUTHORITY`:
  `/etc/X11/xinit/xinitrc.d/50-systemd-user.sh` imports them when the X session starts.
  The conditions of the unit are met; nothing asks for the start.
- `systemctl start` without `--user` talks to the system manager, which does not know a
  user unit.

The README names the cause and a line for the i3 config
(`exec --no-startup-id systemctl --user start sagiri-session.service`). An enabled unit
that silently stays off until that line is found is a trap for a tool whose job is to be
running: the user copies text and believes that session mode is at hand.

After this ticket an install into a system prefix starts the enabled unit in every X
session whose start-up sources `/etc/X11/xinit/xinitrc.d`, with no line in the window
manager's config.

## Scope

### `packaging/xsession/90-sagiri-session.sh`

A POSIX shell fragment that the X session start-up **sources**. It does three things:

- nothing, if `systemctl` is not on `PATH` or
  `systemctl --user --quiet is-enabled sagiri-session.service` fails;
- otherwise `systemctl --user reset-failed sagiri-session.service`, then
  `systemctl --user --no-block start sagiri-session.service`;
- it prints nothing, and the sourcing shell goes on whatever happens: no `exit`, no
  `return` outside a function, no `set`, no `trap`, no variable or function left behind,
  and the last command succeeds.

A comment at the top says who sources the file, why the number is above 50, and that a
session which reaches `graphical-session.target` starts the unit through that target as
well.

### `Makefile`

- New variable `XINITRCDIR`. Default: `/etc/X11/xinit/xinitrc.d` if `PREFIX` is `/usr` or
  `/usr/local`, otherwise empty. The same `~` expansion as `PREFIX`.
- `install`, in the cases in which it installs the unit (ticket 0081) and with a
  non-empty `XINITRCDIR`: copies the fragment to
  `$(DESTDIR)$(XINITRCDIR)/90-sagiri-session.sh` with mode 755. With an empty `XINITRCDIR`
  it installs no fragment.
- `uninstall` removes it under the same conditions.
- `install` with an empty `DESTDIR`, after it installed the unit, ends with one line on
  stdout that names the command which enables it:
  `systemctl --user enable --now sagiri-session.service`.
- `help` lists `XINITRCDIR`, its default and what an empty value means.

### `scripts/package.sh`

- The Linux archives hold the fragment as `etc/X11/xinit/xinitrc.d/90-sagiri-session.sh`,
  mode 755: the directory `etc` of the staged install is copied next to `bin` and `lib`.
  `XINITRCDIR` is unset for the staging, like `USERUNITDIR`.
- The macOS archive has no `etc`.

### `packaging/arch/PKGBUILD`

- No change. Since ticket 0082 `package()` installs the `etc/` of the archive. The package
  gets the fragment with the first release that contains it, when `pkgver` is moved to
  that release.

### `packaging/systemd/sagiri-session.service.in`

- No change is expected. `WantedBy=graphical-session.target` stays, and `enable` keeps
  meaning "start with the graphical session".

### Documentation

`README.md`:

- "Starting with systemd":
  - The unit is started by `graphical-session.target`, and in an X session that never
    reaches that target by the fragment in `/etc/X11/xinit/xinitrc.d`, which the display
    manager or `xinitrc` sources. Both only start an enabled unit.
  - Where the fragment is installed (`make install` with `PREFIX` `/usr` or `/usr/local`,
    the Arch package from the first release with it) and where it is not: an install into
    the home directory, a system whose X session start-up does not source that directory
    (Debian and Ubuntu, for example), and a `~/.xinitrc` that does not source it. There
    the line for the window manager's config stays the way.
  - A short "If the unit is not running" list: it is a user unit, so every command needs
    `--user` and plain `systemctl start` does not find it;
    `systemctl --user status sagiri-session.service` tells `inactive (dead)` (nothing
    asked for the start) from a failed condition (`DISPLAY` missing, or
    `WAYLAND_DISPLAY` set) and from `failed` (the journal names the reason).
- "Installing":
  - "From a release": the Linux archive holds the fragment; it is copied to
    `/etc/X11/xinit/xinitrc.d/` with mode 755.
  - "From source": `make install` installs it for the two system prefixes, and
    `XINITRCDIR` changes or switches off that.

## Out of scope

- An XDG autostart entry, and a fragment for `/etc/X11/Xsession.d` (Debian, Ubuntu).
  Backlog.
- `WantedBy=default.target`, a restart loop or a timed wait for the display. See the
  design notes.
- What happens at logout in a session without `graphical-session.target`: the process
  loses the display, is restarted until the start limit and ends as `failed`. The fragment
  only makes sure that the next X session starts it again.
- Enabling the unit from `make install` or from the package. Enabling stays the user's
  step.
- Socket activation, and starting the process from `sagiri-session toggle` (backlog).
- Session mode on Wayland.
- Any change to the Rust code.

## Design notes

- **Something in the X session has to ask for the start.** The unit needs `DISPLAY` and
  `XAUTHORITY` in the environment of the user manager, and they arrive there when the X
  session starts, after `default.target` is long reached. systemd has no trigger for
  "the environment was imported". That leaves the session's own start-up, which is also
  where systemd hooks in its import (`50-systemd-user.sh`).
- **Why not `WantedBy=default.target`.** At that point the conditions on `DISPLAY` fail and
  the start is skipped for good. Dropping the conditions and waiting instead means either
  a restart loop that ends as `failed` on every TTY, SSH and Wayland login, or a timed
  poll that misses a graphical login that comes later than the timeout. A user manager
  can outlive a login, so "later" is a normal case.
- **Why `/etc/X11/xinit/xinitrc.d`.** It is the one directory that is sourced before any
  window manager starts and independently of which one it is: by `xinitrc` and by the
  session wrappers of the display managers on Arch Linux and its derivatives and on
  Fedora. LightDM's `/etc/lightdm/Xsession` on the reporting machine sources every file in
  it that is executable, in name order. That is why the mode is 755 although the file is
  sourced, and why the number is above 50: the import has to come first.
- **The directory is outside the prefix.** Nothing reads `/usr/local/etc/X11`. An install
  into a system prefix writes to `/etc` and needs root anyway. An install into the home
  directory cannot write there, so the default is empty for every other prefix, and
  `make install PREFIX=~/.local` keeps working without a new variable.
- **`is-enabled` keeps the choice with the user.** The fragment is sourced for every user
  of the machine. It starts nothing for a user who did not enable the unit.
- **`reset-failed` before the start.** After a logout in a session without
  `graphical-session.target` the unit ends as `failed` with its start limit used up. If the
  user manager is still there at the next login, a plain `start` is refused for the rest
  of the 30 seconds. A new X session is a new reason to try.
- **`--no-block`** so that the session start-up never waits for the unit.
- **Twice is fine.** In a session that does reach `graphical-session.target` the fragment
  starts the unit a moment earlier, and the target then finds it running. `PartOf=` still
  stops it with the target.
- **The fragment touches no text and no key.** It runs `systemctl` with fixed arguments
  and prints nothing.
- **Verify against the current documentation and on a real session**: `systemctl(1)` for
  the exit status of `is-enabled` on a unit that is enabled only through
  `graphical-session.target`, for `reset-failed` on a unit that is not failed, and for
  `--no-block`; the session wrappers of LightDM and one other display manager for how
  they pick the files of `xinitrc.d`. If the fragment cannot start the unit on a plain i3
  session behind a display manager, stop and report. Do not fall back to another design.

## Acceptance criteria

Each is a command; the report shows the command and its result. `$tmp` is a new empty
directory.

- [ ] `sh -n packaging/xsession/90-sagiri-session.sh` succeeds, and with `dash` too if it
      is installed. If `shellcheck` is installed it reports nothing for `--shell=sh`. The
      report states which of them were run.
- [ ] With a stub `systemctl` first on `PATH` that records its arguments in a file under
      `$tmp`, and the fragment sourced with `sh -c '. <fragment>; echo after:$?'`:
  - stub `is-enabled` succeeds: the record holds, in this order, the `is-enabled` call,
    `--user reset-failed sagiri-session.service` and
    `--user --no-block start sagiri-session.service`; the shell prints `after:0` and
    nothing else;
  - stub `is-enabled` fails: the record holds only the `is-enabled` call; `after:0`;
  - stub `start` and `reset-failed` fail: `after:0`, nothing else printed;
  - no `systemctl` on `PATH`: `after:0`, nothing else printed;
  - sourced under `set -eu`: the same results.
- [ ] After `make release`: `make install DESTDIR=$tmp PREFIX=/usr` creates
      `$tmp/etc/X11/xinit/xinitrc.d/90-sagiri-session.sh` with mode 755 next to the three
      binaries and the unit, and nothing else. The same with `PREFIX=/usr/local`.
- [ ] `make install DESTDIR=$tmp PREFIX=/opt/sagiri` and `make install PREFIX=$tmp/home
      USERUNITDIR=$tmp/home/units` install no fragment and write nothing outside `$tmp`.
- [ ] `make install DESTDIR=$tmp PREFIX=/usr XINITRCDIR=` installs no fragment;
      `XINITRCDIR=/etc/X11/Xsession.d` puts it there.
- [ ] `make uninstall` with the same variables as each install leaves no file behind.
- [ ] A `make install` with an empty `DESTDIR` into a prefix under `$tmp` prints the
      `systemctl --user enable --now` line; one with a `DESTDIR` does not.
- [ ] `scripts/package.sh <host triple>` on Linux: `tar -tvzf` of the archive lists
      `etc/X11/xinit/xinitrc.d/90-sagiri-session.sh` with mode `-rwxr-xr-x` and the files
      it listed before, and nothing else.
- [ ] A PKGBUILD copy that points at this archive (as in the test plan of ticket 0082)
      builds a package that lists `/etc/X11/xinit/xinitrc.d/90-sagiri-session.sh`.
- [ ] `make help` lists `XINITRCDIR`.
- [ ] After each of these commands `git status --porcelain` is empty.
- [ ] `README.md` has every point of the scope.
- [ ] `scripts/check.sh` passes.

Manual check, the owner's step (listed in the report as not done by the implementer), on
the reporting machine after `sudo make install`, with the unit enabled and no Sagiri line
in the i3 config:

- [ ] After a reboot and a login: `systemctl --user is-active sagiri-session.service`
      prints `active`, and `sagiri-session status` answers.
- [ ] After a logout and a new login without a reboot, the same.
- [ ] After `systemctl --user disable sagiri-session.service` and a new login the unit is
      not running.
- [ ] On a login without X (a TTY or SSH) the unit is not started and is not `failed`.

## Test plan

- The commands of the acceptance criteria on a Linux machine with systemd. The stub
  criteria need no systemd and no display, and nothing in them is added to
  `scripts/check.sh`.
- The package criterion needs `makepkg`. On a system without it the implementer says that
  it was not run.
- On macOS, `make install DESTDIR=$tmp PREFIX=/usr` installs the three binaries, no unit
  and no fragment. If no macOS machine is at hand, the report says that this was not run.
