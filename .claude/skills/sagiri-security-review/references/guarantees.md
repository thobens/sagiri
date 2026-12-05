# Security guarantees of Sagiri

This file is the baseline of a security review. It says what Sagiri promises, against whom,
and what it knowingly gives away. A review compares the code with this file.

- The code decides what happens. This file decides what is acceptable.
- A difference between the two is a finding in either direction: code that gives away more
  than this file allows, or this file promising something the code does not do.
- A limit that is accepted here but that the user-facing `README.md` does not state is a
  documentation finding. Users can only work around limits they know.

The tables were derived from the code at commit `43cb29b` (version 0.1.2). Verify every row
that the reviewed scope touches; do not trust the table over the code.

The full review at commit `5feb6b7` led to decisions that the code does not implement yet.
They are listed under [Decided, not yet in the code](#decided-not-yet-in-the-code), each
with its ticket.

## Contents

- [What has to be protected](#what-has-to-be-protected)
- [Adversaries](#adversaries)
- [Guarantees](#guarantees)
- [Leakage budget](#leakage-budget)
- [Accepted limits](#accepted-limits)
- [Decided, not yet in the code](#decided-not-yet-in-the-code)
- [Open points](#open-points)
- [Constraints on fixes](#constraints-on-fixes)

## What has to be protected

| Asset | Where it lives |
|---|---|
| Pasted text and every original value in it | process memory; the source the user chose (stdin, a selection); in the TUI, the screen |
| The secret key | the key file (mode 0600), process memory |
| `terms` and `allow` entries | the config file, process memory. Terms are sensitive by definition: they are the names the user wants hidden |
| The mapping original → replacement | nowhere. It is recomputed from the key every time and never stored |

## Adversaries

Name the adversary in every finding. A finding without one is usually not a finding.

| Id | Who | What they have |
|---|---|---|
| A1 | Reader of obfuscated output: the recipient of a paste, a chat service, a public issue tracker | Any amount of obfuscated text made with the same key, over a long time |
| A2 | A1 who also knows some originals | Pairs of original and replacement, for example a public hostname they recognise from context |
| A3 | A1 who can choose text | Can get text of their choice obfuscated under the victim's key and see the result: a document the victim obfuscates and sends back, a web page the victim copies from during a session |
| A4 | Author of the input | Writes the text that Sagiri processes: a log line from a system they influence, a crafted web page. Wants Sagiri to crash, hang, skip a value, or emit terminal control sequences |
| A5 | Another user on the same machine (different uid) | File system, `/proc/<pid>/cmdline`, world-readable directories, sockets in shared places |
| A6 | Reader of diagnostics | stderr output, the systemd journal, a bug report with a panic message, a CI log, a core dump, shell history |
| A7 | Supply chain | A dependency, a GitHub action, a release archive, an automatic update |
| A8 | Key thief | A copy of the key file |

Out of scope, and documented as such in `README.md` and `tickets/README.md`:

- Software running as the same user, and root. It can read the key file, the memory and
  the clipboard directly.
- Other clients of the same X display. X11 gives every client access to all selections.
- Physical access.

A finding that needs an out-of-scope adversary is at most a hardening note.

## Guarantees

### G1. Content stays where the user put it

Pasted text, original values, and `terms` and `allow` entries leave a Sagiri process only

- as obfuscated text on the destination the user chose (stdout, a selection),
- on the screen of the TUI, in the terminal the user started it in,
- through the pipe from `sagiri-cli` to its holder process, which carries the obfuscated
  text only.

They never appear in: stderr, the journal, a desktop notification, a tray tooltip, the
tray menu, a process argument, an environment variable, a file, the control socket, an
error message, a panic message, `Debug` output, or a network connection. Error messages
name files, keys and positions, never content.

Adversaries: A5, A6.

### G2. The key stays in the key file and in memory

- The key file is created with mode 0600, its missing parent directories with 0700, from
  the operating system's random source. A key file that group or others can access is
  refused.
- Key bytes are never printed, logged, passed as an argument or environment variable,
  written anywhere else, or reachable through a public API or `Debug`.
- Copies of the key in memory are zeroized when dropped.
- The key is used only as an HMAC key.

Adversaries: A5, A6, A8 (stealing the key must not be easier than reading a 0600 file).

### G3. No replacement can be inverted without the key

Every part of a replacement that is not kept on purpose (see the leakage budget) is a
function of `HMAC-SHA256(key, label 0 domain 0 input)` and of nothing else, where `label`
is the scheme label of the key, `sagiri/v1` or `sagiri/v2`. Without the key, a replacement
is as good as random within its shape.

The scheme label belongs to the key: the key file records it in a second line
`scheme sagiri/v2`, and a file without that line is `sagiri/v1`. A new key gets the newest
label. A key never changes its label unless the user asks for it (`--upgrade-scheme`,
`sagiri-session upgrade-scheme`), and two labels give unlinkable replacements for the same
key and input. A file with a label this version does not know is refused, and so is a
marked file by Sagiri 0.1, so that no binary reads a key under the wrong label.

- Each use of the key has its own domain label, and one label is used with one primitive
  (`stream`, `permute`, `mimic`) and one encoding of its input.
- Bijections (`permute`, `permute_within`) stay bijections on exactly the intended set.
- Sampling is unbiased (`below` uses rejection sampling).
- No randomness comes from anywhere but `Pseudonymizer`. The `rand` crate is not used in
  `sagiri-core`.

Adversaries: A1, A2.

### G4. The output reveals only what the leakage budget lists

About an original value, the obfuscated text reveals its kind, the parts kept on purpose,
its shape where the budget says so, and whether it equals another value. The
[leakage budget](#leakage-budget) lists all of it per kind. Anything beyond that list is a
finding.

Adversaries: A1, A2, A3.

### G5. A value of a supported kind is replaced

A value of a kind that the README says Sagiri replaces is found and replaced wherever it
appears in a realistic text, unless the README names the exception. Realistic means: in
the output of a common tool, in a common file format, or in ordinary writing. A miss puts an
original into the output: it is the most direct leak there is, and the user believes it
is gone. The recipient can often tell a survivor from a replacement: pseudo-text made by
`mimic` uses 19 letters and alternates consonants and vowels.

This guarantee cannot be absolute. Its testable form: there is no class of misses that is
both realistic and missing from the README. Whether a rejection was deliberate does not
matter for the guarantee; a deliberate one that the README does not state still breaks it.

Adversaries: A1 (benefits from every miss), A4 (provokes misses).

### G6. Failures do not deliver the original

- An error produces no output on stdout and does not set a selection.
- In session mode, a text that cannot be replaced is not left on the selection: the
  selection is cleared and the user is told. If clearing fails too, the user is told that
  the original is still there.
- A text read that fails or times out counts as "cannot be replaced". Only a selection
  whose owner offers no text target, and a selection without an owner (an empty
  clipboard, which holds nothing to leave), are left alone. One exception: where it cannot be told
  whether the selection has an owner (the X connection, an atom lookup or the owner
  request fails, or `WAYLAND_DISPLAY` is set), a text read that finds no text counts as
  "no text" and the selection is left alone.
- A selection that another program owns is never taken for Sagiri's own output, whatever
  its text is. Otherwise the rich formats of that program survive. One exception bounds
  the rewrites: a text equal to one of the last four outputs of the session to that
  selection, text without a finding included, is written again unchanged (not obfuscated a
  second time, so it does not drift into the replacement of the replacement). Each such
  offer has its rich data read (every target but the plain-text and meta targets, within
  one second in all) and hashed with a per-process key; the hash stays in memory, and so
  does a keyed hash of the last text read from each selection, which can be an original.
  Two counts per output bound the rewrites; both start again for all outputs with any
  text other than the last one read from that selection (files and other content without
  text do not reset them):
  - with rich data that hashes the same as the last offer of that output, at most three
    rewrites in a row (`MAX_TAKEOVERS` in `session/core.rs`), four writes in all;
  - with any rich data, also data that differs every time or cannot be read (no answer
    within the second, more than 64 targets, a target over 1 MiB or `INCR`), at most 16
    rewrites in a row (`HARD_TAKEOVERS`), 17 writes in all.

  After either bound the output counts as Sagiri's own, whoever offers it, and the other
  owner's offer stays, with its rich formats, which can carry content that is not in the
  text (the target of a link). Always cleaned: a text that is not one of the outputs, and
  an output offered back with other or unreadable rich data until the 16th rewrite in a
  row. What keeps rich formats is an owner that offers the same output with identical rich
  data more than three times in a row, or with any rich data more than 16 times in a row:
  a program that re-owns the selection after every change of owner and adds rich formats
  of its own, or a person who copies the same link a fifth time in a row, or links with
  the same label an 18th time in a row. One that re-offers what it read from Sagiri offers
  plain text only. The bounds are per selection.
- A panic, a hang or a crash on crafted input must not turn into "the original was
  delivered and nobody noticed". In session mode an unreplaced clipboard is exactly that.
- No code path silently returns the original for a value that was detected. Each
  intentional pass-through is listed in the leakage budget.

Adversaries: A4.

### G7. Local only

No Sagiri process opens a network connection or resolves a name, with one exception:
arboard's clipboard connection follows `DISPLAY` and can use TCP (see below). The one
connection besides the control socket is the X display. Sagiri's own X connections use its
Unix socket: `sagiri-session run` accepts
only a `DISPLAY` of the form `:N`, `:N.S`, `unix:N` or `unix:N.S`, refuses one with a host
part (such as `localhost:10.0` of `ssh -X`), and opens its own connections (watcher, tray,
`TARGETS` query, rich-data query) as `unix/:N`, which `x11rb` resolves to the Unix socket
without the TCP fallback of `:N`. The `TARGETS` query of `sagiri-cli` does the same and gives
`Offer::Unknown` for any other `DISPLAY`. The clipboard itself is read and written through
arboard, which connects with `DISPLAY` as set (`RustConnection::connect(None)`), in
`sagiri`, `sagiri-cli` and in session mode alike; the README says so. A host form there
means TCP. In session mode `DISPLAY` is local, but arboard keeps the TCP fallback of `:N`
to `localhost:6000+N`: if the socket cannot be reached at the moment arboard connects,
the connection that carries the clipboard text goes to whoever listens on that port. The
window is small (the watcher has just connected over the socket, and `/tmp/.X11-unix` is
root-owned and sticky), and closing it needs a display given to arboard without changing
the environment. Under the systemd user unit, `RestrictAddressFamilies=AF_UNIX` refuses
every socket but a Unix one to the session process and its children, so there the TCP
fallback fails instead of connecting; a session process started otherwise has no such
limit. The only child processes
are `sagiri-cli --hold <selection>` (text through a pipe) and `notify-send` with fixed
arguments. The control socket carries one of five command words, and the answer is
`active`, `inactive` or `error` with a fixed reason. The socket is bound only in a
directory that belongs to the user and that group and others cannot enter (a missing one
is created with mode 0700); the directories above it are not checked. The client prints
a reason only if it is one of the fixed ones, and reports any other reply as invalid.

Adversaries: A5, A7.

### G8. What is built is what was reviewed

- No `unsafe` in the workspace (`unsafe_code = "forbid"`), and no dependency feature that
  re-enables it (`x11rb`'s `allow-unsafe-code`).
- Release binaries are built from the tagged commit with the workspace version set from
  the tag (`scripts/set-version.sh`, which changes only the version in `Cargo.toml` and
  the two workspace entries of `Cargo.lock`), with `cargo auditable`, audited against
  RustSec, and published with a build provenance attestation from pinned actions.
- The PKGBUILD of a release is rendered by the release workflow from
  `packaging/arch/PKGBUILD` of the tagged commit and the checksums of the archives of the
  same run, attested like the archives, and an asset of the immutable release. It pins
  the archives that `makepkg` downloads. Before the publication the package is built from
  it and the x86_64 archive of the run with `makepkg` (`scripts/pkgbuild-check.sh`, job
  `pkgbuild-check`): the pinned checksum, `check()` and `package()` pass, and the
  binaries of the package are those of the archive. The aarch64 line is only compared
  with `SHA256SUMS`.
- Besides the actions, the Rust toolchain and the crates from crates.io (the workspace
  dependencies, `cargo-audit` and `cargo-auditable`), the one piece of code from outside
  that the release workflow runs is the container image `archlinux:base-devel` of
  `pkgbuild-check`, pinned by digest and updated by a person (Renovate does not cover
  it). Its job has `contents: read` and no token in the container; the container runs as
  a user that is not root, without network, with no variable of the job, and with only
  the script and the directory of the PKGBUILD and the archive mounted, read-only. Both
  files are about to be public. Its only result is the status of the job, which gates
  `publish`; nothing it builds is kept. The worst a bad image can do is pass a PKGBUILD
  that does not build.
- An automatic dependency update cannot change a replacement: the golden vectors fail
  first.
- An automatic dependency update that changes what is *detected* is caught by a test, or
  it is merged by a person.
- Sagiri follows the public suffix list. An update of `psl` can change both: whether a
  bare name is detected, and where the kept suffix of a hostname begins. The golden
  vectors cover only a handful of suffixes, so such an update is merged by a person. A
  hostname under a suffix whose status in the list changed may get a different
  replacement for the same key. That is the one exception to "the same key gives the same
  replacements in every version".
- The toolchain is pinned in `rust-toolchain.toml` and updated by Renovate. A Rust
  release with a new Unicode version can change the `char` classes the rules use at
  every boundary, and with that what is detected. The test `unicode_version_is_recorded`
  fails on such an update, so a person merges it.
- `scripts/check-deps.sh`, part of `scripts/check.sh`, fails when `x11rb` has
  `allow-unsafe-code`, when `x11rb` or `signal-hook` appears twice, when `rand` is a
  normal dependency of `sagiri-core`, or when `sagiri` depends, as a normal or a build
  dependency, on a crate of its HTTP, TLS, DNS and async deny list. The deny list is not
  a proof of "no connection".

Adversary: A7.

## Leakage budget

What the output gives away by design. "Shape" means: the number of characters, which
positions hold letters, digits or other characters, the case of each letter, and every
character that is neither a letter nor a digit (it is copied as it is). Shape is kept
where a row says so. IP addresses do not keep it: the output is written in canonical form.

| Kind | Kept in the clear | Replaced | Input of the derivation |
|---|---|---|---|
| IPv4 | The block: `10/8`, `172.16/12`, `192.168/16`, `169.254/16`, `100.64/10`, or public. Not replaced at all: `0/8`, `127/8`, and `224.0.0.0` and above. A bijection has fixed points: about one address per block and key maps to itself and stays. Under `sagiri/v2`, the part of an address before a term that starts inside it and ends after it is mimicked (see the Term row) and keeps its shape: the number of digits of each part and the separators (`192.0.2.10 Falcon` with the term `10 Falcon` gives `693.8.2.25 Goloto`), not the block | The rest of the address, by a bijection inside the block. The spelling is not kept | In a private block: the host bits, under a label per block. Public: the whole address. Leading zeros do not matter |
| IPv6 | `::`, `::1` and `ff00::/8` are not replaced. Link-local keeps the first 64 bits, unique-local the first byte, global unicast (`2000::/3`) the first 3 bits, everything else the first 16 bits. An IPv4-mapped address follows the IPv4 row. Under `sagiri/v2`, the part of an address before a term that starts inside it and ends after it is mimicked (see the Term row) and keeps its shape, not the leading bits: the number of characters of each group, which positions hold a digit and which a letter (`a`-`f`), the case, every `:` and so where `::` is (`2001:db8:abcd::1 Falcon` with the term `1 Falcon` gives `9859:nu7:noro::5 Bemuli`). The letters of the output can be any letter, so the part is not a valid IPv6 address | The remaining bits, from a stream | All 16 bytes. The output is written in canonical form, so the original spelling is lost |
| Hostname | The public or internal suffix (`com`, `co.uk`, `corp`, `internal`, `lan`, `local`, `home.arpa`, ...); the number of labels; the shape of every label, except that a label starting with `xn--` loses that prefix and only the rest keeps its shape. A name that is only a suffix (`co.uk`) is kept. A bare name under one of the ambiguous top-level domains of `README.md` is not detected; under `sagiri/v2` it is when its suffix comes from a wildcard entry with at least two labels after the `*` and the label that the `*` matches holds a `-` or a digit (`ec2-198-51-100-7.run.app` under `*.run.app`), and it then keeps what any name under such an entry keeps; with neither in that label (`myapp.run.app`, `www.myapp.run.app`, `this.steps.build.run`) it can be code and stays as written. Code whose label there holds a `-` or a digit is replaced as a name (`self.step2.build.run` gets a new `self`). Reserved names are not replaced: `example.com`, `example.net`, `example.org` and everything under them, and names ending in `example`, `invalid`, `localhost`, `test`. A key under `sagiri/v1` also keeps the last label of a name whose suffix is not known, which only the host of a URL can have (`payments.acme-prod`); under `sagiri/v2` such a name has no kept suffix and every label is replaced. `--upgrade-scheme` moves a key to `sagiri/v2`. An escape directly before a name is a boundary and stays: a percent escape (`%41cme.com` keeps `%41` and replaces `cme.com`) and the letter of `\n`, `\t` or `\r`, which in a Windows path is a letter of the original name (`C:\new\table.com` keeps the `t` of `table`). An IPv4 address inside a name, as the four leading labels (`192.0.2.10.nip.io`), the four labels before `in-addr.arpa` (`10.2.0.192.in-addr.arpa`) or four numbers joined by `-` in one label (`ip-192-0-2-10.ec2.internal`, also after a `_`: `ip_192-0-2-10.ec2.internal`), keeps what the IPv4 row keeps, under `sagiri/v2`; an address that an exact or network allow entry covers stays as written there (with the entry `10.20.0.0/16`, `ip-10-20-30-40.ec2.internal` keeps `10-20-30-40`, the rest of the name is replaced). An IPv4 address inside a name also counts in a label that a wildcard entry of the public suffix list matches (`*.compute-1.amazonaws.com`): under `sagiri/v2` such a label that holds an address in one of these notations (`ec2-198-51-100-7.compute-1.amazonaws.com`, the `7` of `198.51.100.7.compute-1.amazonaws.com`) is not part of the kept suffix, only the suffix to its right is (`compute-1.amazonaws.com`); a wildcard label without an address stays part of the suffix (`web.compute-1.amazonaws.com` is kept). Under `sagiri/v1`, and under `sagiri/v2` with `[rules] ipv4 = false`, it is replaced as labels and keeps the number of digits of each part; a label that a wildcard entry matches then stays part of the kept suffix, an address in it included (`ec2-198-51-100-7.compute-1.amazonaws.com` is kept whole). Every `_` in a label stays in place, as a `-` does. Under `sagiri/v2` a `_` inside a label other than the last is part of the name; under `sagiri/v1` the name starts after the last such `_`, and what is before it stays (`my_` in `my_build.acme-corp.com`). A name ends before a `_` in its last label and starts after a `_` that begins a label (`_ldap._tcp.acme-corp.com` keeps `_ldap._`). Under `sagiri/v2` a name directly after `::` that follows a letter, a digit or `_`, with exactly two labels, a `_` in the first label and no `-` (`std::net_util.io`, `ns::my_module.py`), is taken for a path in code and stays as a whole; under `sagiri/v1` the part after its `_` is replaced. Any other name after `::` is replaced as anywhere else (`ns::my_build.acme-corp.com`, `fe80::a_b.acme-corp.com`). Where a name with `_` overlaps a value another rule found before it (`a::b_build.acme-corp.com`, where `a::b` is an IPv6 address), the name that `sagiri/v1` finds after the `_` is replaced | Every label left of the suffix. An IP address written inside a name is replaced as that address | Per label: the lower-cased label and everything to its right. So two names share the replacement of a common parent (`a.corp.acme.com`, `b.corp.acme.com`), and the output shows which names share one. Labels that spell an IP address: the address, as in the IP rows |
| URL | Scheme, port, path, query keys, fragment, percent-escapes, all punctuation. Path and fragment change only where another rule finds a value in them. A query part without `=` changes only where another rule finds a value in it. A query part with an empty value is kept. A query value that is an allowed value as a whole is kept. A query value that is a name the Hostname rule keeps whole, because it is only a public suffix (`web.kawasaki.jp`), is mimicked as a whole, its suffix included; under `sagiri/v2` a name whose wildcard label holds an address (`ec2-203-0-113-9.kawasaki.jp`) is not such a suffix and gets the hostname mapping, so it keeps the suffix to the right of that label (`kawasaki.jp`). A wildcard or network allow entry covers only a hostname or an IP address, so it keeps the host or such a query value, never a whole URL or its userinfo. A host made of digits and dots that is not an IPv4 address is kept. A host longer than 253 bytes (no DNS name) keeps only its shape: the suffix is replaced as well, reserved names are not kept, an exact allow entry still keeps it. A wildcard allow entry covers only a name of at most 253 bytes, so it never keeps such a host. A host ends at the first `,`, `;` or `|` (ticket 0044). The field after it, up to the next `,`, `;` or `|` or the next detected URL and trimmed as a URL is (`git.acme-corp.com/reset?token=...`, `reset?token=...`, `1https://git.acme-corp.com/?token=...`), keeps what it keeps on its own, except its query values, from a `?` that comes before any `#` up to the next `#` (ticket 0073); a `#` before the first `?` leaves no query (`x#frag?a=...` keeps the value). Its host, path, query keys, query parts without `=` and fragment are left to the other rules, as on their own; a field without `?` is exactly as on its own, and the fields after it stand alone. Such a query value is replaced run by run: each run of letters and digits (a percent escape or `\n`, `\t`, `\r` ends a run) is replaced by another rule where that rule finds a value at it or across it, and is mimicked otherwise; punctuation and escapes between runs stay, an allowed run is kept. A value of letters and digits only gets the replacement it gets in a URL; a value with punctuation keeps its punctuation and gets per-run replacements, so two such values show which runs they share, and an allow entry for the whole value does not keep it. Only the field after a detected URL counts: after a URL that is skipped (`1https://www.acme-corp.com;x?t=...`) or has no host (`https://;x?t=...`), and in a later field (`https://www.acme-corp.com;a;x?t=...`), the query stays. In a query value of a URL, such a field's query value does not count as a value another rule found, so the value is still mimicked as a whole | Host (as hostname or IP), userinfo, query values, also those of the field after a cut URL | Host: as above; a host longer than 253 bytes: the whole lower-cased host. Userinfo and query values: the value and its position; a query value of the field after a cut URL: each run of letters and digits on its own, not the rest of the value |
| Email | The shape of the local part; the domain's kept parts as for a hostname; the separator as written, `@` or its percent escape `%40`. An allowed domain is kept, the local part is still replaced; a wildcard never covers a whole address; an exact allow entry for an address keeps it in both spellings. Between two addresses, the local part of the second starts after a percent escape of a character that cannot be in it unquoted (control characters, space, `"(),:;<>[\]`), so `a%40x.com%2Cb%40y.com` is two addresses; an address on its own keeps such escapes in its local part (`x%20jane@acme.com` is replaced as a whole). The letter of a backslash escape `\n`, `\t` or `\r` directly before the local part stays, also after an escaped backslash, where it is a letter of the original (`\\njane@acme.com` keeps the `n` of `njane`) | Local part and domain | Local part: the whole lower-cased address, written with `@`, so both spellings get one replacement. Domain: as a hostname, so the same domain gets the same replacement in an address, a URL and on its own |
| Payment card | The brand prefix (1 to 4 digits), the number of digits, the grouping | All other digits; the check digit is recomputed | The digits |
| IBAN | The country code, the length, the grouping, digit or letter at each position, the case | Everything after the country code; the check digits are recomputed | The IBAN in upper case without spaces |
| Phone | `+`, the country code, the number of digits, the grouping, a trunk group `(0)` | All digits after the country code | `+` and the digits |
| Identifier | Per format (ticket 0090): the literal positions (`756` of the Swiss AHV number), the length, the grouping and the separators, the letter case. The Dutch BSN (`nl_bsn`, ticket 0092) keeps no digit; a number gets the same replacement in its groupings 4-2-3 and 3-3-3, which are two descriptions under one id. The French NIR (`fr_nir`, ticket 0092) keeps nothing but the length and the separators: sex, year and month of birth and the place of birth are replaced along with the rest, and the replacement only keeps to the values the NIR allows (first digit `1` or `2`, month not `13` to `19` or `43` to `49`). The UK National Insurance number (`uk_nino`, ticket 0092) keeps no letter or digit, only the letter case; it is off by default, and its contiguous form is detected only after a keyword (`NINO`, `NI number`, `national insurance`, ...). The US SSN (`us_ssn`) keeps no digit; it is off by default, so an SSN stays in the clear until `[identifiers] enabled` names `us_ssn`, and its contiguous form is detected only after a keyword (`SSN`, `social security`, ...) that ends at most 16 characters before it. A replacement keeps the constraints of its format (an SSN never gets the area `000`, `666` or `9xx`), so it is never an invalid value of the format. A custom format of the config (`[[identifiers.custom]]`, ticket 0091) keeps its literal characters and its first `keep` positions of `#`, `A` or `?`, as the user chose; the rest as for built-in formats. Its literals can be an internal prefix, so `Debug` of `Config` shows only the number of custom formats and a config error names the key, never the pattern | Every other position, drawn by its class (digit, letter, letter or digit, letter of a range such as `A` to `D` for the last letter of a NINO); check characters recomputed (GS1 mod 10 for AHV, the 11-proof for the BSN, the mod 97 key for the NIR, Luhn or GS1 mod 10 for a custom format that names one); a draw for which the 11-proof has no check digit is drawn again. Never equal to the original | The canonical form (upper case, without separators), per format under the domain `id/<format id>`, or `id-custom/<id>` for a custom format, so the spellings of one value get one replacement and the same digits in two formats, built-in or custom, do not. A value that two formats accept is replaced in the domain of the first that takes it without a keyword (a contiguous BSN with `us_ssn` enabled stays a BSN and passes the 11-proof), else of the first that takes it after one |
| Term | The shape, including spaces and punctuation inside the term. Terms are first resolved among themselves. Under `sagiri/v1` that happens as for all values (the one that starts first wins, then the longest); a term that loses to an overlapping term is not replaced as a term, so with the terms `build.acme-corp.com` and `acme-corp.com Falcon`, `build.acme-corp.com Falcon` keeps `Falcon`. Under `sagiri/v2` (ticket 0079) terms that overlap each other, also through a chain of terms, are merged into one term that spans them all, so no byte of any of them stays; the merged term then wins over and cuts a value of another rule as any term does (`x.build.acme-corp.com Falcon` gives `i.zutom.gota-feze.kef Mofovu` with the test key). The same holds for a term that overlaps itself. Under `sagiri/v1` the search of a term returns no two occurrences of it that overlap, and does not try again inside a match that it skips because it is not a whole word: with the term `ab ab`, `ab ab ab` keeps the last `ab` (`le mi ab`), and with the term `a a`, `ba a a` stays. Under `sagiri/v2` (ticket 0080) every whole-word occurrence is found, also one that overlaps another occurrence of the same term or starts inside a skipped match, and the occurrences are merged as above (`ab ab ab` gives `it en ak`, `ba a a` gives `ba o i`). A term that lies wholly inside another term is part of it, as before. The allowlist keeps a merged term only if every term that extends it (the first, and each that starts inside it and ends after it) is allowed on its own; an entry equal to the merged text keeps nothing (terms `alpha beta` and `beta gamma` with the entry `alpha beta gamma`: `alpha beta gamma` is replaced), and an allowed term merged with one that is not allowed is replaced with the whole merged term. A term that lies wholly inside the terms that extend the merged term does not count: with those allowed it stays, as a term inside an allowed term does (terms `alpha beta`, `beta gamma` and `beta` with the entries `alpha beta` and `beta gamma` keep `alpha beta gamma`). The merged term is replaced as a term whose text is the merged text: its output is the same as with that text configured as one term, and it does not show which terms it was merged from or where they overlap; it is not linkable to the replacements of the same terms seen alone (`build.acme-corp.com` alone gets another replacement than the `build.acme-corp.com` part of the merged term). A term that lies wholly inside a value of another rule that starts before it or at its start is part of that value and keeps what that value keeps: in a URL path it is replaced as a term, in a query key it stays (`https://build.acme-corp.com/?Falcon=1` keeps `Falcon`), as part of a hostname it keeps what the hostname keeps. A value of another rule that starts inside a term and ends after it loses to the term, and its part after the term stays (`.acme-corp.com` in `Project Falcon.acme-corp.com` with the term `Project Falcon`). A value of another rule that starts before a term that won among the terms and ends inside it: under `sagiri/v1` the value wins and the rest of the term stays (`x.build.acme-corp.com Falcon` with the term `build.acme-corp.com Falcon` keeps `Falcon`); `--upgrade-scheme` moves a key to `sagiri/v2`. Under `sagiri/v2` the term wins (ticket 0077), and the part of the value before the term becomes one finding of the value's kind (a Hostname finding for `x.`) that is mimicked as a whole and not searched again: it keeps its shape and nothing else, no suffix, no URL scheme, no IP block, no card brand prefix (`https://payroll.dev.acme-corp.com Falcon` with the term `acme-corp.com Falcon` gives `vovum://soranal.abi.` before the term). Its shape is never more than the whole value kept, except for an IP address, see the IP rows. If the whole value is allowed or a value that is not replaced (`x.example.com`), the part before the term stays. The part is mimicked on its own, so it does not share the replacement of the same text in a whole value: `jane.doe@` before a term and `jane.doe@acme-corp.com` get two replacements of `jane.doe`, and the output does not show that they are one | Letters and digits; under `sagiri/v2` also the letters and digits of the part of a crossed value before the term | The lower-cased term; under `sagiri/v2` for terms that overlap each other the lower-cased merged text, under the same domain `term`, so the same merged text gets the same replacement everywhere. The part of a crossed value before the term: that part, lower-cased, under its own domain `term-cut`, so the same part gets the same replacement wherever a term cuts it |

For every kind the output also reveals:

- **Equality.** The same original gives the same replacement, always. A reader sees which
  values repeat, how often, and which documents share a value. This is the product, not a
  defect.
- **Count and position.** How many values a text had and where.
- **Everything Sagiri does not replace.** The words around a value often identify it.
  Sagiri replaces values, not context.

Consequences of the budget that a review treats as accepted, as long as the README says
them in plain words:

- **Guessing with chosen text (A3).** Whoever can get chosen text obfuscated under the
  victim's key can test guesses: obfuscate the candidates, compare. For small spaces (an
  IPv4 block, a short hostname label, a list of known customer names) this recovers the
  original. Consistency makes this unavoidable. It is a finding only if something makes it
  cheaper than one chosen value per guess, or if the documentation does not warn about it.
- **Frequency (A1).** The most frequent replacement is the most frequent original.
- **Known pairs (A2).** A known pair reveals that one pair, plus what the hostname
  hierarchy shares. It must reveal nothing about other values.

## Accepted limits

| Limit | Where it is documented |
|---|---|
| With the key, small value spaces such as IPv4 can be enumerated | `README.md` (What is replaced, and what is not), `tickets/README.md` (Threat model) and the crate documentation of `sagiri-core` |
| Session mode: the original is on the clipboard between a copy and its replacement, and a clipboard manager may record it | `README.md` (Session mode) |
| Session mode is no boundary against other software on the same machine | `README.md` (Session mode) |
| Session mode: files, images and file names are not changed, nor is text that a selection offers only in a rich or legacy format (`text/html`, `text/rtf`, `COMPOUND_TEXT`, `text/plain` with an explicit charset other than UTF-8) with none of the plain-text targets that are read (`UTF8_STRING`, `STRING`, `TEXT`, `text/plain`, `text/plain;charset=utf-8`); text selected but not copied is pasted unchanged by a middle click unless `primary = "watch"` | `README.md` (Session mode, Rules and limits); the rich-only case is pinned by `rich_only_selection_is_left_alone` |
| A bare hostname under a top-level domain that is also a common file extension or identifier is not detected, except under `sagiri/v2` where its suffix comes from a wildcard entry of the public suffix list with at least two labels after the `*` and the label that the `*` matches holds a `-` or a digit (`*.run.app`: `ec2-198-51-100-7.run.app` is detected, ticket 0078); a name whose wildcard label has neither stays in the clear (`myapp.run.app`, `www.myapp.run.app`, `this.steps.build.run`), and code whose wildcard label has one is replaced as a name (`self.step2.build.run` gets a new `self`) | `README.md` (What is replaced, and what is not), with the complete list; pinned by `wildcard_suffix_under_ambiguous_tld` and `wildcard_suffix_under_ambiguous_tld_is_kept_under_v1` |
| Under `sagiri/v2` a bare hostname directly after `::` that follows a letter, a digit or `_`, with exactly two labels, a `_` in the first label and no `-` (`std::net_util.io`, `a::b_acme.com`), is taken for a path in code and not detected; under `sagiri/v1` the part after its `_` is | `README.md` (What is replaced, and what is not); pinned by `identifiers_stay_untouched` and `underscore_name_after_a_path_separator_is_code` |
| A hostname in a file name is not detected when its tail is not one the hostname rule recognises, or when it has a private suffix; the local part of an email address followed by `_` stays | `README.md` (What is replaced, and what is not), with the recognised tails |
| The config file holds the sensitive terms in plain text | `README.md` (Configuration) |
| A config file with terms that group or others can access is used, not refused, so that dotfiles set-ups keep working; one line on stderr names the file and asks for mode 0600, nothing from the file | `README.md` (Configuration); pinned by `readable_config_with_terms_warns`, `private_config_with_terms_is_silent` and `readable_config_without_terms_is_silent` |
| An unknown config key of at most 32 ASCII letters, digits, `_` and `-` is repeated in the error message, so that a typo such as `term` can be found; a value typed in key position that has this form is printed too. Any other unknown key is not repeated, and line and column find it | this file; pinned by `unknown_key_is_named_when_plain` and `unknown_key_is_hidden_when_not_plain` |
| Session mode: an owner that offers one of Sagiri's last four outputs to a selection (text without a finding included) back with identical rich data more than three times in a row keeps the selection after four writes (the first write and three rewrites of the same text); one that offers it back with any rich data, also rich data that differs every time or cannot be read, keeps it after 17 writes (16 rewrites). Its rich formats such as `text/html` then stay, and they can carry content not in the text (a link target). That is a program that re-owns after every change of owner and adds formats of its own, or a person who copies the same link a fifth time in a row, or links with the same label an 18th time in a row. Any other text in between, not a file or an image, starts both counts again. A keyed hash of the rich data of each copy-back and of the last text read from each selection, which can be an original, stays in memory | `README.md` (Session mode, Rules and limits) and G6; pinned by `reowning_owner_ends_after_bound`, `identical_rich_data_reaches_bound`, `different_rich_data_resets_the_count`, `different_text_resets_the_counts`, `unknown_rich_data_counts_as_different`, `takeovers_end_at_backstop` and the X11 tests `x11_reowning_copier_ends_without_html`, `x11_reowning_rich_owner_gets_bounded_writes`, `x11_same_label_with_new_link_is_always_cleaned`, `x11_same_link_copied_again_reaches_bound` and `x11_slow_rich_owner_is_taken_over_in_time` |
| In the TUI the original is visible on screen | by design: it is the review screen |
| Pasted text in memory is not zeroized, and may reach swap or a core dump | not documented; hardening only (out-of-scope adversary). The systemd user unit sets `LimitCORE=0`; `README.md` (Starting with systemd) says so and names `ulimit -c 0` for a session process started otherwise |
| Kinds on the backlog are not replaced: MAC addresses, secrets and tokens, national phone formats, national identifiers other than the Swiss AHV number, the Dutch BSN, the French NIR (a Corsican NIR, with `2A` or `2B`, is not replaced), the US SSN and the UK National Insurance number, person names, UUIDs | `README.md` (What is replaced, and what is not) and `tickets/README.md` (Backlog) |
| A format without a checksum is off by default, since it matches other numbers of its shape: a US SSN stays in the clear until `us_ssn` is in `[identifiers] enabled`, and without separators also after that unless a keyword such as `SSN` comes at most 16 characters before it; the same holds for a UK National Insurance number, `uk_nino` and a keyword such as `NINO` | `README.md` (What is replaced, and what is not; Configuration); pinned by `ssn_off_by_default`, `ssn_not_detected`, `nino_off_by_default` and `nino_not_detected` |
| With the key, the value space of an identifier is small enough to enumerate: an SSN has fewer than 10^9 values, an AHV number 10^9 (its check digit follows from the rest), a BSN fewer than 10^8, a UK National Insurance number fewer than 1.5·10^9, as for IPv4. A NIR has about 1.7·10^12, but sex, year and month of birth and the department, which a reader often knows or can guess, leave about 10^6 for the commune and the order number. A custom format has at least 6 positions of `#`, `A` or `?`, but `keep` and a check digit can leave as few as one of them replaced, as the user chose | `README.md` (What is replaced, and what is not: What the output always shows) |
| A hostname under a suffix whose status in the public suffix list changed may get a different replacement after an update | `README.md` (What is replaced, and what is not: What each kind keeps; Dependency updates) and this file (G8) |

Before relying on a row, open the document it names and check that the sentence is still
there and still true.

## Decided, not yet in the code

Decisions of the review at commit `5feb6b7`. This file already states the decided
behaviour; the code follows with the ticket. Until the ticket is merged, a review that
meets the difference cites the ticket instead of reporting it as new. An entry leaves this
list when its ticket is merged.

None at the moment.

## Open points

Known and not decided. A review that meets one of these cites it under "Decisions needed"
instead of reporting it as new, and does not rate it. An entry leaves this list when the
project decides: it becomes a row of the budget, an accepted limit, or a ticket.

- **Text that a selection offers only in a rich or legacy format** (`text/html`,
  `text/rtf`, `COMPOUND_TEXT`, a charset other than UTF-8) is left untouched in session
  mode. Whether that is an accepted limit that the README states, or such a selection is
  cleared while a session is active, is not decided. Ticket 0050 documents it as an
  accepted limit (README, session mode, "Rules and limits") and leaves the second option
  open; this entry stays until clearing is decided.
- **A write whose owner reads unchanged.** The owner after a write is read on a connection
  of its own, which the X server need not order after the write; if it still shows the
  owner from before the write, no owner is recorded and that write is matched by text
  only, as where the owner is unknown. Until Sagiri's next write, another program's copy
  of the same text then counts as Sagiri's own, and its rich formats such as `text/html`
  survive (an exception to G6).
- **A field separator before an `@` in a URL's authority.** A URL's host ends before the
  first `,`, `;` or `|` (ticket 0044), but everything before the last `@` of the
  authority counts as userinfo, because a password may hold these characters. In
  `https://www.acme-corp.com,info@acme-corp.com` the URL therefore takes in the next field:
  `www.acme-corp.com,info` is replaced as userinfo and `acme-corp.com` as the host. Nothing
  stays in the clear, but `www.acme-corp.com` and the address `info@acme-corp.com` do not
  get the replacements they get on their own (the domain does). `README.md` states it as
  a current miss ("What is replaced, and what is not"); whether it stays an accepted limit
  is not decided.
- **An IPv6 address after a label that ends in digits.** Since ticket 0046 a `label:` in
  front of an IPv6 address is a boundary, but a label may end in at most two digits, so
  that `x2001:db8::1` stays rejected. `vlan123:2001:db8::17`, `ens192:2001:db8::17` and
  `web101:2001:db8::17` keep the address in the clear. A label that ends in `-` and hex
  digits (`node-1:2001:db8::17`) has the digits read as part of the address: nothing
  survives, but the label changes. Whether to detect these is not decided; `README.md`
  states the miss.
- **A6 and core dumps.** The adversary table lists a core dump among the diagnostics; the
  accepted limits call a core dump of pasted text hardening for an out-of-scope
  adversary. The systemd user unit sets `LimitCORE=0` (ticket 0062), which covers session
  mode started by systemd either way; `sagiri`, `sagiri-cli` and a session process started
  otherwise do not limit core dumps themselves.

## Constraints on fixes

A review proposes directions for fixes. These rules limit them:

- **Golden vectors are a compatibility contract.** A fix that changes any replacement for
  an existing key is a breaking change. It needs its own ticket and goes in under a scheme
  label that no released version has used yet (rule "Schemes" in `tickets/README.md`,
  "How consistency works"). Say so in the finding; do not propose it as a small patch.
- **A fix that makes detection stricter can mangle ordinary text.** Rules validate before
  they report, because a false positive damages the user's text. Weigh a miss against the
  false positives its fix would cause, and say which one the finding accepts.
- **No `unsafe`.** Hardening that needs `libc` calls (`prctl`, `mlock`, `setrlimit`) is
  not available through `libc` in this workspace. Look for a safe route: a systemd
  directive, a documented recommendation, or a safe wrapper of a crate that is already in
  the tree (`rustix` 1.1 has a safe `setrlimit` and `set_dumpable_behavior`; as a direct
  dependency it needs a ticket). Otherwise record the limit.
