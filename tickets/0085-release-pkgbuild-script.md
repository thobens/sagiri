---
id: "0085"
title: Render the PKGBUILD of a release with a script of its own
status: todo
depends_on: ["0084"]
---

# 0085 — Render the PKGBUILD of a release with a script of its own

## Why

The PKGBUILD of a release is `packaging/arch/PKGBUILD` with four lines set: `pkgver`,
`pkgrel` and the two checksums. Today only `scripts/release-record.sh` can write these
lines, and only into the working tree, together with the workspace version, and only when
the version is not lower than `pkgver`.

Ticket 0086 publishes the PKGBUILD as an asset of each release. For that the release
workflow needs the file of one version at a path it chooses, before the release exists and
without any other change to the checkout. This ticket moves the rendering into a script
that does only that. `release-record.sh` uses it and behaves as before.

## Scope

### `scripts/release-pkgbuild.sh` (new)

`scripts/release-pkgbuild.sh <version> <SHA256SUMS file> <output file>`

Writes to `<output file>` the PKGBUILD of the release `<version>`: the file
`packaging/arch/PKGBUILD` of the checkout the script is in, with `pkgver=<version>`,
`pkgrel=1`, and `sha256sums_x86_64` and `sha256sums_aarch64` set to the checksums that
`<SHA256SUMS file>` gives for `sagiri-<version>-x86_64-unknown-linux-gnu.tar.gz` and
`sagiri-<version>-aarch64-unknown-linux-gnu.tar.gz`.

- `<version>` is `X.Y.Z` as `scripts/set-version.sh` accepts it. Anything else, a wrong
  number of arguments, or a `<SHA256SUMS file>` that cannot be read is exit status 2.
- It renders for `<version>` whatever `pkgver` the checkout holds: higher, equal or lower.
  The rule "not lower than `pkgver`" belongs to `release-record.sh` and stays there.
- The checks on the input are the ones `release-record.sh` has today, with the same exit
  status 1 and the same kind of message:
  - `<SHA256SUMS file>` has exactly one line for each of the two archives, in the text or
    the binary form of `sha256sum`. The message names the archive.
  - Each of the two checksums is 64 lowercase hexadecimal digits.
  - `packaging/arch/PKGBUILD` holds each of the four assignments exactly once.
- Lines of `<SHA256SUMS file>` for other files are ignored: the macOS archive, and from
  ticket 0086 on the PKGBUILD itself.
- It changes the four lines and no other. It never writes `SKIP`.
- The rendering is complete before `<output file>` is opened for writing. A run that fails
  leaves an existing `<output file>` as it was and creates none.
- `<SHA256SUMS file>` and `<output file>` may be relative to the directory of the caller.
  The directory of `<output file>` must exist; a file that is there is replaced.
- It changes no file of the checkout, unless `<output file>` is one. It needs no network,
  no `cargo`, no `makepkg` and no `git`.
- On success it prints nothing. No output holds a checksum or a line of a file it read.
- The same arguments give the same bytes.
- The header comment gives usage and exit statuses, as in `scripts/package.sh`.

### `scripts/release-record.sh`

- The PKGBUILD part calls `scripts/release-pkgbuild.sh` with a file in its temporary
  directory as `<output file>`. The code that reads `SHA256SUMS` and edits the four lines
  is no longer in this script.
- Behaviour, output and exit statuses are unchanged. In particular:
  - the input is checked on every run, also when the PKGBUILD is then left alone because
    `<version>` is lower than `pkgver`;
  - everything is checked before the first file is written;
  - `packaging/arch/PKGBUILD` keeps its mode.
- The header comment names the new script.

## Out of scope

- Any change to `.github/workflows/release.yml`. Ticket 0086 calls the new script there.
- Any change to `packaging/arch/PKGBUILD`, the `Makefile` or the user-facing `README.md`.
- A template file apart from `packaging/arch/PKGBUILD`. The file on `master` stays a
  complete PKGBUILD that `make pkg` can use.
- Running `makepkg` on the result. Ticket 0087 does that in the release workflow.
- `scripts/set-version.sh` and `scripts/release-tag-check.sh`.

## Design notes

- **A path, not standard output.** The scripts of the release print names and never
  content. An output file also lets the script finish all checks before it writes.
- **No comparison of versions.** The script renders the file of exactly one release. Which
  release `master` records is a decision of `release-record.sh`.
- **The checkout is the template.** Run in a checkout of a tag, the script gives the
  PKGBUILD that fits the archive of that tag: `package()` lists the files it accepts, and
  that list belongs to the commit that built the archive.

## Acceptance criteria

Each is a command; the report shows the command and its result. The scripts are run in a
temporary copy of the repository (a `git worktree` or a clone). The `SHA256SUMS` files are
written by hand with made-up checksums. `P` is `pkgver` at the time of the ticket.

- [ ] `bash -n` succeeds for both scripts; the new one is executable.
- [ ] `release-pkgbuild.sh 9.9.9 <file> <out>` with a file of three lines for the archives
      of `9.9.9`: `diff packaging/arch/PKGBUILD <out>` shows `pkgver=9.9.9`, the two
      checksums of the file and no other changed line. `bash -n <out>` succeeds, and
      `git status --porcelain` is empty.
- [ ] With `pkgrel=3` in the PKGBUILD of the copy, `<out>` holds `pkgrel=1`.
- [ ] The same with a fourth line for a file named `PKGBUILD`, and with the lines in the
      binary form (`<checksum> *<name>`), gives the same `<out>`.
- [ ] A version below `P` is rendered too: `release-pkgbuild.sh 0.0.1 <file> <out>` with
      lines for the archives of `0.0.1` gives `pkgver=0.0.1`.
- [ ] A second run with the same arguments leaves `<out>` byte for byte the same.
- [ ] With relative paths for both files, called from another directory, it reads and
      writes relative to that directory.
- [ ] It exits 1, names the archive and leaves an existing `<out>` unchanged when the line
      of one Linux archive is missing, when it is there twice, and when its checksum has
      63 digits. With no `<out>` before the run there is none after it.
- [ ] It exits 1 when the PKGBUILD of the copy holds `pkgver=` twice or has no
      `sha256sums_aarch64=`.
- [ ] It exits 2 for: no argument, two arguments, `v1.2.3`, `1.2`, `1.2.3-rc1`, and a
      `SHA256SUMS` path that does not exist.
- [ ] If `makepkg` is installed: `makepkg --printsrcinfo` in a directory that holds `<out>`
      as `PKGBUILD` shows the four values. The report states whether it was run.
- [ ] No output of the script holds a checksum or a line of a file it read.
- [ ] The acceptance criteria of ticket 0084 for `release-record.sh` still hold: the run
      for `9.9.9`, the run with `pkgrel` set to 3, the second run that changes nothing,
      the three failing inputs that change no file, and the two runs with a version below
      and equal to the workspace version.
- [ ] `grep -n 'sha256sums' scripts/release-record.sh` shows no line that edits the
      PKGBUILD.
- [ ] `scripts/check.sh` passes, and `git status --porcelain` is empty afterwards.

## Test plan

- The commands of the acceptance criteria on Linux, in a temporary copy of the
  repository. No release is downloaded and nothing is pushed.
