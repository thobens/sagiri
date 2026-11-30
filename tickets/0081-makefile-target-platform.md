---
id: "0081"
title: Build and install all binaries for a given platform with the Makefile
status: done
depends_on: ["0027", "0033"]
---

# 0081 — Build and install all binaries for a given platform with the Makefile

## Why

The `Makefile` builds `sagiri`, `sagiri-cli` and `sagiri-session` for the platform it runs
on, and only for that one. There is no way to name another platform:

- `make release` has no variable for a target triple. Building for
  `aarch64-unknown-linux-gnu` on an x86_64 machine means calling `cargo` by hand with the
  three `--bin` flags.
- `cargo` itself honours the environment variable `CARGO_BUILD_TARGET` and then writes to
  `target/<triple>/release`. The `Makefile` does not follow: `make install` still looks in
  `target/release` and reports the binaries as missing.
- Whether `install` installs the systemd user unit is decided by `uname -s` of the
  building machine, not by the platform the binaries are for.

After this ticket one variable names the platform, and `build`, `release`, the three
per-binary targets and `install` all follow it.

## Scope

### `Makefile`

- New variable `TARGET`: a Rust target triple. Empty means the host, and then every
  command and every path is the same as before this ticket.
- Where `TARGET` comes from:
  - `make <goal> TARGET=<triple>` on the command line;
  - otherwise the environment variable `CARGO_BUILD_TARGET`, if it is set and not empty,
    because `cargo` builds for it either way;
  - an environment variable named `TARGET` is ignored. `.github/workflows/release.yml`
    sets one for the name of the archive and builds natively.
- With a `TARGET`:
  - `build`, `release` and the per-binary targets pass `--target $(TARGET)` to `cargo`.
    `release` still builds all of `BINS` in one `cargo` call.
  - `RELEASE_DIR` is `$(CARGO_TARGET_DIR)/$(TARGET)/release`, or
    `target/$(TARGET)/release` without `CARGO_TARGET_DIR`.
  - `install` copies from that directory. Its message for a missing binary names that
    directory and the `make release TARGET=<triple>` that fills it.
  - `install` and `uninstall` handle the systemd user unit if the triple names Linux (its
    operating system part is `linux`), whatever the building machine is. Without a
    `TARGET` the decision stays with `uname -s`.
- `help` lists `TARGET` with its current value, says where it comes from, and names the
  directory the binaries are in.
- `install` still does not build.

### Documentation

`README.md`:

- "Build and run": one line for `make TARGET=<triple>`.
- "Installing", "From source": a short paragraph on building for another platform.
  - `make release TARGET=<triple>` and `make install TARGET=<triple> DESTDIR=<dir>`.
  - What the `Makefile` does not provide: the Rust target (`rustup target add <triple>`)
    and a linker for it, for example through
    `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc`.
  - The archives of a release are built natively on one runner per platform and do not
    use `TARGET`.

`CLAUDE.md`, "Commands": the release line names `TARGET=<triple>`.

## Out of scope

- Building for several platforms in one `make` call.
- Archives for a platform other than the host: `scripts/package.sh`, a `dist` target, and
  any change to `.github/workflows/release.yml`.
- `make audit` and `scripts/audit.sh` for a `TARGET`: they keep auditing the binaries in
  `target/release`.
- `make pkg`.
- Installing a Rust target, a linker or a tool such as `cross` or `cargo-zigbuild`.
- A `build.target` set in a cargo config file. The `Makefile` does not read cargo's config.
- Any change to the Rust code.

## Design notes

- **One variable, read from the command line.** `TARGET` is a common name for an
  environment variable, and the release workflow has one at job level. A `Makefile` that
  took it from the environment would make that workflow build into
  `target/<triple>/release`, where neither `scripts/audit.sh` nor `scripts/package.sh`
  look. `$(origin TARGET)` tells the command line from the environment.
- **`CARGO_BUILD_TARGET` is followed, not introduced.** `cargo` reads it without the
  `Makefile`'s help. Following it in `RELEASE_DIR` removes the case where `make release`
  succeeds and `make install` cannot find the result. With `CARGO_BUILD_TARGET` set and no
  `TARGET` on the command line, passing `--target` as well is harmless.
- **All three binaries on every platform.** `sagiri-session` builds on macOS and says
  there that session mode is not supported. `BINS` does not depend on the platform.
- **The unit follows the binaries.** A unit for `sagiri-session` belongs next to a Linux
  binary. An install tree for `aarch64-unknown-linux-gnu` that is staged on macOS gets the
  unit, and one for `aarch64-apple-darwin` that is staged on Linux does not.
- **Verify against the current cargo documentation**: the name `CARGO_BUILD_TARGET`, the
  layout `target/<triple>/release` with and without `CARGO_TARGET_DIR`, and
  `rustc --print host-tuple` for the host triple. Where the documentation differs from this
  ticket, follow the documentation and say so in the report.

## Acceptance criteria

Each is a command; the report shows the command and its result. `$host` is the output of
`rustc --print host-tuple`, `$tmp` a new empty directory.

- [ ] `make -n release`, `make -n build` and `make -n sagiri-cli` print the same commands
      as before this ticket, without `--target`.
- [ ] `make -n release TARGET=aarch64-unknown-linux-gnu` prints one `cargo` command with
      `--target aarch64-unknown-linux-gnu` and the three `--bin` flags.
      `make -n build TARGET=…` and `make -n sagiri-cli TARGET=…` carry the flag too.
- [ ] `TARGET=aarch64-unknown-linux-gnu make -n release` (environment) prints the command
      without `--target`, and so does the line of the release workflow,
      `TARGET=x86_64-unknown-linux-gnu make -n release CARGO='cargo auditable'`.
- [ ] `make release TARGET=$host` creates the three binaries in `target/$host/release`.
- [ ] `make install TARGET=$host DESTDIR=$tmp PREFIX=/usr` installs those three binaries,
      and on Linux the unit, and nothing else. `make uninstall` with the same variables
      leaves no file behind.
- [ ] With `target/$host/release` removed, `make install TARGET=$host DESTDIR=$tmp` fails,
      names `target/$host/release` and creates nothing in `$tmp`.
- [ ] `CARGO_BUILD_TARGET=$host make install DESTDIR=$tmp PREFIX=/usr` installs from
      `target/$host/release`.
- [ ] `CARGO_TARGET_DIR=$tmp/t make release TARGET=$host` writes to
      `$tmp/t/$host/release`, and `make install` with the same variables installs from
      there.
- [ ] `make -n install TARGET=aarch64-unknown-linux-gnu DESTDIR=$tmp` prints the commands
      that install the unit. `make -n install TARGET=aarch64-apple-darwin DESTDIR=$tmp`
      prints none of them. Both hold on Linux and on macOS.
- [ ] `make help` lists `TARGET`.
- [ ] If a second Rust target and its linker are installed: `make release TARGET=<triple>`
      for it succeeds and `file target/<triple>/release/sagiri` names that architecture.
      The report says whether this was run and with which triple.
- [ ] After each of these commands `git status --porcelain` is empty.
- [ ] `README.md` and `CLAUDE.md` have the lines of the scope.
- [ ] `scripts/check.sh` passes.

## Test plan

- The commands of the acceptance criteria on a Linux machine. On macOS, the `make -n`
  criteria for the unit; if no macOS machine is at hand, the report says that this was not
  run.
- `scripts/audit.sh` and `scripts/package.sh $host` after a plain `make release`, to show
  that the path without `TARGET` is untouched.
