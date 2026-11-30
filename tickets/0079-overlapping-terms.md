---
id: "0079"
title: Replace every byte of terms that overlap each other
status: done
depends_on: ["0077"]
---

# 0079 — Replace every byte of terms that overlap each other

## Why

Found in the review of ticket 0077. `TermRule::detect` runs each configured pattern on its
own, so two terms can overlap. The engine resolves them as all values: the one that starts
first wins, then the longest, and the other is not replaced as a term. The part of the
losing term outside the winner stays in the clear:

```
terms = ["build.acme-corp.com", "acme-corp.com Falcon"]

kept     | build.acme-corp.com Falcon        (Falcon stays, both schemes)
kept     | x.build.acme-corp.com Falcon      (Falcon stays, sagiri/v2 after 0077)
```

The same holds for `acme-corp` with `corp.com Falcon`. A term that loses to another term
also cuts nothing under 0077's rule, so the second example keeps `Falcon` although
`acme-corp.com Falcon` crosses the end of the name. Each term is something the user named
as sensitive, so no byte of any of them should stay.

## Scope

### `crates/sagiri-core/src/engine.rs` (and `rules/term.rs` if needed)

- Under `sagiri/v2`, overlapping term findings are resolved so that every byte of every
  term is replaced (for example by merging overlapping terms into one finding, or by
  cutting the later one at the end of the earlier one). The design notes say which and
  what the replacement of the merged or cut part is derived from.
- A term that results from that resolution and crosses the end of a value of another rule
  cuts it as 0077 does.
- `sagiri/v1` output does not change.
- Resolution stays O(n log n) in the number of candidates.

### Documentation

- The Term row of `guarantees.md` and the README bullet "Terms that overlap each other".

## Design notes

- A merged finding has no single configured term as its seed. Decide whether its
  replacement is derived from the lower-cased merged text under the term domain (the same
  merged text gets the same replacement everywhere) or from the parts, and say what that
  means for linkability with the same terms seen alone.

## Acceptance criteria

- [ ] `overlapping_terms_keep_no_byte`: under `sagiri/v2`, both examples above and
      `acme-corp` + `corp.com Falcon` keep no byte of either term.
- [ ] The same inputs under `sagiri/v1` are unchanged (pinned).
- [ ] Inputs without overlapping terms give the same output as before (pinned).
- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
