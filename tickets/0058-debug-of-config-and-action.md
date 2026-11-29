---
id: "0058"
title: Hand-written Debug for Config and for the paste action
status: done
depends_on: ["0011", "0012"]
---

# 0058 — Hand-written Debug for Config and for the paste action

## Why

A type that holds content must not derive `Debug`: one `{:?}` in an error context, an
`expect` or a failing test prints the content. The project writes these impls by hand for
`Key`, `Finding`, `Rendered`, `Allowlist` and `Content`. Two types were missed.

Found by the security review at commit `5feb6b7` (finding 18, low; guarantee G1):

- `Config` (`sagiri-core/src/config.rs`) derives `Debug` and holds `terms` and `allow`. It
  is part of the public API.
- `Action` (`sagiri/src/tui/app.rs`) derives `Debug`, and `Action::Paste(String)` holds
  the pasted text.

No code outside tests formats either today, and no test pins that.

## Scope

- `Config`: `Debug` by hand. It shows the number of `allow` entries and of `terms`, and
  `rules` and `session` as they are. `SessionConfig::hotkey` is a key combination, not
  content, and stays visible.
- `Action`: `Debug` by hand. `Paste` shows the number of bytes; the other variants show
  their name.
- Doc comments of both say what `Debug` shows, as the other hand-written impls do.

## Out of scope

- A lint that forbids `derive(Debug)` on types with a `String`.

## Design notes

- `Config` also derives `PartialEq`, `Clone` and `Deserialize`; those stay.
- Tests that compare two `Config` values with `assert_eq!` keep working; on failure they
  now print counts instead of entries.

## Acceptance criteria

- [ ] `config_debug_hides_entries` in `config.rs`: the `Debug` output of a config with
      the term `CANARY-7f3a` and the allow entry `canary.acme-corp.com` contains neither.
- [ ] `paste_action_debug_hides_text` in `tui/app.rs`: the `Debug` output of
      `Action::Paste("CANARY-7f3a".into())` does not contain `CANARY`.
- [ ] `grep -n 'derive(.*Debug' crates/sagiri-core/src/config.rs` no longer lists the
      line above `pub struct Config`.
- [ ] `scripts/check.sh` passes.
