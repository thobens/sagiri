---
id: "0082"
title: PKGBUILD that packages the archive of a GitHub release
status: done
depends_on: ["0029", "0035", "0064", "0081"]
---

# 0082 — PKGBUILD that packages the archive of a GitHub release

## Why

`packaging/arch/PKGBUILD` builds from the local checkout (ticket 0029). That was the only
choice while there were no releases. It needs a Rust toolchain and a full build with the
tests, and it packages whatever is checked out, which is not what a release was tested,
audited and attested as.

Since ticket 0035 every release on GitHub has an archive per platform with the three
binaries, the systemd user unit and the license files. The PKGBUILD now downloads the
archive of a published release, checks it against a pinned checksum and packages its
files. It replaces the PKGBUILD of ticket 0029; there is no second one.

## Scope

### `packaging/arch/PKGBUILD`

Rewritten.

- `pkgname=sagiri-bin`, `provides=('sagiri')`, `conflicts=('sagiri')`.
- `pkgver`: the newest published release at the time of the ticket (today `0.1.2`),
  `pkgrel=1`.
- `pkgdesc`, `url`, `license`, `depends` and `optdepends` as in the current file.
  `arch=('x86_64' 'aarch64')`. No `makedepends`.
- Sources, one per architecture, from the release `v$pkgver` of `thobens/sagiri`:
  - `source_x86_64`:
    `https://github.com/thobens/sagiri/releases/download/v$pkgver/sagiri-$pkgver-x86_64-unknown-linux-gnu.tar.gz`
  - `source_aarch64`: the same with `aarch64-unknown-linux-gnu`.
  - `sha256sums_x86_64` and `sha256sums_aarch64`: the values of these two archives in the
    file `SHA256SUMS` of that release. Never `SKIP`.
- `options=('!strip' '!debug')`: the packaged binaries are the bytes of the archive.
- No `prepare()` and no `build()`. Nothing is compiled and the checkout is not read.
- `check()`: `bin/sagiri --version` of the extracted archive prints `sagiri $pkgver`.
- `package()`, from the extracted directory `sagiri-$pkgver-<target>`:
  - `bin/sagiri`, `bin/sagiri-cli` and `bin/sagiri-session` to `$pkgdir/usr/bin/`, mode
    755;
  - `lib/systemd/user/sagiri-session.service` to
    `$pkgdir/usr/lib/systemd/user/sagiri-session.service`, mode 644, with the directory of
    `ExecStart=` changed from `/usr/local/bin` to `/usr/bin`. `package()` fails if the
    packaged unit does not hold the line `ExecStart=/usr/bin/sagiri-session run`, or still
    holds `/usr/local`;
  - a directory `etc/` of the archive, if there is one, to `$pkgdir/etc/` with the modes
    of the archive. No release has it today; ticket 0083 adds it;
  - `LICENSE-MIT` and `LICENSE-APACHE` to `$pkgdir/usr/share/licenses/$pkgname/`, mode 644;
  - `README.md` is not packaged;
  - `package()` fails and names the path if the archive holds any other file, so that a
    new part of the archive is never dropped without notice.
- The comment at the top says what is downloaded and how `pkgver` and the checksums are
  updated.

### `Makefile`

- `pkg` keeps its recipe. Its comment and its line in `help` say that it packages the
  published release named in the PKGBUILD, downloads it, and builds nothing from the
  checkout.

### `.gitignore`

- The archives that `makepkg` downloads into `packaging/arch`:
  `/packaging/arch/*.tar.gz`.

### Documentation

`README.md`:

- "Installing": the Arch Linux text moves out of "From source" into its own subsection.
  - `make pkg` downloads the Linux archive of the release that the PKGBUILD names, checks
    its checksum and packages it. It needs network access and no Rust toolchain.
  - The package is `sagiri-bin`: `sudo pacman -U packaging/arch/sagiri-bin-*.pkg.tar.zst`
    and `sudo pacman -R sagiri-bin`.
  - What it installs and where, and that it does not enable the unit.
  - The package holds a release, not the checkout. An unreleased state is installed with
    `make release` and `make install`.
- "Releasing":
  - Step 1 no longer names `pkgver`.
  - A new last step, after the release is published: check the two Linux archives with
    `gh attestation verify` as "From a release" describes, set `pkgver`, `pkgrel=1` and the
    two checksums from `SHA256SUMS` of the release in `packaging/arch/PKGBUILD`, run
    `make pkg`, and commit the PKGBUILD to `master`.
  - Between a release and that commit the PKGBUILD names the release before it.

## Out of scope

- Publishing to the AUR, a `.SRCINFO` file, a package repository.
- A second PKGBUILD that builds from source, from the checkout or from the tag.
- Checking the attestation inside the PKGBUILD. See the design notes.
- A script or a workflow step that updates `pkgver` and the checksums.
- A package for macOS or for another distribution.
- Any change to `scripts/package.sh`, the release workflow or the layout of the archive.
- Installing the built package: that is the owner's step.

## Design notes

- **The archive, not the tag's source.** The binaries of a release are built with
  `cargo auditable`, audited and attested. Packaging those bytes is what makes the package
  the release. A source build on the user's machine would be a different binary under the
  same version.
