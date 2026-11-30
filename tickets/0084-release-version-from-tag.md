---
id: "0084"
title: Take the release version from the tag and record it on master
status: todo
depends_on: ["0035", "0064", "0082"]
---

# 0084 — Take the release version from the tag and record it on master

## Why

A release has its version in three places that a person sets by hand: the tag, the
workspace `Cargo.toml` (with `Cargo.lock`), and `pkgver` with the two checksums in
`packaging/arch/PKGBUILD`. The tag `v0.2.0` was pushed on a commit whose `Cargo.toml` still
said `0.1.2`, and the release workflow stopped at `scripts/release-tag-check.sh`.

The tag becomes the only place. A pushed tag `v<version>` still starts the release
workflow. The workflow sets the workspace version to `<version>` in its checkout before it
checks, builds and packs, and after the release is published it commits that version and
the PKGBUILD of the release to `master`.

## Scope

### `scripts/set-version.sh` (new)

`scripts/set-version.sh <version>`

- `<version>` is `X.Y.Z`: three decimal numbers without leading zeros, separated by dots,
  and nothing else. No `v`, no pre-release part, no build metadata. Anything else, or a
  wrong number of arguments, is exit status 2 with the usage line, and no file changes.
- Sets `version` in the table `[workspace.package]` of the workspace `Cargo.toml` to
  `<version>` and makes the entries of the packages `sagiri` and `sagiri-core` in
  `Cargo.lock` follow.
- Changes nothing else. The diff afterwards is one line of `Cargo.toml` and one line per
  workspace package in `Cargo.lock`. No other package of `Cargo.lock` changes.
- Fails with status 1 unless `[workspace.package]` holds exactly one `version` line.
- Ends by reading the version back with
  `cargo metadata --format-version 1 --no-deps --locked` and fails with status 1 unless
  both packages report `<version>`. A `Cargo.lock` that did not follow is caught here.
- With the version already set it changes nothing and exits 0.
- Runs on the Linux and macOS runners of the release workflow: no option that only GNU
  `sed` has.
- The header comment gives usage and exit statuses, as in `scripts/package.sh`.

### `scripts/release-record.sh` (new)

`scripts/release-record.sh <version> <SHA256SUMS file>`

Brings the working tree to the state that `master` has after the release `<version>`. It
edits files only: no network, no `makepkg`, no `git` command that writes.

- `<version>` as in `set-version.sh`. Wrong usage, or a file that cannot be read, is exit
  status 2.
- `Cargo.toml` and `Cargo.lock`: if `<version>` is higher than the workspace version, it
  runs `scripts/set-version.sh <version>`. Otherwise it leaves them alone.
- `packaging/arch/PKGBUILD`: if `<version>` is not lower than `pkgver`, it sets
  `pkgver=<version>`, `pkgrel=1`, and `sha256sums_x86_64` and `sha256sums_aarch64` to the
  checksums that the file gives for `sagiri-<version>-x86_64-unknown-linux-gnu.tar.gz` and
  `sagiri-<version>-aarch64-unknown-linux-gnu.tar.gz`. Otherwise it leaves the file alone.
  - It accepts the lines that `sha256sum` writes, in text and in binary mode.
  - It fails with status 1 and names the archive if the file has no line for one of the two
    archives or more than one, or if a checksum is not 64 lowercase hexadecimal digits.
  - It fails with status 1 unless the PKGBUILD holds each of the four assignments exactly
    once.
  - It changes these four lines and no other. It never writes `SKIP`.
- Everything is validated before the first file is written. A run that fails changes
  nothing.
- Versions are compared number by number (`0.1.10` is higher than `0.1.9`).
- It prints the files it changed, one per line, and nothing of their content. A second
  run with the same arguments changes nothing and exits 0.

### `scripts/release-tag-check.sh`

- `<tag>` must be `v` followed by a version as `set-version.sh` accepts it. Otherwise exit
  status 1.
- The version of the tag must not be lower than the workspace version, compared number by
  number. A lower one is exit status 1, and the message names both versions. An equal one
  is accepted: the version was set by hand before the tag.
- The check that the commit is an ancestor of `origin/master` is unchanged, and so are
  the exit statuses.
- On success it prints whether the tag matches the workspace version or the release sets
  it, with both versions.

### `.github/workflows/release.yml`

- `verify`: on a tag ref, after the tag check and before `scripts/check.sh`, a step runs
  `scripts/set-version.sh` with the tag without its `v`. `check.sh` then checks the tree
  that is built.
- `build`: on a tag ref, the same step runs before `make release`. The binaries, their
  `--version` and the archive name then carry the version of the tag. `scripts/package.sh`
  is not changed: it reads the workspace version, which is now the tag's.
- Both steps are on the ref, not the event, like the tag check: a dry run started from a
  tag builds what the release of that tag would build. A dry run started from a branch
  builds the workspace version as today.
