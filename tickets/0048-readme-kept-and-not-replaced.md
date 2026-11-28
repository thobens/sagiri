---
id: "0048"
title: State in the README what each kind keeps and what is not replaced
status: todo
depends_on: []
---

# 0048 — State in the README what each kind keeps and what is not replaced

## Why

A user decides what to paste by the README and never sees a ticket. The README says that
values get "a realistic-looking fake value" and names one limit, for hostnames under a
top-level domain that is also a file extension. Everything else that the output keeps, and
every other class of values that is not replaced on purpose, is written only in the
tickets and in the baseline of the security review.

Found by the security review at commit `5feb6b7` (finding 9, high; guarantee G5, and the
open point "The README does not state the leakage budget"). The decision after the review:
the README states the leakage budget. Each line below is intended behaviour, pinned by a
test or a ticket, and unknown to a user:

```
changed  | 192.168.17.23   db01 db01.internal
      -> | 192.168.65.187   db01 si71.internal
kept     | payments.default.svc
kept     | db01.prod
kept     | jane.doe@db01
kept     | acme-corp.info
kept     | acme-corp.pl
kept     | api.acme-corp.dev:443
kept     | phone: 0049 30 23125 123
kept     | (415) 555-0132
changed  | +41 79 123 45 67 4111 1111 1111 1111
      -> | +41 83 675 22 05 3126 1111 1111 1111
kept     | 4111 1111 1111 1111 123
kept     | 2200000000000004
kept     | Falcons                                  (term `Falcon`)
kept     | ProjectFalcon                            (term `Falcon`)
changed  | https://build.acme-corp.com/callback#access_token=abc123def456&token_type=bearer
      -> | https://ovone.fase-efup.com/callback#access_token=abc123def456&token_type=bearer
changed  | https://build.acme-corp.com/reset/abc123def456
      -> | https://ovone.fase-efup.com/reset/abc123def456
changed  | www.acme-corp.com/x?token=abc123
      -> | kin.fase-efup.com/x?token=abc123
```

## Scope

### `README.md`

A new section "What is replaced, and what is not", after "Usage". It replaces the
paragraph "Known limitation". Plain words, one short table and lists; no reference to
tickets.

1. **What each kind keeps.** A table with the rows of the leakage budget in
   `.claude/skills/sagiri-security-review/references/guarantees.md`, reduced to what a
   user needs: kind, what stays visible, an example. It includes: the IPv4 block; the
   suffix, the number of labels and the shape of a hostname; scheme, port, path, fragment
   and query keys of a URL; the brand prefix of a card; the country of an IBAN and of a
   phone number; the shape of a term.
2. **What the output always shows.** Equal values get equal replacements, so a reader
   sees which values repeat. Whoever can get text of their choice obfuscated with the
   same key can test a guess. For small spaces (an address in `192.168/16`, a short host
   label, a known list of names) that finds the original. With the key file, the same
   works without the user's help.
3. **What is not replaced**, each with one example:
   - a host name without a dot (`db01`), and a name whose last label is neither a public
     suffix nor one of `local`, `internal`, `lan`, `corp`, `intranet`, `localdomain`,
     `home.arpa`; the advice is an entry in `terms`;
   - a bare name under one of the ambiguous top-level domains, with the complete list;
   - the path and the fragment of a URL, and a query part without `=`; a name without
     `scheme://` gets no query treatment;
   - phone numbers without `+` and a country code;
   - card numbers of other brands than the ones listed, and a spaced card number directly
     next to another group of digits;
   - digits that follow a phone number within its length are taken as part of it;
   - forms of a term other than the configured one: plural, compound, another separator;
     a term inside a kept part of a URL;
   - an address written after `_` or directly after a letter;
   - text in a script that writes no spaces, and internationalised names;
   - kinds that Sagiri does not know: MAC addresses, secrets and tokens outside a URL,
     person names, UUIDs, national identifiers.
4. **Settings that surprise.** `hostname = false` does not keep the host of a URL or the
   domain of an email address. In the interactive UI a kind that was switched off stays
   off for the following pastes until it is switched on again.

### `README.md`, first paragraph

- "phone numbers" becomes "phone numbers in international format".

### `.claude/skills/sagiri-security-review/references/guarantees.md`

- Accepted limits: the rows that name `README.md` are updated to the new section. The
  row of this ticket is removed from "Decided, not yet in the code".

## Out of scope

- Changing any behaviour. Tickets 0044 to 0047, 0049 and 0053 to 0055 change detection;
  where one of them is merged first, its limit is left out here.
- A separate threat-model document.

## Design notes

- **The list of ambiguous top-level domains is generated from the code once and pasted.**
  A test keeps the two in step (see below), so that the list cannot drift.
- **Examples are fictional**: documentation ranges, `acme-corp.com`, published test
  numbers.
- The section is long by nature. It is the one place a user reads before pasting
  something sensitive, so completeness wins over brevity.

## Acceptance criteria

- [ ] `README.md` has the section with the four parts above, and the paragraph "Known
      limitation" is gone.
- [ ] Every example in part 3 is a line that `probe.sh` of the security review skill
      reports as `kept`, or as `changed` with the named part unchanged. The report lists
      the probe output.
- [ ] `readme_lists_every_ambiguous_tld`, a test in `crates/sagiri-core/tests/`: every
      entry of `AMBIGUOUS_TLDS` appears in `README.md` as `.entry`. The list is exposed
      for the test without widening the public API (a `#[doc(hidden)]` accessor or a
      test inside the crate that reads the file).
- [ ] `guarantees.md` is updated as described.
- [ ] `scripts/check.sh` passes.
