---
id: "0064"
title: Make the documented release verification check what the README says
status: todo
depends_on: ["0035"]
---

# 0064 — Make the documented release verification check what the README says

## Why

The README tells a user how to check a downloaded archive, and says what the commands
prove. They prove less.

Found by the security review at commit `5feb6b7` (finding 24, low; guarantee G8), from the
help texts of `gh` 2.104.0:

- `gh release verify <tag>` "checks that the specified release has a valid attestation".
  It does not read the downloaded file. `gh release verify-asset <tag> <file>` does.
- `gh attestation verify <file> --repo thobens/sagiri` checks that the archive was
  attested by some workflow of the repository. The README says it checks "this
  repository's release workflow from the tagged commit". The flags for that exist:
  `--signer-workflow` and `--source-ref`.
- `SHA256SUMS` comes from the same place as the archive.

So an archive that any workflow run in the repository attested, on any branch, passes the
documented check. That needs write access to the repository; pull requests from forks get
no identity token.

## Scope

### `README.md`, "From a release"

- The commands become:

  ```
  sha256sum -c --ignore-missing SHA256SUMS
  gh release verify-asset v<version> sagiri-<version>-<target>.tar.gz --repo thobens/sagiri
  gh attestation verify sagiri-<version>-<target>.tar.gz --repo thobens/sagiri \
      --signer-workflow thobens/sagiri/.github/workflows/release.yml \
      --source-ref refs/tags/v<version>
  ```

- The text says what each line proves: the checksum guards against a damaged download and
  nothing more; `verify-asset` ties the file to the immutable release; `attestation
  verify` ties it to the release workflow and the tag.
- "Releasing": the sentence that a published release cannot be changed names its
  condition, the repository setting for immutable releases.

## Out of scope

- A verification step inside the `publish` job.
- Signing with a key of the project's own.

## Design notes

- The exact flag names are taken from `gh attestation verify --help` and
  `gh release verify-asset --help` of the current `gh` when the ticket is done; the
  report quotes them. They can only be run against a real release.

## Acceptance criteria

- [ ] The README has the three commands and the three explanations.
- [ ] The report quotes the help text for every flag that is used.
- [ ] If a release exists by then: the commands are run against it and their output is in
      the report. Otherwise the report says "not run: no release yet".
- [ ] `scripts/check.sh` passes.
