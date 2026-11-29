---
id: "0054"
title: Do not return a fragment unchanged at the nesting limit
status: done
depends_on: ["0003"]
---

# 0054 — Do not return a fragment unchanged at the nesting limit

## Why

`Context::nested` (`rule.rs`) runs the whole engine on a fragment and returns the fragment
unchanged at depth 8 (`MAX_DEPTH`). The limit exists so that a rule that nests on its own
match terminates. For crafted input it is also a way to get a value out in the clear.

Found by the security review at commit `5feb6b7` (finding 14, medium; guarantee G6). Nine
times `http://a.test/` followed by
`http://deploy:hunter2@build.acme-corp.com/p/10.20.30.40?token=abc123#jane.doe@acme-corp.com`
gives an output in which `deploy:hunter2@build.acme-corp.com` and `10.20.30.40` are
unchanged. With eight prefixes only the address in the path survives.

It needs the user's value directly behind a prefix that an attacker chose, in one token
without whitespace. No common format does that, hence medium.

## Scope

### `crates/sagiri-core/src/rule.rs`, `engine.rs`

- At the limit, `nested` runs the engine once more with the rules that do not nest (every
  rule except the URL rule), instead of returning the fragment. A rule tells the engine
  whether it nests through a new method of `Rule` with a default of `false`; the URL rule
  returns `true`.
- The recursion still ends: a rule that does not call `nested` cannot go deeper.

## Out of scope

- A higher limit.
- Replacing what is left at the limit by `mimic`.

## Design notes

- **The pinned `Rule` trait gains a method with a default**, so every existing
  implementation and the doc example keep compiling. `tickets/README.md` gets the line in
  the pinned API.
- **`nested_on_whole_match_terminates`** uses a test rule that nests on its whole match.
  With the default of `false` its behaviour changes: the rule would be run again at the
  limit and nest again. The test rule therefore reports that it nests, and the expected
  output stays `foo!!!!!!!!!`.
- **Golden vectors are not affected**: none reaches depth 8.
- What remains at the limit: the path, the userinfo and the query of a URL at depth 9 are
  not treated as parts of a URL. Addresses, hostnames, email addresses and terms in them
  are replaced.

## Acceptance criteria

Unit tests in `engine.rs`:

- [ ] `values_at_the_nesting_limit_are_replaced`: for the input above with nine prefixes,
      the output contains neither `build.acme-corp.com` nor `10.20.30.40` nor
      `jane.doe@acme-corp.com`.
- [ ] `nested_on_whole_match_terminates` passes with the same expected output.

And:

- [ ] Every golden vector passes unchanged.
- [ ] The doc test of `Rule` passes; a new public method has a doc comment.
- [ ] `scripts/check.sh` passes.
