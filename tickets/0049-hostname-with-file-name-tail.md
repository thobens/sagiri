---
id: "0049"
title: Detect a hostname or email address that is followed by a file-name tail
status: done
depends_on: ["0006", "0007"]
---

# 0049 — Detect a hostname or email address that is followed by a file-name tail

## Why

A hostname inside a file name is found only when the labels after it are in a fixed list
of extensions (`hostname.rs`, `FILE_EXTENSIONS`). A tail that starts with `-`, a numeric
extension or an extension outside the list becomes part of the last label, the name has no
known suffix any more, and it is not reported. The email rule rejects an address that is
followed by `-`, `_` or `.` and a letter.

Found by the security review at commit `5feb6b7` (finding 10, high; guarantee G5):

```
kept     | /etc/letsencrypt/live/build.acme-corp.com-0001/fullchain.pem
kept     | /var/log/nginx/build.acme-corp.com-access.log
kept     | /var/log/nginx/build.acme-corp.com.access.log
kept     | build.acme-corp.com.log.1
kept     | build.acme-corp.com.csv
kept     | jane.doe@acme-corp.com.csv
kept     | jane.doe@acme-corp.com-old
```

`certbot` creates the first path itself, and web servers name their log files after the
virtual host. The existing shortening protects names such as `settings.local.json`.

## Scope

### `crates/sagiri-core/src/rules/hostname.rs`

- The shortening loop in `detect` may also drop, at most once per chain, a trailing label
  that is not in `FILE_EXTENSIONS` and is no suffix of any kind (not in the public suffix
  list, not an internal suffix): `access` in `build.acme-corp.com.access.log`, `csv` in
  `build.acme-corp.com.csv`.
- A numeric label (`.1`, `.2024`) may always be dropped.
- As today, a shortened chain is accepted only with a **public** suffix.
- A chain whose last label contains `-` is tried again with the label cut at its first
  `-`, when what is left of the cut is a public suffix label (`com-0001`, `com-access`).
  The reported range ends before the `-`.

### `crates/sagiri-core/src/rules/email.rs`

- The same shortening for the domain of an address: `jane.doe@acme-corp.com.csv` and
  `jane.doe@acme-corp.com-old` report the address without the tail.

## Out of scope

- Internal suffixes (`.local`, `.corp`) in a shortened chain: `settings.local.json` must
  stay untouched.
- A hostname before `_` (`build.acme-corp.com_old`).

## Design notes

- **False positives are the risk.** `Makefile.am.in`, `jquery.min.js`, `README.md.bak`,
  `archive.tar.gz.1` and `config.local.yaml.orig` must stay untouched. The ambiguous
  top-level domains already exclude most file names; the test below pins a list. If the
  rule for a single unknown word cannot be made safe, that part is left out and the
  report says so.
- **Golden vectors are not affected**: detection only, and the reported name is mapped as
  the bare name.

## Acceptance criteria

Unit tests in `hostname.rs`:

- [ ] `file_name_tails_are_cut`: for each of the first five lines above, the reported
      range is exactly `build.acme-corp.com`.
- [ ] `file_names_stay_untouched`: nothing is reported for `Makefile.am.in`,
      `jquery.min.js`, `README.md.bak`, `archive.tar.gz.1`, `config.local.yaml.orig`,
      `settings.local.json`, `main.rs.orig` and `notes.txt.1`.
- [ ] `must_match` passes unchanged.

Unit test in `email.rs`:

- [ ] `address_before_a_file_tail_is_detected`: the two address lines above report
      `jane.doe@acme-corp.com`.

And:

- [ ] The host in `/etc/letsencrypt/live/build.acme-corp.com-0001/fullchain.pem` gets the
      replacement of the bare `build.acme-corp.com`.
- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
