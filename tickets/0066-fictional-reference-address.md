---
id: "0066"
title: Use a documentation address as the reference example
status: done
depends_on: ["0004"]
---

# 0066 — Use a documentation address as the reference example

## Why

Test data is fictional: documentation IP ranges, published test numbers, made-up names.
The address used as the project's reference example is `172.55.0.1`. It lies outside
`172.16/12` and is an ordinary public address that belongs to someone.

Found by the security review at commit `5feb6b7` (finding 25, low; the definition of done
in `tickets/README.md`). The address appears in 12 source files and 11 tickets, among them
the sample text of the session tests (`server 172.55.0.1 is down`), a golden vector
(`tests/golden_ip.rs`: `172.55.0.1` gives `125.91.180.30`) and the category table of
`rules/ip.rs`, where it stands for "public, right next to a private block".

The decision after the review: the reference example becomes an address of a
documentation range.

## Scope

### Sources and tests

- `172.55.0.1` is replaced by `198.51.100.7` wherever it is an example: sample texts,
  expected outputs, comments, doc comments, `PLAN.md`. Expected outputs are recomputed
  with the test key by running the code, not by hand.
- `tests/golden_ip.rs`: the vector for `172.55.0.1` is replaced by the vector for
  `198.51.100.7`. The mapping does not change; one input of the list does.
- `rules/ip.rs`, category table: the row that needs an address just outside `172.16/12`
  uses the two edges of the block, `172.15.255.255` and `172.32.0.0`, with a comment that
  they are the edges and not examples.

### Tickets

- Tickets are history and stay as they are. `tickets/README.md` is not touched.

### `.claude/skills/sagiri-security-review/references/guarantees.md`

- The row of this ticket is removed from "Decided, not yet in the code".

## Out of scope

- `acme.com` and other made-up names under real suffixes. Reserved names
  (`example.com`, `.test`) are kept by design and cannot serve as vectors; the definition
  of done allows made-up names.
- Rewriting git history.

## Design notes

- **This is the one case where a golden vector line changes without a breaking change.**
  No replacement of any value changes for any key; the list of pinned inputs does. The
  commit message says so, and the vector for `198.51.100.7` is added in a first commit
  that still has the old line, so that the history shows both passing against the same
  code.
- The phone number examples outside reserved ranges (`+41 79 123 45 67`) are a separate
  question and not part of this ticket.

## Acceptance criteria

- [ ] `grep -rn '172\.55\.0\.1' crates PLAN.md README.md` finds nothing.
- [ ] `git log` shows the commit in which both vectors pass, before the commit that
      removes the old line.
- [ ] Every other golden vector passes unchanged.
- [ ] `scripts/check.sh` passes; `scripts/x11-test.sh` passes (it uses the sample text).
- [ ] `guarantees.md` is updated as described.
