---
id: "0067"
title: Ignore a relative HOME when resolving paths
status: todo
depends_on: ["0002"]
---

# 0067 — Ignore a relative HOME when resolving paths

## Why

A key file must never be created in a place the user did not expect. A relative or empty
`XDG_*` value is ignored for that reason. `HOME` is used as it is (`paths.rs`, `xdg_dir`):
with `HOME=relhome` and no `XDG_DATA_HOME`, the key path resolves to
`relhome/.local/share/sagiri/key` below the current directory.

Found by the security review at commit `5feb6b7` (finding 26, low; guarantee G2), with a
throwaway program that calls the path functions with an injected environment. A key
created inside a project directory can end up in a repository or an archive.

## Scope

### `crates/sagiri-core/src/paths.rs`

- `xdg_dir` uses `HOME` only if it is an absolute path. A relative or empty `HOME` gives
  `PathError::NoHome`, as an unset one does.
- The doc comments of the public path functions say so.

### `README.md`, `tickets/README.md`

- Where the rule for relative `XDG_*` values is stated, `HOME` is named too. In
  `tickets/README.md` that is one line in "Files Sagiri touches".

## Out of scope

- Looking up the home directory in the user database.

## Design notes

- The config path already treats "neither `XDG_CONFIG_HOME` nor `HOME` is usable" as "no
  config file". A relative `HOME` now falls under that sentence of the README.

## Acceptance criteria

Unit tests in `paths.rs`:

- [ ] `relative_home_is_ignored`: with `HOME=relhome` and no XDG variable, the key path
      and the config path functions return `PathError::NoHome`.
- [ ] The existing tests for an absolute `HOME` pass unchanged.

Test in `crates/sagiri/tests/filter.rs`:

- [ ] `relative_home_creates_no_key`: `sagiri` with `HOME=relhome`, no XDG variable and
      no `--key-file`, run in a temporary directory, exits 1, and the directory is empty
      afterwards.

And:

- [ ] Every doc test of `paths.rs` passes.
- [ ] `scripts/check.sh` passes.
