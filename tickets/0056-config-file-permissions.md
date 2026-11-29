---
id: "0056"
title: Warn about a config file that group or others can read
status: done
depends_on: ["0012"]
---

# 0056 — Warn about a config file that group or others can read

## Why

The config file holds the `terms`: the names the user wants hidden. The key file is
refused when group or others can access it. The config file is read whatever its mode
(`config.rs`, `Config::load`), and nothing tells the user that another user of the
machine can read the terms.

Found by the security review at commit `5feb6b7` (finding 16, low; guarantee G1, another
user on the same machine): a config file with mode 0644 was read without a message. The
README warns about sharing and committing the file, not about its mode.

Whether to refuse such a file is an open point of the review baseline. Refusing would
break set-ups that manage the file from a dotfiles repository. This ticket implements the
proposal: a warning.

## Scope

### `crates/sagiri/src/setup.rs`

- After a config file with a non-empty `terms` list is loaded, its mode is checked on the
  opened file or right after reading. If group or others have any access, one line goes
  to stderr: the path, and that the file holds terms and should have mode 0600.
- The warning names the path and nothing from the file.
- A file without terms gives no warning.
- `sagiri-core` gets no printing: the check returns a value and the binary crate prints.

### `README.md`

- Configuration, at the existing warning: `chmod 600` for a file with terms.

## Out of scope

- Refusing the file.
- Checking the mode of the directories above it.
- The interactive UI: the warning is printed before the UI starts, like other start-up
  messages.

## Acceptance criteria

Tests in `crates/sagiri/tests/config.rs`:

- [ ] `readable_config_with_terms_warns`: mode 0644 and one term; exit status 0, stdout
      holds the obfuscated text, stderr names the config path and `0600` and does not
      contain the term.
- [ ] `private_config_with_terms_is_silent`: mode 0600; stderr is empty.
- [ ] `readable_config_without_terms_is_silent`: mode 0644, only `allow`; stderr is
      empty.

And:

- [ ] `scripts/check.sh` passes.
- [ ] `guarantees.md`: the open point is replaced by an accepted-limits row or removed,
      as the review of this ticket decides.