- **`sagiri-bin`.** The Arch convention for a package of upstream binaries is the suffix
  `-bin`, with `provides` and `conflicts` for the plain name. A package `sagiri` built by
  the old PKGBUILD is replaced on `pacman -U`.
- **The checksum binds the package to the release.** `makepkg` refuses an archive whose
  SHA-256 differs from the pinned one. Published releases are immutable, so the pinned
  value never needs to change for a given `pkgver`. The check of the origin
  (`gh attestation verify`) needs `gh` and a GitHub login. It is done once, by the person
  who pins the checksums, and not on every build.
- **`!strip`.** `makepkg` strips binaries by default. Unstripped, each packaged binary has
  the same SHA-256 as the file in the attested archive, and the dependency list that
  `cargo auditable` embedded is certain to be there for `cargo audit bin`. `!debug` keeps
  `makepkg` from splitting off a debug package.
- **The archive is a tree relative to `/usr/local`**, because `scripts/package.sh` stages
  it with `PREFIX=/usr/local`. `bin/` and `lib/` therefore go under `/usr`, and the unit's
  `ExecStart=` is rewritten. A directory `etc/` is the exception: it is relative to `/`.
- **`pkgver` trails the workspace version.** The checksums exist only after the release is
  published, so the PKGBUILD cannot be right in the tagged commit. Nothing compares
  `pkgver` with `Cargo.toml` any more.
- **glibc.** The Linux archives are built on Ubuntu 24.04. Arch Linux and its derivatives
  have a newer glibc.
- **Verify against the current Arch documentation** (`man PKGBUILD`, the pages on `-bin`
  packages and on `options`): the spelling of the per-architecture `source_` and
  `sha256sums_` arrays, whether `provides` should carry the version, the name of the
  dependency that provides `libgcc_s.so`, and whether `!debug` is needed. Where the
  documentation differs from this ticket, follow the documentation and say so in the
  report.
- `namcap` is optional, as in ticket 0029.

## Acceptance criteria

Each is a command; the report shows the command and its result. They need network access
and `makepkg`.

- [ ] `bash -n packaging/arch/PKGBUILD` succeeds.
- [ ] `(cd packaging/arch && makepkg --printsrcinfo)` shows `pkgname = sagiri-bin`, the
      two sources and the two checksums.
- [ ] The two checksums equal the lines for these archives in `SHA256SUMS` of the release
      `v$pkgver`.
- [ ] `make pkg` succeeds without `cargo` on `PATH` and produces one
      `sagiri-bin-*.pkg.tar.zst` in `packaging/arch`.
- [ ] `pacman -Qlp <package>` lists exactly these files (besides directories):
      `/usr/bin/sagiri`, `/usr/bin/sagiri-cli`, `/usr/bin/sagiri-session`,
      `/usr/lib/systemd/user/sagiri-session.service`,
      `/usr/share/licenses/sagiri-bin/LICENSE-MIT`,
      `/usr/share/licenses/sagiri-bin/LICENSE-APACHE`.
- [ ] `pacman -Qip <package>` shows the version `<pkgver>-1`, the license, and `sagiri`
      under "Provides" and "Conflicts With".
- [ ] The SHA-256 of each of the three binaries in the package equals that of the file in
      the downloaded archive.
- [ ] The packaged unit holds `ExecStart=/usr/bin/sagiri-session run` and no `/usr/local`,
      and `systemd-analyze --user verify` accepts it once `/usr/bin/sagiri-session` exists
      (or with the path pointed at the extracted binary).
- [ ] With one checksum temporarily changed, `make pkg` fails at the integrity check. The
      change is reverted afterwards.
- [ ] With a copy of the archive that holds one extra file, or a unit without the
      `ExecStart=` line, `package()` fails and names it. The report says how this was
      staged.
- [ ] With a copy of the archive that holds `etc/X11/xinit/xinitrc.d/90-example.sh` with
      mode 755, the package lists `/etc/X11/xinit/xinitrc.d/90-example.sh` with that mode.
- [ ] After `make pkg`, `git status --porcelain` is empty.
- [ ] If `namcap` is installed: `namcap packaging/arch/PKGBUILD` and `namcap <package>`
      report no error. The report states whether `namcap` was run.
- [ ] `README.md` has the Arch Linux subsection and the new release step; `make help`
      describes `pkg` as in the scope.
- [ ] `scripts/check.sh` passes.

Manual check, the owner's step (listed in the report as not done by the implementer):

- [ ] `sudo pacman -U <package>` installs; `sagiri --version`, `sagiri-cli --version` and
      `sagiri-session status` run from `/usr/bin`; `sudo pacman -R sagiri-bin` removes
      everything.
- [ ] On an aarch64 machine: `make pkg` downloads the aarch64 archive and the package
      installs.

## Test plan

- The commands of the acceptance criteria on a machine with `makepkg` and network access
  (Arch Linux or a derivative). On another system the implementer stops and reports that
  the ticket cannot be verified there.
- The criteria with a changed archive use a copy in a temporary directory and a PKGBUILD
  copy that points at it with a `file://` source or a local file name; the committed
  PKGBUILD is not changed for them.
