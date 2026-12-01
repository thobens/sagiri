---
id: "0086"
title: Publish the PKGBUILD as an asset of each release
status: done
depends_on: ["0085"]
---

# 0086 — Publish the PKGBUILD as an asset of each release

## Why

The PKGBUILD of a release exists only in the repository, and only after the job `record`
has committed it to `master`. Installing on Arch Linux therefore needs a clone, and the
clone gives the PKGBUILD of the newest recorded release only. The PKGBUILD of an older
release is in the history. Between a publication and the commit of `record`, `master`
names the release before it.

The PKGBUILD does not read the checkout: it downloads the archive of the release and
packages it. It can stand alone. Each release gets it as an asset named `PKGBUILD`, next
to the archives and `SHA256SUMS`, with `pkgver` and the checksums of that release. A user
downloads one file and runs `makepkg`.

## Scope

### `.github/workflows/release.yml`

A new job `pkgbuild` between `build` and `publish`:

- `needs: build`, `runs-on: ubuntu-latest`, permissions `contents: read`,
  `id-token: write` and `attestations: write`. It runs on every event, like `build`.
- It checks out the ref of the run with `persist-credentials: false` and downloads the
  archives of `build` (the artifacts `sagiri-*`).
- The version is the one the archives carry: on a tag ref the tag without its `v`,
  otherwise the workspace version, read as `scripts/package.sh` reads it.
- It writes the checksums of the archives to a file outside the checkout and runs
  `scripts/release-pkgbuild.sh <version> <that file> <output>` (ticket 0085), with the
  output file named `PKGBUILD` in a directory outside the checkout. The template is the
  `packaging/arch/PKGBUILD` of the ref of the run.
- `bash -n` on the result must succeed.
- On `github.event_name == 'push'` it attests the build provenance of the file with the
  same pinned action as `build`.
- It uploads the file as the artifact `sagiri-PKGBUILD`, with `if-no-files-found: error`.

`publish`:

- `needs: pkgbuild`. The download of `sagiri-*` then brings `PKGBUILD` into `dist/` with
  the three archives.
- "Write SHA256SUMS" fails unless `dist/` holds exactly three archives and the file
  `PKGBUILD`. `SHA256SUMS` lists four files: the three archives, then `PKGBUILD`.
- A new step before the draft is created fails unless `dist/PKGBUILD` holds the line
  `pkgver=<version of the tag>` and its two checksums are the ones that `SHA256SUMS` gives
  for the two Linux archives of that version. It is written in the workflow file. Its
  messages name the file and the archive, never a checksum.
- `PKGBUILD` is uploaded to the draft with the archives and `SHA256SUMS`, before the
  release is published.
- The job still has no checkout and runs no script of the repository.

`record` is unchanged. `scripts/release-record.sh` finds its two lines in a `SHA256SUMS`
with four.

The comment at the top of the file describes the new job and the fourth asset.

### `packaging/arch/PKGBUILD`

- The comment at the top says that the file is also an asset of each release, there with
  `pkgver`, `pkgrel` and the checksums of that release, and that `makepkg -f` in the
  directory of the file is all it needs. The sentence on `make pkg` names the repository.
  No other line of the file changes.

### Documentation

`README.md`, "From a release":

- The list of assets names `PKGBUILD`, for Arch Linux, with a link to that subsection.
- `SHA256SUMS` lists the archives and the PKGBUILD.

`README.md`, "Arch Linux":

- The first way is the asset. In an empty directory: download `PKGBUILD` and `SHA256SUMS`
  of the release, check the PKGBUILD with the three commands of "From a release" with
  `PKGBUILD` as the file, then `makepkg -si`. `sudo pacman -R sagiri-bin` removes the
  package. No clone and no Rust toolchain are needed.
- What the check covers: the PKGBUILD pins the checksums of the two Linux archives, and
  `makepkg` refuses an archive with another checksum. A PKGBUILD that passes the three
  commands therefore ties the archive that `makepkg` downloads to the release. The
  archive needs no check of its own on this way.
- A PKGBUILD is a script that `makepkg` runs. It is checked before `makepkg`, not after.
- The releases published before this ticket have no such asset; the text names the last
  of them. For them, and for a checkout, `make pkg` stays as described today. It follows
  as the second way.
- The paragraph on what the package installs is unchanged.

`README.md`, "Releasing":

- The item on what the workflow publishes names the PKGBUILD: rendered from the PKGBUILD
  of the tagged commit and the checksums of the archives of the same run, attested, and
  published with the archives and `SHA256SUMS`.
- The paragraph on the time between the publication and the commit of `record` says that
  it is the PKGBUILD on `master` that names the release before. The asset of the release
  is right from the publication.

`.claude/skills/sagiri-security-review/references/guarantees.md`, G8:

- A line on the PKGBUILD of a release: rendered by the release workflow from the file of
  the tagged commit and the checksums of the archives of the same run, attested like the
  archives, and an asset of the immutable release. It pins the archives that `makepkg`
  downloads.

## Out of scope

- Running `makepkg` in the workflow. Ticket 0087 adds that check.
- A `.SRCINFO` file, publishing to the AUR, a package repository, a built package
  (`*.pkg.tar.zst`) as an asset.
