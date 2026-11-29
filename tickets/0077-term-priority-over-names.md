---
id: "0077"
title: Give configured terms priority over names that overlap them
status: done
depends_on: ["0075"]
---

# 0077 — Give configured terms priority over names that overlap them

## Why

Found in the review of ticket 0075. The engine resolves overlapping findings by start,
then length: a range that starts earlier wins. A hostname that starts before a configured
term therefore pushes the term out, and the part of the term after the name stays in the
clear:

```
terms = ["build.acme-corp.com Falcon"]

kept     | x.build.acme-corp.com Falcon      -> ….fase-efup.com Falcon   (master, both schemes)
kept     | ci_build.acme-corp.com Falcon     -> op_….redo-obud.com Falcon (sagiri/v2 since 0075)
```

The same holds for `terms = ["acme-corp.com_secretx"]` on `ab_acme-corp.com_secretx`
under `sagiri/v2`. A term is something the user named as sensitive, so losing part of it
is worse than losing a guessed value.

## Scope

### `crates/sagiri-core/src/engine.rs`

- When a term finding overlaps a finding of another rule, the term wins, whatever starts
  first. The other finding is dropped or cut so that no byte of the term stays in the
  clear. The design notes say what happens to the part of the other value outside the
  term (for example the `x.` or `ci_` before it).
- Resolution stays linear in the number of findings.

### Documentation

- The Term row of `guarantees.md` and, if it changes, the README section "What is replaced,
  and what is not". The line that ticket 0075 added about this case is removed.

## Design notes

- Changing which finding wins changes the replacement of the overlapping name for existing
  keys. Decide whether the change goes under `sagiri/v2` only (detection and replacement
  already know the scheme since 0075) or under both labels because it only replaces more;
  the report says which and why.

## Acceptance criteria

- [ ] `term_wins_over_an_overlapping_name`: both examples above keep no byte of the term.
- [ ] Inputs without overlapping terms give the same output as before (pinned).
- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
