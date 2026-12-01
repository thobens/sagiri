---
id: "0087"
title: Build the package from the PKGBUILD before the release is published
status: todo
depends_on: ["0086"]
---

# 0087 — Build the package from the PKGBUILD before the release is published

## Why

From ticket 0086 on the PKGBUILD is an asset of an immutable release. A PKGBUILD that does
not build stays in that release for good; the fix is a new version.

Nothing in the release workflow runs the PKGBUILD. `bash -n` and the comparison of its
checksums say that the file is well formed and names the right archives. They do not say
that `makepkg` succeeds. The likely fault is one that only `makepkg` finds: `package()`
fails on a file of the archive that it does not know, so a change to what `make install`
installs, merged without the matching change to the PKGBUILD, breaks the package. Today
that is found after the release, by the first person who runs `make pkg`.

The release workflow builds the package from the PKGBUILD and the x86_64 archive of the
run, in an Arch Linux container, before anything is published.

## Scope

### `scripts/pkgbuild-check.sh` (new)

`scripts/pkgbuild-check.sh <directory>`

`<directory>` holds a file `PKGBUILD` and the Linux archive that it names for the
architecture of the machine.

- It copies the two files to a temporary directory and runs `makepkg -f` there, with
  `PKGDEST` and `PKGEXT` fixed as in the target `pkg` of the `Makefile`. `<directory>` is
  not written to.
- `makepkg` takes the archive from its directory and downloads nothing. With the archive
  missing the script fails before `makepkg` and names the file it expected.
- `makepkg` then does what it does for a user: it checks the pinned checksum, runs
  `check()` and runs `package()`.
- Afterwards it fails unless there is exactly one package, with the name `sagiri-bin` and
  the version `<pkgver>-1`, and unless each of the three binaries in the package has the
  SHA-256 of the file in the archive.
- It installs nothing and needs no root. Run as root it fails with a message, as
  `makepkg` does.
- Exit status 0 if the package was built and passed, 1 if not, 2 for wrong usage or a
  machine without `makepkg`. The header comment gives usage and exit statuses.
- Its output is that of `makepkg` and its own messages. It names files and never prints a
  checksum of its own.

### `.github/workflows/release.yml`

A new job `pkgbuild-check` between `pkgbuild` and `publish`:

- `needs: pkgbuild`, `runs-on: ubuntu-24.04`, permissions `contents: read`. It runs on
  every event, so a dry run shows whether the release would pass.
- It checks out the ref of the run with `persist-credentials: false` and downloads the
  artifacts `sagiri-x86_64-unknown-linux-gnu` and `sagiri-PKGBUILD` into one directory
  outside the checkout.
- It runs `scripts/pkgbuild-check.sh` on that directory inside a container of the image
  `archlinux:base-devel`:
  - the image is named by digest in an `env` entry of the workflow, with a comment that
    gives the tag it was taken from and the date;
  - the container has no network (`--network none`);
  - the script and the directory are mounted read-only, and nothing else of the runner
    is;
  - no variable of the job is passed into the container;
  - `makepkg` runs as a user that is not root.
- `publish` becomes `needs: pkgbuild-check`.
- The comment at the top of the file describes the job.

### Documentation

`README.md`, "Releasing":

- The item on what the workflow does before it publishes names the check: the package is
  built from the PKGBUILD and the x86_64 archive of the run with `makepkg`, in an Arch
  Linux container without network.
- `scripts/pkgbuild-check.sh <directory>` is named as the same check on an Arch machine.

`README.md`, "Dependency updates":

- The container image of the release workflow is pinned by digest and is not covered by
  Renovate. A person updates it.

`.claude/skills/sagiri-security-review/references/guarantees.md`:

- G8, the line on the PKGBUILD of a release: the package is built from it before the
  publication.
- Where the supply chain of the workflows is described: the container image, what it can
  reach and what its result is used for.

## Out of scope

- The aarch64 archive. The image `archlinux` exists for x86_64 only. The aarch64 line of
  the PKGBUILD differs from the x86_64 one in the name of the archive and its checksum,
  and ticket 0086 compares both with `SHA256SUMS`.
- Installing the package in the container, `namcap`, a `.SRCINFO` file.
- Publishing the built package. It is discarded with the container.
- Renovate for the image: a new manager in `.github/renovate.json5`.
- Running the check in `ci.yml` on every push. See the design notes.
- Any change to `packaging/arch/PKGBUILD`, `scripts/release-pkgbuild.sh` or the archives.

