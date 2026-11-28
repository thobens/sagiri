---
id: "0042"
title: Apply wildcard and network allow entries to hostnames and addresses only
status: todo
depends_on: ["0012"]
---

# 0042 — Apply wildcard and network allow entries to hostnames and addresses only

## Why

A wildcard entry in `allow` keeps every value that merely ends in the suffix, whatever its
kind: whole email addresses, and whole URLs with credentials.

`Allowlist::matches` (`config.rs`) tests a wildcard with `ends_with` on the whole string,
and the engine calls it for every candidate before the rule sees it (`engine.rs`,
`analyze_at`). So a candidate of any rule that ends in `.github.com` is kept as a whole.

Found by the security review at commit `5feb6b7` (finding 3, high; guarantees G4 and G5).
With `allow = ["*.github.com", "intranet.acme-corp.com"]`, the wildcard being the
README's own example:

```
kept     | jane-doe@users.noreply.github.com
kept     | https://deploy:hunter2@build.acme-corp.com/?token=abc123&upstream=api.github.com
kept     | postgres://admin:hunter2@10.20.30.40:5432/app?host=api.github.com
kept     | https://build.acme-corp.com/#raw.github.com
changed  | jane.doe@intranet.acme-corp.com
      -> | azub.ire@intranet.acme-corp.com
```

The README says: "In an email address an allowed domain is kept and the local part is
still replaced." That holds for an exact entry and not for a wildcard. Whoever controls
the end of a URL that the user logs (a `return=` parameter) can append an allowed name and
make the whole URL pass.

## Scope

### `crates/sagiri-core/src/config.rs`

- A wildcard entry covers a value only if the value is a hostname: labels of letters,
  digits, `-` and `_`, joined by dots, with an optional trailing dot. A value with `@`,
  `:`, `/`, `?`, `#` or `=` is never covered by a wildcard.
- A network entry covers a value only if the whole value parses as an IP address. That is
  already so; a test pins it.
- An exact entry is unchanged.
- The doc comment of `Allowlist::matches` says "every hostname that ends in `.d`" instead
  of "every value".

### `README.md`

- Configuration: one sentence that a wildcard and a network cover hostnames and addresses,
  also as the host of a URL and the domain of an email address, and that the other parts
  of the URL and the local part are still replaced.

## Out of scope

- Allow entries for whole URLs or for email addresses.
- A warning for `0.0.0.0/0` or `::/0`.

## Design notes

- **The host of a URL and the domain of an email address still honour a wildcard.** The
  rules ask `Context::is_allowed` for that part alone, and that part is a hostname.
- **Golden vectors are not affected**: they run without an allowlist.

## Acceptance criteria

Unit tests in `config.rs`, in the table of `Allowlist::matches`:

- [ ] `wildcard_covers_hostnames_only`: with `*.github.com`, `api.github.com` and
      `API.GitHub.com.` match; `jane@users.noreply.github.com`,
      `https://a.test/?x=api.github.com`, `https://a.test/#raw.github.com` and
      `x=api.github.com` do not.
- [ ] `network_covers_addresses_only`: with `10.20.0.0/16`, `10.20.3.4` matches and
      `http://10.20.3.4/` does not.

Tests in `crates/sagiri-core/tests/config_engine.rs`:

- [ ] `wildcard_keeps_domain_and_replaces_local_part`: with `*.github.com`, the output
      for `jane-doe@users.noreply.github.com` ends in `@users.noreply.github.com` and
      does not start with `jane-doe`.
- [ ] `wildcard_does_not_keep_a_url_by_its_tail`: with `*.github.com`, the output for
      `https://deploy:hunter2@build.acme-corp.com/?token=abc123&upstream=api.github.com`
      contains neither `hunter2` nor `build.acme-corp.com` nor `abc123`, and still
      contains `api.github.com`.
- [ ] `allowlist_keeps_values` passes unchanged.

And:

- [ ] `scripts/check.sh` passes.