- An asset for the releases that are published. They are immutable.
- A change to what `record` commits, or dropping `packaging/arch/PKGBUILD` and `make pkg`.
- A second PKGBUILD, or a name other than `PKGBUILD` for the asset.
- A package for macOS or for another distribution.
- Any change to `scripts/package.sh`, the archives or the other workflows.
- Repository settings.

## Design notes

- **Before the publication.** With immutable releases an asset is added to the draft or
  never. The file cannot come from `record`, which runs after the publication. It is
  rendered from the archives of the run, whose checksums are known once `build` is done.
- **The tagged commit is the template.** `package()` accepts a fixed list of files and
  fails on any other. That list belongs to the commit that built the archive. The asset
  of a release keeps fitting its archive when `master` moves on.
- **The asset and the file on `master`** are rendered by the same script from the same
  checksums. They differ only if `packaging/arch/PKGBUILD` changed on `master` between the
  tagged commit and the commit of `record`.
- **A job of its own.** `publish` holds `contents: write`, has no checkout and runs
  nothing from the repository. That stays. The job that runs a script of the repository
  and holds the identity token cannot write to the repository or to a release.
- **Attested.** The PKGBUILD is run on the user's machine and decides which archive is
  installed. Its origin matters as much as that of the archive, and the user checks it
  with the same three commands.
- **In `SHA256SUMS`.** The first of the three commands then works for the PKGBUILD too.
  There is no cycle: the PKGBUILD holds the checksums of the archives, `SHA256SUMS` holds
  the checksum of the PKGBUILD.
- **The check in `publish`** compares the PKGBUILD with the `SHA256SUMS` that is
  published. A PKGBUILD rendered for another version, or from other archives, stops the
  release before the draft exists.
- **The name `PKGBUILD`.** `makepkg` reads the file of that name in the current
  directory. The address is
  `https://github.com/thobens/sagiri/releases/download/v<version>/PKGBUILD`.
- **The workflow file of the tagged commit runs**, so the first release with the asset is
  a tag on a commit that contains this ticket.
- **Verify against the current documentation**: that an asset can be added to a draft
  and not to a published immutable release, that `gh release verify-asset` covers every
  asset of the release, the inputs of the attest action for a file that is not an
  archive, how `download-artifact` with `merge-multiple` places a single file, and the
  options of `makepkg` named in the README. Where the documentation differs from this
  ticket, follow the documentation and say so in the report.

## Acceptance criteria

Each is a command; the report shows the command and its result.

- [ ] `release.yml` parses as YAML. If `actionlint` is available it reports no problem
      (the report states whether it was run).
- [ ] `grep -rnE 'uses:' .github/workflows` shows only lines with a 40-character
      hexadecimal reference and a version comment, and only actions of the `actions`
      organisation.
- [ ] `grep -n 'write' .github/workflows/release.yml` shows `contents: write` for
      `publish` and `record`, and the two attestation permissions for `build` and
      `pkgbuild`, and nothing else.
- [ ] `publish` has no `actions/checkout` step and no `scripts/` call.
- [ ] The steps of `pkgbuild` after the download, run by hand in a temporary copy of the
      repository with three made-up archives of the workspace version in `dist/`, give a
      `PKGBUILD` whose `pkgver` is that version and whose two checksums are those of the
      two Linux files. `git status --porcelain` of the copy is empty afterwards.
- [ ] The two steps of `publish` that write `SHA256SUMS` and check the PKGBUILD, run by
      hand on that directory: `SHA256SUMS` has four lines, `sha256sum -c SHA256SUMS`
      succeeds, and the check passes.
- [ ] The check fails, and names what differs without printing a checksum, for a PKGBUILD
      with another `pkgver`, with one checksum changed, and with `PKGBUILD` missing.
- [ ] `scripts/release-record.sh <version> <that SHA256SUMS>` in the copy sets the two
      checksums of the Linux files.
- [ ] `README.md`, `guarantees.md`, the comment of the PKGBUILD and the comment of
      `release.yml` read as the scope says. `git diff` shows only comment lines changed in
      `packaging/arch/PKGBUILD`.
- [ ] `scripts/check.sh` passes, and `git status --porcelain` is empty afterwards.

Only verifiable on GitHub; the report states for each whether it was verified:

- [ ] A `workflow_dispatch` run from `master` is green and has the artifact
      `sagiri-PKGBUILD`. Its file holds the workspace version and the checksums of the two
      Linux archives of the run.
- [ ] After the first tag on a commit with this ticket: the release has five assets, the
      three archives, `PKGBUILD` and `SHA256SUMS`.
- [ ] With `PKGBUILD` and `SHA256SUMS` of that release downloaded: the three commands of
      "From a release" succeed for `PKGBUILD`.
- [ ] `PKGBUILD` of the release and `packaging/arch/PKGBUILD` on `master` after the commit
      of `record` are the same bytes.

Manual check, the owner's step (listed in the report as not done by the implementer):

- [ ] On Arch Linux, in an empty directory with the downloaded `PKGBUILD`: `makepkg -si`
      installs `sagiri-bin` in the version of the release, and `sagiri --version` prints
      it.

## Test plan

- The local commands of the acceptance criteria on Linux, in a temporary copy of the
  repository. The archives are made-up files with the names of the three archives. No
  release is downloaded.
- The owner runs the dry run and the first release, and checks the assets.