- A new job `record`, `needs: publish`, with the same condition as `publish`
  (`github.event_name == 'push'`) and `permissions: contents: write`:
  1. checks out the tip of `master`, not the tag, with credentials that can push;
  2. downloads `SHA256SUMS` of the published release to a directory outside the checkout
     (`gh release download "$TAG" --pattern SHA256SUMS`);
  3. runs `scripts/release-record.sh` with the version and that file;
  4. if `git status --porcelain` is empty, says that there is nothing to record and
     succeeds;
  5. otherwise commits `Cargo.toml`, `Cargo.lock` and `packaging/arch/PKGBUILD` as
     `github-actions[bot]` with the message `Set the version to <version>` and pushes to
     `master`.
- A push that `master` refuses fails the job. Running the job again repeats the steps on
  the new tip.
- `publish` and `record` are the only jobs with `contents: write`.
- The comment at the top of the file describes the new steps.

### `packaging/arch/PKGBUILD`

- The comment at the top says that the release workflow writes `pkgver`, `pkgrel` and the
  two checksums with `scripts/release-record.sh`, and how to do the same by hand. The
  manual instructions it holds today go. No other line of the file changes.

### Documentation

`README.md`, "Releasing":

- The steps become one: create the tag `v<version>` on a commit of `master` and push it.
  The version is higher than the one in `Cargo.toml`.
- What the workflow does with the tag: the tag check, the version set in the checkout,
  and the commit on `master` after the release is published.
- `Cargo.toml` on `master` names the last recorded release. At the tagged commit it names
  the release before it. Building a release from its tag needs
  `scripts/set-version.sh <version>` first.
- Between the publication and the commit of `record` the PKGBUILD names the release
  before it. If `record` fails: run the job again, or run `scripts/release-record.sh` with
  the downloaded `SHA256SUMS` and commit the result.
- The step that had a person check the two Linux archives with `gh attestation verify`
  before pinning the checksums goes. The design notes say why.
- The sentence about what the workflow refuses follows the new tag check.

`README.md`, "From a release":

- The item on `gh attestation verify` says that the archive is built from the tagged
  commit with the version in `Cargo.toml` and `Cargo.lock` set to the version of the tag.
  The three commands are unchanged.

`CLAUDE.md`:

- One line under "Commands" or "Hard rules": the release workflow sets the workspace
  version and `pkgver` from the tag; they are not edited by hand.

`.claude/skills/sagiri-security-review/references/guarantees.md`:

- The line on release binaries says that they are built from the tagged commit with the
  workspace version set from the tag.

## Out of scope

- Another trigger than a tag push: a manual run with a version input, a release from a
  pull request.
- Moving or deleting a tag. The tag `v0.2.0` that exists stays the owner's decision; see
  the design notes.
- Pre-release versions and build metadata.
- A changelog, release notes other than the generated ones, `cargo publish`.
- A pull request for the commit of `record`, or a token other than the `GITHUB_TOKEN`.
- Repository settings: a ruleset on `master` that lets the workflow push.
- Running `makepkg` in the workflow, publishing to the AUR.
- Verifying the attestation in `record`.
- Any change to `scripts/package.sh`, the layout of the archive or the other workflows.

## Design notes

- **The version is typed once.** With the tag as the only place, a tag and a `Cargo.toml`
  that disagree cannot stop a release.
- **The built tree differs from the tagged commit**, by the version line of `Cargo.toml`
  and the two entries in `Cargo.lock`, and by nothing else. `set-version.sh` makes the
  same change for anyone who rebuilds from the tag. The attestation still names the
  workflow, the tag and the commit. The alternative, committing the version before the
  build, would need the tag on a commit that does not exist when the tag is pushed, or a
  tag that moves, and the release rules forbid moving a tag.
- **One commit, after the publication.** `master` changes only for a release that was
  published. A release that fails leaves no trace on `master`.
- **The checksums come from the run that built and attested the archives**, through the
  published `SHA256SUMS`. The check of the origin that a person did before pinning them
  guarded against checksums copied from the wrong place; here there is no copy by hand.
  The check in "From a release" stays what a user runs.
- **Not lower, instead of equal.** The tag check accepts any version from the workspace
  version up. A rule "exactly the next version" would refuse `v0.2.1` after a `v0.2.0`
  that failed and was never published. A tag that names a wrong, higher version is
  released as that version; the tag ruleset and a dry run from the tag are the guard.
- **Never lower.** A release of an older line, tagged after a newer one was recorded,
  leaves `Cargo.toml` and the PKGBUILD at the newer release.
- **A push with the `GITHUB_TOKEN` starts no workflow.** The commit of `record` does not
  run `ci.yml` or `audit.yml`. Its `Cargo.toml` and `Cargo.lock` are the change that
  `verify` checked at the tag; its PKGBUILD lines are written by a script with its own
  acceptance criteria.
- **The workflow file of the tagged commit runs**, so the first release under this ticket
  is a tag on a commit that contains it. The tag `v0.2.0` points at an earlier commit and
  runs the old check whenever it is pushed again. `record` checks out `master` and uses
  the scripts of its tip.
