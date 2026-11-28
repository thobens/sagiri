---
id: "0044"
title: End a URL's host at characters that cannot be part of it
status: todo
depends_on: ["0006"]
---

# 0044 — End a URL's host at characters that cannot be part of it

## Why

A URL candidate runs to the next whitespace (`url.rs`, `URL_CANDIDATE`), and its authority
is everything up to the first `/`, `?` or `#`. In data without spaces around a separator,
the URL swallows the separator and the start of the next field. The other rule's candidate
then starts inside the URL and the engine drops it. The value stays in the clear.

Found by the security review at commit `5feb6b7` (finding 5, high; guarantees G5 and G6):

```
changed  | Acme AG,https://www.acme-corp.com,+41 44 668 18 00,info@acme-corp.com
      -> | Acme AG,https://ipu.omis-dati.com,+41 44 668 18 00,opib@fase-efup.com
changed  | https://www.acme-corp.com,4111111111111111
      -> | https://atu.ibaz-gegu.com,4111111111111111
changed  | https://www.acme-corp.com;DE89370400440532013000
      -> | https://but.ofil-liso.com;DE89370400440532013000
changed  | https://www.acme-corp.com,10.20.30.40
      -> | https://ese.duza-avak.odo,43.02.68.40
```

With `--only phone` or `--only payment_card` the same values are replaced, so the URL
shadows them. The host is also mapped inconsistently: the same host alone gives
`https://kin.fase-efup.com`. The format is an unquoted CSV or a `;`-separated export with
a URL column.

## Scope

### `crates/sagiri-core/src/rules/url.rs`

- In `detect`, a candidate whose authority contains `,`, `;` or `|` ends before the first
  of them. The authority is the part between `://` and the first `/`, `?` or `#`; userinfo
  before the last `@` is exempt, because a password may hold these characters.
- A candidate that is left with an empty host after that is not reported.
- Path, query and fragment are unchanged: `,` and `;` are legal and common there.

## Out of scope

- A `,` or `;` after the path (`https://www.acme-corp.com/x,4111 1111 1111 1111`). It
  cannot be told from a path that contains a comma.
- Changing how the engine resolves overlaps.

## Design notes

- **Golden vectors are not affected**: no vector has these characters in the authority.
- **Hosts never contain `,`, `;` or `|`**, so no real URL gets shorter.
- A value after a path that the URL swallows remains a limit. Ticket 0048 states it in
  the README.

## Acceptance criteria

Unit tests in `url.rs`:

- [ ] `authority_ends_at_field_separator`: for each of `,`, `;` and `|`, the range
      reported for `https://www.acme-corp.com<sep>4111111111111111` ends before the
      separator.
- [ ] `separator_in_password_is_kept_in_the_url`:
      `https://deploy:a,b;c@build.acme-corp.com/x` is reported as a whole.

Test in `crates/sagiri-core/tests/golden_hostname_url.rs` or a new file next to it:

- [ ] `values_after_a_url_field_are_replaced`: the output for
      `Acme AG,https://www.acme-corp.com,+41 44 668 18 00,info@acme-corp.com` contains
      neither `+41 44 668 18 00` nor `www.acme-corp.com`, and the host of the URL equals
      the host in the output for `https://www.acme-corp.com`.
- [ ] The same for the card number and for the IBAN line above.

And:

- [ ] Every golden vector and `url.rs::trailing_punctuation` pass unchanged.
- [ ] `scripts/check.sh` passes.