## Design notes

- **The archive of the run, not of the release.** The address in the PKGBUILD does not
  exist before the publication. `makepkg` uses a source file that lies next to the
  PKGBUILD and downloads only what is missing. The checksum is checked either way. With
  the network off, a PKGBUILD that names another file fails instead of downloading.
- **A job of its own with `contents: read`.** The image is code from outside the `actions`
  organisation. It gets no token, no network and no write access: it reads one PKGBUILD
  and one archive, both about to be public, and its only result is the status of the job.
  The worst a bad image can do is pass a PKGBUILD that does not build, which is the state
  before this ticket.
- **By digest, updated by a person.** A tag of the image moves with every build of it.
  The digest makes the run repeatable. An old image is no risk here, because nothing is
  installed from the network. It only tests against an older `glibc` and `makepkg` than a
  user has, and the comment with the date shows when that is worth a look.
- **`check()` runs in the container.** The x86_64 binary built on Ubuntu 24.04 is started
  on Arch Linux, which checks the sentence of the README about `glibc` on every release.
- **A script, not steps of the workflow.** The same check runs on the owner's machine
  before a tag, on the output of `scripts/release-pkgbuild.sh` and a local archive.
- **Not in `ci.yml`.** The check needs the release archive, and CI builds none. The dry
  run of the release workflow is the way to try it without a tag.
- **Verify against the current documentation**: that `makepkg` prefers a source file in
  the directory of the PKGBUILD over the download (`man makepkg`, `man PKGBUILD`), how
  the image is run with a user that is not root, whether the dependencies of the PKGBUILD
  are installed in `base-devel` or the dependency check has to be skipped, and that
  `docker` is available on the runner. Where the documentation differs from this ticket,
  follow the documentation and say so in the report.

## Acceptance criteria

Each is a command; the report shows the command and its result. They need `makepkg`
(Arch Linux or a derivative) or `docker`. `A` is the x86_64 archive of the newest
published release, downloaded once, and `B` the PKGBUILD that
`scripts/release-pkgbuild.sh` renders for it from `SHA256SUMS` of that release.

- [ ] `bash -n scripts/pkgbuild-check.sh` succeeds; the script is executable.
- [ ] `scripts/pkgbuild-check.sh <directory with A and B>` exits 0, and the directory holds
      the same two files, unchanged, afterwards.
- [ ] It exits 1 with the x86_64 checksum changed in a copy of `B`.
- [ ] It exits 1 with a copy of `A` that holds one extra file, and the output names that
      file. The report says how the copy and its checksum were staged.
- [ ] It exits 1 with a copy of `B` whose `check()` expects another version.
- [ ] With the archive removed it exits 1 and names the missing file, and `makepkg` is
      not started.
- [ ] It exits 2 with no argument and with a directory that does not exist.
- [ ] The `docker run` command of the workflow, run by hand with the pinned image, gives
      the same results for the first three cases, and the command line shows no network,
      read-only mounts and a user that is not root.
- [ ] `release.yml` parses as YAML. If `actionlint` is available it reports no problem
      (the report states whether it was run).
- [ ] `grep -n 'write' .github/workflows/release.yml` shows what it shows after ticket
      0086 and nothing for `pkgbuild-check`.
- [ ] `grep -n 'archlinux' .github/workflows/release.yml` shows the image with a
      `sha256:` digest and no use of a bare tag.
- [ ] `README.md` and `guarantees.md` read as the scope says.
- [ ] `scripts/check.sh` passes, and `git status --porcelain` is empty afterwards.

Only verifiable on GitHub; the report states for each whether it was verified:

- [ ] A `workflow_dispatch` run from `master` is green, and the log of `pkgbuild-check`
      shows the package being built.
- [ ] On a branch where the PKGBUILD rejects a file of the archive, a `workflow_dispatch`
      run fails in `pkgbuild-check`, and `publish` does not start.
- [ ] The first release after this ticket is published with the job green.

## Test plan

- The local commands of the acceptance criteria on a machine with `makepkg` or `docker`.
  The changed archives and PKGBUILDs are copies in a temporary directory.
- The owner runs the two dry runs and the first release.
