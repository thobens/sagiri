---
id: "0071"
title: A second scheme label next to sagiri/v1
status: todo
depends_on: []
---

# 0071 — A second scheme label next to `sagiri/v1`

## Why

The same key must give the same replacements in every version. Golden vectors pin that,
and a fix that changes a replacement for an existing key needs a new scheme label next to
`sagiri/v1` (`tickets/README.md`, "How consistency works").

The security review at commit `5feb6b7` found three places where the right fix changes
replacements:

| Change | Ticket |
|---|---|
| An IP address inside a hostname gets the replacement of the bare address | 0070 |
| The last label of a URL host that is no known suffix is replaced | 0052 |
| The rest of a query value that another rule replaced in part is replaced too | none yet; out of scope of 0045 |

Parts of ticket 0068 may join them. They should arrive together, under one new label, so
that users see one change of their replacements and not three.

Nothing in the code can carry a second label today: `SCHEME` is a constant in
`pseudo.rs`, and neither the key file nor the config names a scheme.

## The decision

How the two labels live next to each other was an open point of the review baseline. The
options were:

| Option | Existing users | New users | Cost |
|---|---|---|---|
| A. The key file records its scheme. A file without a mark is `sagiri/v1`; a key created by a version that knows the new label is marked with it | keep every replacement until they create a new key or move on purpose | get the new behaviour | the key file format gains a mark; an older Sagiri must refuse a marked file instead of misreading it |
| B. A setting in the config file, default `sagiri/v1` | keep every replacement | get the old behaviour unless they read about the setting | the weaker behaviour stays the default |
| C. The new label replaces the old one in a new major version | lose consistency with their earlier pastes at the upgrade | get the new behaviour | one visible break; nothing to maintain twice |

Decided: **A, the scheme is recorded in the key file.** The scheme is a property of the
key, like the key bytes themselves, and nobody's replacements change without an act of
their own.

## Scope

### `crates/sagiri-core/src/key.rs`

- The key file may hold a second line, `scheme sagiri/v2`. A file without it is
  `sagiri/v1`. A file with an unknown scheme is refused with a message that names the
  file and the fact, and says that a newer Sagiri wrote it.
- A key that is created gets the newest scheme.
- `Key` carries its scheme; `Debug` shows the scheme and no key bytes.

### `crates/sagiri-core/src/pseudo.rs`, `rule.rs`

- `Pseudonymizer` takes the label from the key. Every HMAC input begins with the label of
  the key's scheme.
- `Context` tells a rule which scheme is in use, so that a rule can keep its `sagiri/v1`
  behaviour next to the new one.

### `crates/sagiri/` (all three binaries)

- A way to move an existing key to the newest scheme on purpose: a flag or subcommand
  that rewrites the mark, says in one line that every replacement changes from now on,
  and does nothing without being asked.

### Tests

- The golden vectors run under `sagiri/v1` as they are. A second set under `sagiri/v2`
  starts as a copy with recomputed outputs; the tickets that depend on this one add to
  it.

### Documents

- `README.md`: what the scheme is, that an old key keeps its replacements, and how to
  move.
- `tickets/README.md`, "How consistency works": the stability contract holds per scheme
  label.
- `guarantees.md`: G3 names both labels, and the row of this ticket is removed from
  "Decided, not yet in the code".

## Out of scope

- The three behaviour changes themselves (tickets 0052 and 0070, and a ticket yet to be
  written for query values).
- Profiles with several keys, and key rotation (backlog).

## Design notes

- **The label alone changes every replacement.** Under `sagiri/v2` all outputs differ
  from `sagiri/v1` even where the rules behave the same, because the label is part of
  every HMAC input. That is intended: two schemes must not be linkable.
- **An older Sagiri and a marked key file.** Today's loader accepts 64 hex digits and a
  line break. Whether it refuses a second line or ignores it decides whether an old
  binary silently produces `sagiri/v1` output with a `v2` key. The ticket starts by
  establishing what the released versions do, and the report says so. If they ignore the
  line, the mark has to be put where they fail (a different first line), and this ticket
  says which form was chosen.

## Acceptance criteria

- [ ] Every existing golden vector passes unchanged with a key file without a mark.
- [ ] `new_key_gets_the_newest_scheme` and `unmarked_key_is_v1` in `key.rs`.
- [ ] `unknown_scheme_is_refused`: the message names the file and no content of it.
- [ ] `schemes_are_not_linkable`: for one key and one input per kind, the outputs under
      the two labels differ.
- [ ] End-to-end: a key file of today, used before and after the explicit move, gives two
      different outputs for the same input, and the same output on every run in between.
- [ ] The report states what Sagiri 0.1.2 does with a marked key file.
- [ ] `scripts/check.sh` passes.