- **Verify against the current documentation**: how `Cargo.lock` follows the version
  (`cargo update --workspace` is the candidate; it must leave every other package alone
  and work on a runner with an empty cargo cache), the checkout input for credentials
  that can push, the name and address of `github-actions[bot]`, the options of
  `gh release download`, and that a push with the `GITHUB_TOKEN` starts no workflow.
  Where the documentation differs from this ticket, follow the documentation and say so
  in the report.

### Repository settings (the owner's steps)

Listed in the report as not done by the implementer:

- If a ruleset protects `master`: let the release workflow push to it.
- Create and push the first tag on a commit that contains this ticket.

## Acceptance criteria

Each is a command; the report shows the command and its result. The scripts are run in a
temporary copy of the repository (a `git worktree` or a clone), so that the checkout is
not changed. `W` is the workspace version at the time of the ticket.

- [ ] `bash -n` succeeds for the three scripts; the two new ones are executable.
- [ ] `scripts/set-version.sh 9.9.9`: `cargo metadata --no-deps --locked` reports `9.9.9`
      for `sagiri` and `sagiri-core`; `git diff --numstat` shows one changed line in
      `Cargo.toml`, two in `Cargo.lock` and no other file; `cargo build --locked` succeeds
      and `target/debug/sagiri --version` prints `sagiri 9.9.9`.
- [ ] A second `scripts/set-version.sh 9.9.9` changes nothing, and so does
      `scripts/set-version.sh W` on an unchanged tree.
- [ ] `set-version.sh` exits 2 and changes no file for each of: no argument, an empty
      argument, `v1.2.3`, `1.2`, `1.2.3.4`, `1.2.3-rc1`, `01.2.3`.
- [ ] `release-tag-check.sh` accepts `vW` and a tag with a higher patch, minor or major
      number. It exits 1 for a tag below `W` and names both versions, and exits 1 for
      `W` without the `v`, for `v1.2` and for `v1.2.3-rc1`.
- [ ] With the workspace version set to `0.1.9`, `release-tag-check.sh` accepts `v0.1.10`
      and rejects `v0.1.8`.
- [ ] `release-tag-check.sh` still exits 1 for a commit that is not an ancestor of
      `origin/master`.
- [ ] `release-record.sh 9.9.9 <file>` with a file of three lines for the archives of
      `9.9.9` and made-up checksums: `Cargo.toml` and `Cargo.lock` are at `9.9.9`, and
      `git diff packaging/arch/PKGBUILD` shows `pkgver=9.9.9`, `pkgrel=1`, the two
      checksums of the file and no other changed line. `bash -n packaging/arch/PKGBUILD`
      succeeds. If `makepkg` is installed, `makepkg --printsrcinfo` shows the four values
      (the report states whether it was run).
- [ ] The same with `pkgrel` set to 3 beforehand ends with `pkgrel=1`.
- [ ] A second run with the same arguments changes nothing and exits 0.
- [ ] `release-record.sh` exits 1, names the archive and changes no file when the line of
      one Linux archive is missing, when it is there twice, and when its checksum has 63
      digits.
- [ ] With a version below `W` and below `pkgver`, `release-record.sh` changes nothing
      and exits 0. With a version equal to the workspace version and above `pkgver`, it
      changes only the PKGBUILD.
- [ ] No output of the three scripts holds a checksum or a line of a file it read.
- [ ] `release.yml` parses as YAML. If `actionlint` is available it reports no problem
      (the report states whether it was run).
- [ ] `grep -rnE 'uses:' .github/workflows` shows only lines with a 40-character
      hexadecimal reference and a version comment, and only actions of the `actions`
      organisation.
- [ ] `grep -n 'write' .github/workflows/release.yml` shows `contents: write` for
      `publish` and `record` and the two attestation permissions of `build`.
- [ ] `README.md`, `CLAUDE.md`, `guarantees.md` and the comment of the PKGBUILD read as
      the scope says.
- [ ] `scripts/check.sh` passes, and `git status --porcelain` is empty afterwards.

Only verifiable on GitHub; the report states for each whether it was verified:

- [ ] A `workflow_dispatch` run from `master` is green, and its three archives carry the
      workspace version.
- [ ] After the first tag above the workspace version: the three archives carry the
      version of the tag, `bin/sagiri --version` of a Linux archive prints it, and the
      three commands of "From a release" succeed.
- [ ] `master` has one new commit by `github-actions[bot]` that changes `Cargo.toml`,
      `Cargo.lock` and `packaging/arch/PKGBUILD` and nothing else, and the checksums in
      the PKGBUILD equal those in `SHA256SUMS` of the release.
- [ ] On Arch Linux, with that commit pulled: `make pkg` succeeds.

## Test plan

- The local commands of the acceptance criteria on Linux, in a temporary copy of the
  repository. `origin/master` of the copy must exist for the tag check.
- The `SHA256SUMS` files of the criteria are written by hand with made-up checksums. No
  release is downloaded.
- The owner runs the dry run and the first release, and checks the commit on `master`.
