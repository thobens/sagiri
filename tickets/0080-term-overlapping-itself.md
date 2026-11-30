---
id: "0080"
title: Find every occurrence of a term, also where it overlaps itself
status: done
depends_on: ["0079"]
---

# 0080 — Find every occurrence of a term, also where it overlaps itself

## Why

Found in the review of ticket 0079. `TermRule::detect` runs `find_iter` for each pattern,
which never returns overlapping matches of the same pattern. 0079 merges overlapping
matches of different terms, but a term that overlaps itself is found only once, and the
rest stays in the clear:

```
terms = ["ab ab"]

kept     | ab ab ab        -> om az ab     (sagiri/v2, test key: the last `ab` stays)
```

The same search also hides an occurrence behind a match that is then dropped. A match
that has a letter or digit right before or after it is skipped, but `find_iter` has
already moved past it, so a valid occurrence that starts inside the skipped match is not
found. With the term `a a`, the match at the start of `ba a a` is skipped (it follows
`b`), and the valid `a a` after it is never tried. A test of this ticket confirms the
case before it is fixed.

## Scope

### `crates/sagiri-core/src/rules/term.rs`

- Under `sagiri/v2` (through `detect_for`, as since 0075), every occurrence of a term that
  passes the word-boundary check is reported, including occurrences that overlap another
  occurrence of the same term and occurrences that start inside a skipped match. 0079's
  merge then replaces their union as one term.
- `sagiri/v1` detection does not change.
- Detection stays linear in the length of the text for a fixed config, or the design notes
  say what bound it has and `tests/cost.rs` covers the worst case (for example a long run
  of `ab ab ab …` and a term made of one repeated short word).

### Documentation

- The Term row of `guarantees.md` and, if it states the limit, the README section "What is
  replaced, and what is not".

## Acceptance criteria

- [ ] `term_overlapping_itself_keeps_no_byte`: under `sagiri/v2`, `ab ab ab` with the term
      `ab ab` and `ba a a` with the term `a a` keep no byte of an occurrence of the term.
- [ ] The same inputs under `sagiri/v1` are unchanged (pinned).
- [ ] Inputs where no term overlaps itself give the same output as before (pinned).
- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
