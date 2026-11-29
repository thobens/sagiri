---
id: "0073"
title: Replace the query values in the field after a cut URL
status: done
depends_on: ["0044"]
---

# 0073 — Replace the query values in the field after a cut URL

## Why

Since ticket 0044, a URL's host ends at the first `,`, `;` or `|`, and the next field is
detected as if it stood alone. Before, the URL took the rest of the field in as its path and
query, and `replace_url` replaced every query value in it. Now a query value in the next
field is replaced only if that field is itself a detected URL. Everything else keeps its
query values in the clear:

```
https://www.acme-corp.com;git.acme-corp.com/reset?token=s3cretvalue    host only
https://www.acme-corp.com,reset?token=s3cretvalue                      nothing
https://www.acme-corp.com;/reset?token=s3cretvalue                     nothing
https://www.acme-corp.com;1https://git.acme-corp.com/?token=s3cretvalue host only
```

In the last line the URL rule skips the URL because a digit comes right before its scheme
(a non-ASCII letter does the same; an ASCII letter becomes part of the scheme). Each field
on its own behaves the same way today, so this is not a new kind of leak, but each of these
lines was fully replaced before 0044.

Found by the reviewer of ticket 0044 and recorded as the open point "The field after a cut
URL is on its own" in `.claude/skills/sagiri-security-review/references/guarantees.md`.
`tests/url_field_separator.rs` (`field_after_a_cut_url_is_on_its_own`) pins today's
output.

## Scope

### `crates/sagiri-core/src/rules/url.rs`

- When a URL is cut at a field separator and the rest of its whitespace-delimited match
  holds a `?` (or a `#`) before the next `scheme://` the rule detects, the query and the
  fragment of that rest are replaced as `replace_url` replaces them in a URL: each value
  through `ctx.nested`, falling back to `mimic`, allowed values kept (ticket 0042).

  **Deviation (accepted in review).** Only the query values are reported, from a `?` that
  comes before any `#` up to the next `#`, within the field up to the next `,`, `;` or `|`.
  Each run of letters and digits in a value is its own finding, and the fragment is left
  to the other rules. Reason: in the first review round a finding for the whole query or
  the whole value started earlier than the matches of other rules and pushed them out of
  the engine. Keys holding an IP address or a hostname, and phone numbers, card numbers or
  terms that start inside a value and run on past it, lost the replacement they got on
  `master`. The other rules only start a match after a boundary, so a run never pushes
  one out. Costs:
  - An allow entry for a whole value with punctuation does not keep it: with
    `allow = ["build-2024"]`, `;x?v=build-2024` becomes `;x?v=ufova-5333`.
  - Runs are derived on their own, so values that share a run show it: `abc-def` and
    `abc-xyz` share `ife-`, and `?t=abc` in an ordinary URL gives `ife` as well.
- The host or path in front of the `?` is left to the other rules, as today: the hostname
  rule still replaces `git.acme-corp.com` with its usual mapping.
- A URL with a scheme in the next field is detected as today (0044).
- The detection stays linear in the length of the input (ticket 0043); the cost tests get
  a case for it.

### Tests

- Unit tests for each line of the table above: no `s3cretvalue` in the output, and the
  first URL's host equals its host on its own.
- `field_after_a_cut_url_is_on_its_own` is rewritten for the new behaviour.
- A field without `?` or `#` after a cut URL behaves as today.

## Out of scope

- Detecting a URL directly after a digit or non-ASCII letter as a URL. Only its query values
  are covered here.
- Query values in text that does not follow a cut URL (a bare `reset?token=…` on its own).
- The userinfo case of 0044 (`https://www.acme-corp.com,info@acme-corp.com`), which is its
  own open point.

## Design notes

- **Why not detect the rest as a URL.** A field without a scheme is not a URL, and its host
  should keep the mapping it gets on its own, so that the same host is consistent across
  pastes. Only the query values, which 0044 stopped replacing, come back under the URL
  rule.
- **Replacement range.** The finding for the rest covers only the query and fragment
  (from the `?` or `#` to the end of the trimmed field), so it does not overlap the
  hostname rule's finding for the host.

## Acceptance criteria

- [ ] `query_after_cut_url_is_replaced`: for each line of the table above, the output
      contains neither `s3cretvalue` nor `acme-corp.com`.
- [ ] `field_after_a_cut_url_is_on_its_own` is updated, and a field without `?` or `#`
      still equals its output on its own.
- [ ] The cost tests of 0043 pass, with a new case of a cut URL followed by `?a=b` repeated.
- [ ] The open point "The field after a cut URL is on its own" is removed from
      `guarantees.md`, and the URL row of the leakage budget says what the field after a
      cut URL keeps.
- [ ] Golden vectors unchanged.
- [ ] `scripts/check.sh` passes.

## Test plan

- Unit tests in `url.rs` next to the tests of 0044, engine tests in
  `tests/url_field_separator.rs`, the cost case in `tests/cost.rs`.
