---
id: "0065"
title: Keep the filter tests away from a real config file
status: done
depends_on: ["0012"]
---

# 0065 — Keep the filter tests away from a real config file

## Why

Nothing that `scripts/check.sh` runs may touch real user data. The helper of
`crates/sagiri/tests/filter.rs` builds a command that "never sees the real environment":
it removes `SAGIRI_KEY_FILE` and points `HOME` and the XDG directories into a temporary
directory. It does not remove `SAGIRI_CONFIG`, and it passes no `--config`.

Found by the security review at commit `5feb6b7` (finding 25, low; guarantee G1). With
`SAGIRI_CONFIG` exported in the shell, `scripts/check.sh` and the `check()` of the
PKGBUILD load the developer's real config, terms included, in every filter test. A test
that prints its output on failure would print text obfuscated with those terms, and a
term that matches the test input makes tests fail for no visible reason. The helpers of
`tests/session.rs`, `tests/cli_tool.rs`, `tests/config.rs` and `tests/session_x11.rs`
remove the variable.

## Scope

### `crates/sagiri/tests/filter.rs`

- The helper removes `SAGIRI_CONFIG`.

### `crates/sagiri/tests/`

- One shared test, `helpers_clear_sagiri_environment`, that keeps the helpers honest: it
  sets `SAGIRI_CONFIG` and `SAGIRI_KEY_FILE` to a path that does not exist and runs one
  command through each helper. A helper that lets a variable through fails, because a
  config path given by the environment must exist.

## Out of scope

- Running the test suite under `env -i`.

## Acceptance criteria

- [ ] `SAGIRI_CONFIG=/nonexistent cargo test -p sagiri --test filter --locked` passes. On
      `master` it fails.
- [ ] `helpers_clear_sagiri_environment` passes and fails when one `env_remove` is taken
      out by hand.
- [ ] `scripts/check.sh` passes.
