---
id: "0046"
title: Detect IP addresses in the formats of common tools
status: todo
depends_on: ["0004"]
---

# 0046 — Detect IP addresses in the formats of common tools

## Why

The IP rules reject a candidate by its neighbours, to protect version numbers, object
identifiers and times. Several common tools print an address in a way that falls under
these rejections, and the address stays.

Found by the security review at commit `5feb6b7` (finding 7, high; guarantee G5):

```
kept     | IP 192.0.2.10.443 > 198.51.100.7.51514: Flags [S], seq 1, win 64240
kept     | IP6 2001:db8:42::17.443 > 2001:db8:42::99.51234: Flags [S]
kept     | tcp4       0      0 10.20.30.40.22         *.*    LISTEN
kept     | 64 bytes from 2001:db8:42::17: icmp_seq=1 ttl=57 time=11.3 ms
kept     | X509v3 Subject Alternative Name: IP Address:2001:DB8:42:0:0:0:0:17
changed  | "stdout":"10.20.30.40 web01\n10.20.30.41 web02\n"
      -> | "stdout":"10.2.29.47 web01\n10.20.30.41 web02\n"
kept     | mysql -h10.20.30.40 -uroot
```

| Format | Tool | Why it is rejected today |
|---|---|---|
| `address.port` | tcpdump, BSD `netstat` | IPv4: a `.` and a digit follow. IPv6: the run includes `.port` and does not parse |
| `address:` | `ping` over IPv6, error messages | the run includes the trailing `:` and does not parse |
| `label:address` | `openssl x509 -text` | the run starts with the `:` of the label |
| `\n` before an address | JSON logs | the `n` of the escape is a letter before the address |
| `-h` before an address | `mysql`, `psql` | a letter before the address |

## Scope

### `crates/sagiri-core/src/rules/ip.rs`

- **IPv4 with a port tail.** A candidate followed by `.` and one to five digits is
  reported when the tail is followed by a character that is not alphanumeric and not `.`,
  and the number is at most 65535. Only the four octets are in the range; the tail is
  kept. `1.2.3.4.5.6` stays rejected.
- **IPv6 with a trailing colon.** A run that does not parse is tried again without one
  trailing `:`.
- **IPv6 with a port tail.** A run that does not parse is tried again without a final
  `.` and one to five digits.
- **IPv6 after a label.** A run that starts with a single `:` directly after a letter is
  tried again without that `:`. A run that starts with `::` is unchanged.
- **Escapes.** The two characters `\n`, `\t` and `\r` directly before an address are a
  boundary for both rules.
- **A single-letter option.** `-` and one ASCII letter directly before an IPv4 address,
  with a non-alphanumeric character or the start of the text before the `-`, is a
  boundary.

## Out of scope

- `HOST_10.20.30.40` and `backup_10.20.30.40.tar.gz`: an underscore before an address is
  also how identifiers are written. Ticket 0048 states it in the README.
- An address inside a hostname (ticket 0070).
- IPv6 zone ids, and addresses written as one decimal or hexadecimal number.

## Design notes

- **False positives.** A dotted version with five parts (`1.2.3.4.5`) now matches the
  port form when its last part is at most 65535. The rule keeps rejecting it when a
  further `.` and digit follow, and the first four parts must be an address that is
  replaced at all. The report lists which rows of `rejection_table` changed and why.
- **Golden vectors are not affected**: detection only.
- If one of the six cases mangles a row of `rejection_table` that has no plausible
  reading as an address, that case is left out and the report says so.

## Acceptance criteria

Unit tests in `ip.rs`:

- [ ] `tool_formats_are_detected`: a table with the seven lines above; in each output no
      original address is left, and ports, labels and escapes are unchanged.
- [ ] `address_with_port_tail_maps_like_the_bare_address`: the address in
      `192.0.2.10.443` gets the replacement of `192.0.2.10`.
- [ ] `rejection_table` still rejects `1.2.3.4.5.6`, `v1.2.3.4`, `_10.0.0.1` and a time
      such as `12:30:45`.

And:

- [ ] `probe.sh --corpus --kept` of the security review skill no longer lists the
      tcpdump, `ping`, `openssl` and JSON lines.
- [ ] Every golden vector passes unchanged.
- [ ] `scripts/check.sh` passes.
