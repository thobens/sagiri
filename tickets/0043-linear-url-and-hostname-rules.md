---
id: "0043"
title: Make the URL and hostname rules linear in the length of the input
status: todo
depends_on: ["0006"]
---

# 0043 — Make the URL and hostname rules linear in the length of the input

## Why

Four code paths take time that grows with the square of the input length. In session mode
the original is on the clipboard while `Engine::obfuscate` runs (`session/core.rs`), every
later copy waits behind it, and nothing tells the user.

Found by the security review at commit `5feb6b7` (finding 4, high; guarantee G6), measured
with a release build and the test key:

| Input | Where | 80 kB | 160 kB | 1 MB |
|---|---|---|---|---|
| `https://a.test/` followed by `)` × n | `url.rs`, `trimmed_len`: counts all brackets of the URL again for every trimmed character | 2.9 s | 11.8 s | 480 s |
| `http://localhost/?q=` followed by `a%41` × n | `url.rs`, `mimic_keeping_escapes`: copies and hashes the whole value for every piece between escapes; the same for userinfo | 0.8 s | 3.5 s | 161 s |
| `http://` + `a.` × n + `com/` | `hostname.rs`, `pseudonymize`: hashes the rest of the name for every label; a URL host has no length limit | 0.8 s | – | 137 s |
| `acme-corp.com` followed by `.log` × n | `hostname.rs`, `detect`: lower-cases the whole chain for every stripped extension, before the length check | – | – | 4.2 s |

For comparison: 1 MB of ordinary text with 26,000 addresses takes 0.07 s. On a private
Xvfb display, a paste one second into a 4.5 s obfuscation returned the original text.

## Scope

### `crates/sagiri-core/src/rules/url.rs`

- `trimmed_len` counts each kind of bracket once and updates the counts while it trims.
- `mimic_keeping_escapes` hashes the value once and derives the seed of each piece from
  that, **with the same result as today** for every input. If that is not possible with
  the public API of `Pseudonymizer`, the report says so and the ticket stops there.
- A URL whose host is longer than 253 bytes is not mapped label by label. Such a host is
  replaced by one `mimic` over the whole host, seeded by the lower-cased host.

### `crates/sagiri-core/src/rules/hostname.rs`

- `detect` checks the length of a chain (253) and of its labels before it lower-cases
  anything, and lower-cases a chain once.

Nothing else changes: what is detected, and every replacement of a value that was
replaced before, except for URL hosts longer than 253 bytes.

## Out of scope

- A limit on the size of a text or on the time of an obfuscation in session mode. Even
  linear code needs seconds for a very large selection; a limit needs a decision on what
  happens above it.
- Moving `obfuscate` off the session thread.

## Design notes

- **Golden vectors must stay unchanged.** The seed of a piece is the value followed by
  the piece index; any faster route has to produce the same bytes.
- **Hosts longer than 253 bytes are not hostnames.** DNS does not allow them, so no
  existing replacement of a real host changes.
- **No timing in unit tests.** A quadratic path at the sizes below takes minutes in a
  debug build and a linear one well under a second, so a generous bound separates them
  without being flaky.

## Acceptance criteria

Test in `crates/sagiri-core/tests/`, new file `cost.rs`:

- [ ] `worst_case_inputs_finish`: for each of the four inputs above at 400 kB,
      `Engine::obfuscate` with the default rules returns within 10 s in a debug build.
- [ ] `long_url_host_is_replaced`: a URL whose host has 300 labels comes out with a
      different host, and the output has no line break.

And:

- [ ] Every golden vector passes unchanged, including `url_escape_vector`.
- [ ] `url.rs::trailing_punctuation` and `hostname.rs::must_match` pass unchanged.
- [ ] `scripts/check.sh` passes.
- [ ] The report gives the four timings at 1 MB with a release build.
