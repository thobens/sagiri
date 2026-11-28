---
id: "0053"
title: Run the other rules on a query part without a value
status: todo
depends_on: ["0006"]
---

# 0053 — Run the other rules on a query part without a value

## Why

`replace_query` (`url.rs`) copies a query part that has no `=` or an empty value. The
budget lists such a part as kept. But the URL match also shadows every other rule inside
it, so a value of another kind in that position stays in the clear although its rule
would have found it.

Found by the security review at commit `5feb6b7` (finding 13, medium; guarantees G5 and
G6):

```
changed  | https://build.acme-corp.com/unsubscribe?jane.doe@acme-corp.com
      -> | https://ovone.fase-efup.com/unsubscribe?jane.doe@acme-corp.com
kept     | http://localhost:8080/?10.20.30.40
kept     | http://localhost/x?+41791234567
```

With `--only email` the address in the first line is replaced. Unsubscribe links and
simple search pages put a bare value after the `?`.

## Scope

### `crates/sagiri-core/src/rules/url.rs`

- A query part without `=` is passed through `ctx.nested`, as the path and the fragment
  are. If nothing is found in it, it stays as it is: no `mimic` fallback.
- A part with `=` and an empty value is unchanged.

### `.claude/skills/sagiri-security-review/references/guarantees.md`

- URL row: "A query part without `=` changes only where another rule finds a value in
  it", in line with path and fragment.

## Out of scope

- Replacing a valueless part by `mimic` (`?abc123def456`). It cannot be told from a flag
  such as `?debug`, and it would change existing replacements.
- Query keys.

## Design notes

- **Golden vectors.** `url.rs::keys_empty_values_and_valueless_pairs_kept` pins parts
  without a finding and stays valid. If a golden vector has a valueless part in which
  another rule finds something, the ticket stops and reports it; none is expected.

## Acceptance criteria

Unit tests in `url.rs`:

- [ ] `valueless_part_is_nested`: the output for
      `https://build.acme-corp.com/unsubscribe?jane.doe@acme-corp.com` does not contain
      `jane.doe@acme-corp.com`, and the address is replaced as the bare address is.
- [ ] `valueless_flag_is_kept`: `https://a.test/x?debug&verbose` is unchanged.
- [ ] `keys_empty_values_and_valueless_pairs_kept` passes unchanged.

And:

- [ ] Every golden vector passes unchanged.
- [ ] `guarantees.md` is updated as described.
- [ ] `scripts/check.sh` passes.
