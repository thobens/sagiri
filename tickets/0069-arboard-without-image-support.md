---
id: "0069"
title: Build arboard without image support
status: done
depends_on: ["0015"]
---

# 0069 — Build arboard without image support

## Why

Sagiri reads and writes text and asks for a file list. It never reads an image from the
clipboard. `crates/sagiri/Cargo.toml` enables `arboard` with its default features, which
include `image-data`. That links an image stack into all three binaries: `image`, `png`,
`flate2`, `fdeflate`, two versions of `miniz_oxide`, `moxcms`, `pxfm`, `bytemuck`,
`crc32fast`, `simd-adler32` on Linux, and `tiff` and `zune-jpeg` on other targets.

Found by the security review at commit `5feb6b7` (finding 27, low; guarantee G8). Every
linked crate is code that an automatic update can change and that the audit has to cover.
None of this code is called.

## Scope

### `crates/sagiri/Cargo.toml`

- `arboard = { version = "…", default-features = false, features = ["wayland-data-control"] }`.

### `tickets/README.md`

- The crate table says "no default features" for `arboard`, and lists the two direct
  dependencies that are missing from it: `unicode-width` and `predicates`.

## Out of scope

- Replacing `arboard`.

## Design notes

- If a function Sagiri calls (`file_list`, the Linux extension traits) is behind a
  default feature, that feature is enabled by name and the report says which.
- The macOS build cannot be checked on Linux. CI builds it; the report says whether that
  was observed.

## Acceptance criteria

- [ ] `cargo tree -p sagiri -e normal --locked` no longer contains `image`, `png` or
      `tiff`. The report gives the number of crates before and after.
- [ ] `cargo tree -d --locked` lists no second `miniz_oxide`.
- [ ] `scripts/check.sh` and `scripts/x11-test.sh` pass.
- [ ] `scripts/audit.sh` passes, or the report says that it could not run.
