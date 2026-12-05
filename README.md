# Sagiri

Sagiri obfuscates pasted text. It finds sensitive values such as IP addresses, URLs,
hostnames, email addresses, card numbers, IBANs, phone numbers in international format and
national identifiers such as the Swiss AHV number, and replaces each with a
realistic-looking fake value. The same original always gets the same replacement, across
pastes and across sessions.

Status: pre-MVP.

## Build and run

```
cargo build
cargo run -p sagiri -- --help
cargo run -p sagiri --bin sagiri-cli -- --help
```

The `Makefile` (GNU Make) wraps the release build and the installation:

```
make                              # release build of sagiri, sagiri-cli and sagiri-session
make sagiri-cli                   # release build of one binary
make TARGET=<triple>              # release build for another platform, see From source
make install PREFIX=~/.local USERUNITDIR=~/.local/share/systemd/user
                                  # copy the release binaries to ~/.local/bin (and the
                                  # systemd user unit on Linux, see Installing)
sudo make install                 # copy them to /usr/local/bin
make check                        # run scripts/check.sh
```

`make install` does not build; run `make` first. `make help` lists all targets and
variables.

## Installing

### From a release

Each release on GitHub has one archive per platform, a `PKGBUILD` and a file
`SHA256SUMS`:

- `sagiri-<version>-x86_64-unknown-linux-gnu.tar.gz`
- `sagiri-<version>-aarch64-unknown-linux-gnu.tar.gz`
- `sagiri-<version>-aarch64-apple-darwin.tar.gz`
- `PKGBUILD`, for Arch Linux; see [Arch Linux](#arch-linux)
- `SHA256SUMS`, the checksums of the three archives and the `PKGBUILD`

The Linux archives are built on Ubuntu 24.04 and need a glibc at least that new. The macOS
archive is for Apple silicon. On macOS `sagiri-session` only says that session mode is not
supported there.

Download the archive for the platform and `SHA256SUMS`, then check the checksum and the
origin:

```
sha256sum -c --ignore-missing SHA256SUMS
gh release verify-asset v<version> sagiri-<version>-<target>.tar.gz --repo thobens/sagiri
gh attestation verify sagiri-<version>-<target>.tar.gz --repo thobens/sagiri \
    --signer-workflow thobens/sagiri/.github/workflows/release.yml \
    --source-ref refs/tags/v<version>
```

- `sha256sum` guards against a damaged download and nothing more: `SHA256SUMS` comes from
  the same place as the archive, so whoever can replace the one can replace the other.
- `gh release verify-asset` ties the file to the release `v<version>`: it checks that the
  digest of the file is a subject of the release attestation that GitHub records when an
  immutable release is published. A release published without the setting for immutable
  releases has no such attestation, and the check fails.
- `gh attestation verify` ties the file to the release workflow and the tag: the build
  provenance of the archive must be signed by `.github/workflows/release.yml` of this
  repository, run for `refs/tags/v<version>`. Without the two flags an attestation from
  any workflow of the repository, on any branch, would pass. The check names the tag, not
  a commit: if the tag is moved to another commit and the workflow runs again, the new
  archive has a matching attestation too. Immutable releases and a ruleset that protects
  the tags prevent that. The archive is built from the tagged commit with the version in
  `Cargo.toml` and `Cargo.lock` set to the version of the tag.

Unpack the archive and copy `bin/*` to a directory on the `PATH`:

```
tar -xzf sagiri-<version>-<target>.tar.gz
install -m 755 sagiri-<version>-<target>/bin/* ~/.local/bin/
                                  # or: sudo install -m 755 ... /usr/local/bin/
```

On Linux the archive also contains the systemd user unit
`lib/systemd/user/sagiri-session.service`. Its `ExecStart=` points to
`/usr/local/bin/sagiri-session`. Copy it as described in
[Starting with systemd](#starting-with-systemd). The Linux archive also holds the X session
fragment `etc/X11/xinit/xinitrc.d/90-sagiri-session.sh`, which starts the enabled unit in an
X session that never reaches `graphical-session.target`. It is copied with mode 755:

```
sudo install -m 755 sagiri-<version>-<target>/etc/X11/xinit/xinitrc.d/90-sagiri-session.sh \
    /etc/X11/xinit/xinitrc.d/
```

### From source

Build first and then copy the three binaries to `$PREFIX/bin`:

```
make release
make install PREFIX=~/.local USERUNITDIR=~/.local/share/systemd/user
                                  # or: sudo make install PREFIX=/usr/local
```

`make uninstall` with the same `PREFIX` and `USERUNITDIR` removes them again.

On Linux, `make install` also installs the systemd user unit `sagiri-session.service` to
`$USERUNITDIR` (default `$PREFIX/lib/systemd/user`); see
[Starting with systemd](#starting-with-systemd). An install into the home directory needs
`USERUNITDIR=~/.local/share/systemd/user`, as in the example above, because
`~/.local/lib/systemd/user` is not on the search path of the user manager.

With the unit, and with `PREFIX` `/usr` or `/usr/local`, `make install` also installs the X
session fragment `90-sagiri-session.sh` to `$XINITRCDIR` (default
`/etc/X11/xinit/xinitrc.d`); see [Starting with systemd](#starting-with-systemd). For any
other `PREFIX` the default is empty. `XINITRCDIR=<dir>` installs it elsewhere, an empty
`XINITRCDIR=` installs no fragment.

To build for another platform, name its Rust target triple in `TARGET`:

```
make release TARGET=aarch64-unknown-linux-gnu
make install TARGET=aarch64-unknown-linux-gnu DESTDIR=/tmp/stage PREFIX=/usr
```

The binaries are then in `target/<triple>/release` (or `$CARGO_TARGET_DIR/<triple>/release`).
Without `TARGET` on the command line the `Makefile` follows `CARGO_BUILD_TARGET`; an
environment variable `TARGET` is ignored. `make install` installs the systemd user unit if
the triple names Linux, whatever machine it runs on. The `Makefile` does not install the
Rust target (`rustup target add <triple>`) nor a linker for it; one is named for example
with `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc`. The archives of
a release are built natively on one runner per platform and do not use `TARGET`.

`make install` does not enable the systemd user unit.

### Arch Linux

On Arch Linux and its derivatives, the `PKGBUILD` of a release builds the package
`sagiri-bin` from the Linux archive of that release. In an empty directory, download
`PKGBUILD` and `SHA256SUMS` of the release, check the `PKGBUILD` with the three commands of
[From a release](#from-a-release), then build and install the package:

```
sha256sum -c --ignore-missing SHA256SUMS
gh release verify-asset v<version> PKGBUILD --repo thobens/sagiri
gh attestation verify PKGBUILD --repo thobens/sagiri \
    --signer-workflow thobens/sagiri/.github/workflows/release.yml \
    --source-ref refs/tags/v<version>
makepkg -si
```

`sudo pacman -R sagiri-bin` removes the package. No clone and no Rust toolchain are
needed; nothing is built.

The `PKGBUILD` pins the checksums of the two Linux archives, and `makepkg` refuses an
archive with another checksum. A `PKGBUILD` that passes the three commands therefore ties
the archive that `makepkg` downloads to the release. The archive needs no check of its own
on this way. A `PKGBUILD` is a script that `makepkg` runs: it is checked before `makepkg`,
not after.

The releases up to and including `v0.2.0` have no `PKGBUILD` asset. For them, and in a
checkout of the repository, `make pkg` downloads the Linux archive of the release that
`packaging/arch/PKGBUILD` names, checks it against the checksum pinned there and packages
its files with `makepkg`. It needs network access and no Rust toolchain; nothing is built.
The package `sagiri-bin` is left in `packaging/arch`. `pacman` then installs and removes it
like any other package:

```
make pkg
sudo pacman -U packaging/arch/sagiri-bin-*.pkg.tar.zst
sudo pacman -R sagiri-bin
```

The package installs `sagiri`, `sagiri-cli` and `sagiri-session` to `/usr/bin`, the systemd
user unit to `/usr/lib/systemd/user/sagiri-session.service` (with
`ExecStart=/usr/bin/sagiri-session run`) and the license files to
`/usr/share/licenses/sagiri-bin`. From the first release whose archive holds it, the package
also installs the X session fragment `/etc/X11/xinit/xinitrc.d/90-sagiri-session.sh`. It
does not enable the unit. The optional dependency
`libnotify` provides the desktop notifications of session mode.

The package holds a published release, the same binaries as its archive, not the checkout.
An unreleased state is installed with `make release` and `make install` as in
[From source](#from-source).

### Starting at login

Whatever the install method, to start session mode at login with systemd, see
[Starting with systemd](#starting-with-systemd). Without systemd, add the two lines from
[Session mode](#session-mode) to the i3 config:

```
exec --no-startup-id sagiri-session run
bindsym $mod+Shift+o exec --no-startup-id sagiri-session toggle
```

## Usage

```
sagiri < input.txt > output.txt
```

Text on stdin is written to stdout with sensitive values replaced. The same original gets
the same replacement on every run. Running `sagiri` with a terminal on stdin starts the
interactive UI: paste a text (terminal paste or `Ctrl+V`), see the obfuscated version next
to it, press `y` or `Enter` to copy it, `x` to clear, `q` to quit. Scrolling uses the arrow
keys, `hjkl`, `PgUp`, `PgDn`, `g` and `G`. Without a terminal on stdout, interactive mode
exits with status 2.

Clipboard note: on Linux the clipboard content is served by the Sagiri process that set it.
Without a clipboard manager, the copied text can disappear when Sagiri exits. Terminals
without bracketed paste deliver a paste as key presses that trigger key bindings; use
`Ctrl+V` there.

The secret key is stored in `$XDG_DATA_HOME/sagiri/key` (default
`~/.local/share/sagiri/key`) and is created on first use with mode 0600. `--key-file <PATH>`
or the `SAGIRI_KEY_FILE` environment variable selects another file; the flag wins.
An `XDG_DATA_HOME` that is unset, empty or relative is ignored and the default below
`HOME` is used. A `HOME` that is unset, empty or relative is not used either: then, unless
another file is selected, Sagiri exits with an error. The key is never created below the
current directory.
Deleting the key file changes all replacements. Keep it private.

The key file also records the scheme of the key: the version of the derivation that turns
the key into replacements. Under one scheme the same key gives the same replacements in
every version of Sagiri, apart from changes of the public suffix list (see "What each kind
keeps"); under two schemes it gives unrelated ones. A key created by this
version uses `sagiri/v2`, which the file records in a second line `scheme sagiri/v2`. A key
file without that line was created by Sagiri 0.1 and uses `sagiri/v1`: it keeps all its
replacements, and Sagiri never moves it on its own. Fixes of the rules that change
replacements apply under `sagiri/v2` only.

To move an existing key to the newest scheme, run once:

```
sagiri --upgrade-scheme
```

It keeps the key bytes, rewrites the scheme line and says in one line that every
replacement changes from now on. A key that already uses the newest scheme is left alone.
`sagiri-cli --upgrade-scheme` and `sagiri-session upgrade-scheme` do the same; `--key-file`
selects the file as usual. A running `sagiri-session run` keeps the old scheme until it is
restarted. Sagiri 0.1 refuses a key file with a scheme line as malformed, and this version
refuses a scheme it does not know, so no version reads a key under the wrong scheme.

Exit codes: 0 success, 1 runtime error (for example input that is not valid UTF-8), 2 usage
error.

### `sagiri-cli`

`sagiri-cli` never opens a UI. It reads text from the selected input, obfuscates it and
writes it to the selected output, with the same replacements as `sagiri`.

```
sagiri-cli [-i, --in <stdin|clipboard|primary>] [-o, --out <stdout|clipboard|primary>]
           [-n, --trim-newline] [--key-file <PATH>] [--config <PATH>]
sagiri-cli --upgrade-scheme [--key-file <PATH>]
```

```
sagiri-cli < input.txt
sagiri-cli --in clipboard
some-command | sagiri-cli -n --out clipboard
sagiri-cli --in clipboard --out clipboard
```

The last example obfuscates the clipboard in place.

- `--in stdin` (the default) reads stdin to its end. Without `--in`, a terminal on stdin is
  refused instead of waiting for input.
- `--in clipboard` reads the clipboard, `--in primary` the primary selection (Linux).
- `--out stdout` (the default) writes to stdout. `--out clipboard` and `--out primary` set
  the selection instead; nothing is written to stdout then.
- `-n` removes one trailing line break (`\n` or `\r\n`) from the output, for every output.
- `--key-file` and `--config` work as for `sagiri`.
- `--upgrade-scheme` moves the key file to the newest scheme and exits, as
  `sagiri --upgrade-scheme` does (see [Usage](#usage)). It cannot be combined with `--in`,
  `--out` or `-n`.

On Linux a selection is served by the process that set it. With `--out clipboard` or
`--out primary`, `sagiri-cli` therefore leaves a small background process (`sagiri-cli
--hold …`) that holds the content until the next copy replaces it, and then exits. The text
reaches that process through a pipe, never as an argument or environment variable.

Exit codes: 0 success; 1 runtime error (input that is not valid UTF-8, a selection that
holds files or no text, a clipboard that cannot be read or written, a key or config error);
2 usage error (an invalid flag, or no `--in` with a terminal on stdin). On an error nothing
is written to stdout.

## What is replaced, and what is not

Sagiri replaces values, not context. A replacement keeps some parts of the original on
purpose, so that the text stays readable, and some values are not replaced at all. This
section lists both. Read it before pasting something sensitive.

The examples below were made with a test key. Another key gives other replacements; the
parts that stay visible are the same.

### What each kind keeps

| Kind | Stays visible | Example |
|---|---|---|
| IPv4 address | The block: `10/8`, `172.16/12`, `192.168/16`, `169.254/16`, `100.64/10`, or public. `0/8`, `127/8` and `224.0.0.0` and above are not replaced. About one address per block maps to itself | `192.168.17.23` → `192.168.65.187` |
| IPv6 address | Link-local: the first 64 bits. Unique-local: the first byte. Global (`2000::/3`): the first 3 bits. Others: the first 16 bits. `::`, `::1` and `ff00::/8` are not replaced. An IPv4-mapped address (`::ffff:192.0.2.10`) keeps what IPv4 keeps | `fe80::1` → `fe80::77d9:3af1:b27b:92c4` |
| Hostname | The suffix (`com`, `co.uk`, `internal`, ...), the number of labels, and the shape of each label: its length, which characters are letters or digits, the case, and every `-` and `_`. A label that starts with `xn--` loses that prefix, and the rest keeps its shape. Names with a common parent share the replacement of the parent. `example.com`, `example.net`, `example.org` and names under `example`, `invalid`, `localhost` and `test` are not replaced. A name whose suffix is not known, such as the host of `http://payments.acme-prod/`, keeps no suffix: every label is replaced. A key under `sagiri/v1` keeps the last label of such a name (`acme-prod`); `sagiri --upgrade-scheme` moves the key to `sagiri/v2`. An IPv4 address inside a name (`192.0.2.10.nip.io`, `10.2.0.192.in-addr.arpa`, `ip-192-0-2-10.ec2.internal`, `ip_192-0-2-10.ec2.internal`) is replaced like the address alone and keeps only what an address keeps. That holds also where a wildcard entry of the public suffix list would make the label part of the suffix: `ec2-198-51-100-7.compute-1.amazonaws.com` keeps only `compute-1.amazonaws.com`. Under `sagiri/v1`, and with `[rules] ipv4 = false`, it is replaced as labels, and the number of digits of each part stays; a label that such a wildcard entry matches then stays part of the kept suffix, the address included (`ec2-198-51-100-7.compute-1.amazonaws.com` is kept whole). A label that such a wildcard entry matches and that holds no address is kept (`web.compute-1.amazonaws.com`). Such a name under a top-level domain that is also a file extension or a word in code (see below) is found on its own too when the entry has at least two labels after the `*` and the label that the `*` matches holds a `-` or a digit (`ec2-198-51-100-7.run.app` keeps only `run.app`); a key under `sagiri/v1` keeps it whole. A `_` inside a label other than the last is part of the name (`my_build.acme-corp.com`); a key under `sagiri/v1` finds the name only after the last such `_` and keeps what is before it (`my_` in `my_build.acme-corp.com`). A name ends before a `_` in its last label (`acme-corp.com` in `acme-corp.com_old`) and starts after a `_` at the start of a label (`_ldap._tcp.acme-corp.com` keeps `_ldap._`) | `db01.acme-corp.com` → `ob94.fase-efup.com` |
| URL | Scheme, port, path, query keys, fragment and a query part without `=` (see below for a value in them). The host is replaced as a hostname or an IP address, the userinfo and the query values are replaced (see below for a query value that holds another value) | `https://jane:s3cret@build.acme-corp.com:8443/reset/abc?token=abc123&lang=en#top` → `https://dedo:d6ramu@ovone.fase-efup.com:8443/reset/abc?token=elu432&lang=fa#top` |
| Email address | The shape of the local part; the domain keeps what a hostname keeps; `@` or its escape `%40` as written | `jane@acme-corp.com` → `ekom@fase-efup.com` |
| Card number | The brand prefix (1 to 4 digits), the number of digits and the grouping. The check digit is valid | `4111 1111 1111 1111` → `4304 2320 3316 5444` |
| IBAN | The country code, the length, the grouping, which positions hold letters or digits, and the case. The check digits are valid | `CH93 0076 2011 6238 5295 7` → `CH48 4928 7579 3361 5768 6` |
| Phone number | `+`, the country code, the number of digits, the grouping and a trunk group `(0)` | `+41 79 123 45 67` → `+41 75 695 56 08` |
| National identifier | Swiss AHV number: `756`, the number of digits, the grouping and the separators. The check digit is valid. Dutch BSN: the number of digits, the grouping and the separators; the replacement passes the 11-proof and does not start with `0`. French NIR: the number of digits, the grouping and the separators, nothing else: sex, year and month of birth and place of birth are replaced with the rest; the replacement starts with `1` or `2`, has a month that the NIR allows and a valid key. US social security number (off by default, see [Configuration](#configuration)): the number of digits, the grouping and the separators; the replacement is a valid SSN (area not `000`, `666` or `9xx`, group not `00`, serial not `0000`). UK National Insurance number (off by default): the grouping, the separators and the letter case; the replacement has an allocated prefix and a final letter `A` to `D`. The same number gets the same replacement with any separators, and a BSN with either grouping | `756.1234.5678.97` → `756.1802.8872.80`, `111222333` → `983056626`, `2 55 08 14 168 025 38` → `2 96 53 34 902 623 35` |
| Term | The shape: length, case, spaces and punctuation inside the term | `Project Falcon` → `Olipumi Mesura` |

IP addresses are written in canonical form, so their original spelling (leading zeros, a
shortened IPv6 form) is not kept.

Which suffixes count as public comes from the public suffix list that Sagiri is built with.
After an update of Sagiri, a hostname under a suffix whose status in that list changed can
get a different replacement, and a bare name under it can be detected where it was not
before, or no longer.

### What the output always shows

- **Which values repeat.** Equal values get equal replacements, in every paste and every
  session. A reader sees which values repeat, how often, and which texts share a value.
  The most frequent replacement stands for the most frequent original.
- **How many values there were, and where.**
- **Everything that is not replaced.** The words around a value often identify it.
- **A way to test a guess.** Whoever can get text of their choice obfuscated with the same
  key, for example by sending a document that is obfuscated and sent back, can obfuscate a
  guess and compare the result. For small spaces, such as an address in `192.168/16`, a
  short host label, a known list of names or a national identifier (an SSN has fewer than
  a billion values; a French NIR has about 10^12, but once sex, year and month of birth
  and the department are known or guessed, about a million remain), that finds the
  original. With the key file the same works without the user's help, so the key file is
  as sensitive as the values it protects.

### What is not replaced

- **A host name without a dot**, such as `db01`, and a name whose last label is neither a
  public suffix nor one of `local`, `internal`, `lan`, `corp`, `intranet`, `localdomain`
  and `home.arpa`, such as `payments.default.svc`. Add such names to `terms` (see
  [Configuration](#configuration)).
- **A bare name under one of these top-level domains**, which are also file extensions or
  words in code, such as `acme-corp.info` or `api.acme-corp.dev:443`: `.ac`, `.am`,
  `.app`, `.audio`, `.auto`, `.bar`, `.box`, `.call`, `.cc`, `.cf`, `.city`, `.cloud`,
  `.company`, `.contact`, `.date`, `.dev`, `.email`, `.events`, `.foo`, `.global`,
  `.group`, `.host`, `.id`, `.in`, `.info`, `.int`, `.java`, `.la`, `.link`, `.live`,
  `.map`, `.md`, `.media`, `.mk`, `.ml`, `.mov`, `.name`, `.network`, `.new`, `.next`,
  `.now`, `.one`, `.online`, `.open`, `.page`, `.phone`, `.pl`, `.pm`, `.prod`, `.ps`,
  `.pub`, `.py`, `.read`, `.rs`, `.run`, `.search`, `.services`, `.sh`, `.site`, `.so`,
  `.space`, `.store`, `.stream`, `.style`, `.support`, `.swift`, `.team`, `.tf`, `.tools`,
  `.top`, `.video`, `.work`, `.works`, `.world`, `.zip`, `.zone`. This keeps `main.rs` and
  `user.name` intact, and also keeps `db01.prod`. The same name is replaced in a URL
  (`https://acme-corp.info/`) and in an email address (`jane@acme-corp.dev`). A name
  whose suffix comes from a wildcard entry of the public suffix list with at least two
  labels after the `*`, such as `*.run.app`, is replaced also on its own when the label
  that the `*` matches holds a `-` or a digit (`ec2-198-51-100-7.run.app` keeps only
  `run.app` and what an address keeps). Without one it can be code and stays, also below
  it: `myapp.run.app`, `www.myapp.run.app`, `this.steps.build.run`. Code whose label
  there holds a `-` or a digit is replaced as a name (`self.step2.build.run` gets a new
  `self`). A key under
  `sagiri/v1` keeps all of them, and `sagiri --upgrade-scheme` moves the key to
  `sagiri/v2`.
- **A name in a file name with a tail that is not recognised.** A name followed by labels
  that make it a file name is found when the tail consists of file extensions (`.log`,
  `.csv`, `.tar.gz`), a number after an extension (`.log.1`), at most one of the words
  `access`, `audit`, `backup`, `debug`, `error` and `ssl` before an extension, or a `-`
  after the top-level domain followed by a number, a date, an extension or one of those
  words (`build.acme-corp.com-0001`, `build.acme-corp.com-access.log`). Other tails keep
  the name: `build.acme-corp.com.vhost.conf`, `build.acme-corp.com-staging.conf`,
  `build.acme-corp.com.access.error.log`. A name under one of the private suffixes
  `local`, `internal`, `lan`, `corp`, `intranet`, `localdomain` or `home.arpa` is not
  found with any tail, so that `settings.local.json` stays a file name:
  `/var/log/db01.corp.internal.log`, `printer.local.csv` and `jane@printer.local.csv`
  stay.
- **The local part of an email address followed by `_`.** In `jane@acme-corp.com_old`
  the domain is replaced as a hostname, and `jane` stays. The same holds for a domain
  with `_` in a label: in `jane@my_build.acme-corp.com` the domain is replaced as a
  hostname, and `jane` stays.
- **A name that looks like a path in code after `::`.** A name directly after `::` that
  follows a letter, a digit or `_`, with exactly two labels, a `_` in the first label and
  no `-`, such as `std::net_util.io` or `ns::my_module.py`, is taken for a path in code,
  as in Rust or C++, and stays as a whole. Every other name after `::` is replaced:
  `ns::my_build.acme-corp.com` (three labels), `ns::my-build_x.acme-corp.com` (a `-`),
  `ns::build.my_acme.com` (`_` in another label), `ns::build.acme-corp.com`, and
  `::net_util.io` (nothing before the `::`). A key under `sagiri/v1` replaces the part
  after the `_` of such a path instead (`util.io`).
- **The path, the fragment and a query part without `=` in a URL**, such as the token in
  `https://build.acme-corp.com/reset/abc123def456`, in
  `https://build.acme-corp.com/callback#access_token=abc123def456&token_type=bearer` or in
  `https://build.acme-corp.com/x?abc123def456`. Only the values that another rule finds
  inside them are replaced (an address, a term).
- **The rest of a query value that holds another value.** Where another rule finds a value
  inside a query value, only that value is replaced. In
  `https://build.acme-corp.com/?dsn=admin:hunter2@10.20.30.40:5432` the address changes,
  and `admin:hunter2` stays.
- **A value that starts inside a URL and goes on after a space.** A URL ends at the next
  space. A value that begins inside it, after a `,` for example, and continues after that
  space is not found: in `https://www.acme-corp.com/x,4111 1111 1111 1111` the card number
  stays, and so does the phone number in `https://www.acme-corp.com/,+44 20 7946 0958`.
- **The path of the field after a URL cut at `,`, `;` or `|`, and the query of a later
  field.** A URL's host ends at these characters, and the next field, up to the next of
  them, is treated as if it stood alone, except that its query values are replaced: in
  `https://www.acme-corp.com;git.acme-corp.com/reset/abc123def456?token=s3cretvalue` the
  name and the token are replaced, and `reset/abc123def456` stays. A value with
  punctuation is replaced piece by piece, each run of letters and digits on its own, and
  an allowed value is kept only where it has no punctuation. A `#` before the `?` leaves
  no query: in `https://www.acme-corp.com,x#frag?a=s3cretvalue` the value stays. The
  fields after that one stand alone: in `https://www.acme-corp.com;acme;x?token=s3cretvalue`
  the token stays.
- **A URL host followed by a field with an `@`.** Everything before the last `@` of a
  URL's authority counts as its userinfo. In `https://www.acme-corp.com,info@acme-corp.com`
  nothing stays in the clear, but `www.acme-corp.com,info` is replaced as userinfo: the
  name and the local part get other replacements than they get on their own. Only the
  domain gets its usual replacement.
- **The query of a name without `scheme://`.** In `www.acme-corp.com/x?token=abc123` the
  hostname is replaced and `abc123` stays.
- **An email address whose domain is not replaced**, local part included: a domain
  without a dot or with a last label that is not a known suffix, such as `jane.doe@db01`
  or `jane@payments.default.svc`. With `db01` in `terms` the first becomes
  `jane.doe@ug85`; `jane.doe` still stays.
- **Phone numbers without `+` and a country code**, such as `0049 30 23125 123` or
  `(415) 555-0132`.
- **Card numbers of other brands** than Visa, Mastercard, American Express, Discover,
  Diners Club, JCB, UnionPay and Maestro, such as `2200000000000004`, and **a spaced card
  number directly next to another group of digits**, such as `4111 1111 1111 1111 123`.
- **Numbers with other separators between their groups.** Between the groups of a phone
  number, card number or IBAN, a space, a no-break space (U+00A0) and a narrow no-break
  space (U+202F) are accepted, and for some kinds `-` or `.`. A number whose groups are
  joined by a thin space (U+2009) or a figure space (U+2007) stays, and so do
  `+41 79/123 45 67` (`/` in a phone number), `(+41) 79 123 45 67` (the country code in
  parentheses), `DE89-3704-0044-0532-0130-00` (`-` in an IBAN) and `4111.1111.1111.1111`
  (`.` in a card number).
- **Digits after a phone number**, up to the 15 digits a phone number can have, are taken
  as part of it. In `+41 79 123 45 67 4111 1111 1111 1111` the group `4111` is replaced
  with the phone number, and the card number is not found, so `1111 1111 1111` stays.
- **Other forms of a term.** A term is matched as written, ignoring case, as a whole word.
  With the term `Falcon`, the plural `Falcons` and the compound `ProjectFalcon` stay; with
  the term `Project Falcon`, `Project-Falcon`, `Project_Falcon` and `Project  Falcon` (two
  spaces) stay. Add every form that matters to `terms`.
- **A term inside another value.** A term that lies wholly inside a value that starts
  before it, or at the same place, is replaced as part of that value. In a URL path it is
  still replaced, but in a query key it stays: `https://build.acme-corp.com/?Falcon=1`
  keeps `Falcon`. As part of a hostname it keeps what the hostname keeps.
- **The rest of a term after a value that starts before it, with a key under
  `sagiri/v1`.** Such a key keeps the value that starts first: with the term
  `build.acme-corp.com Falcon`, `x.build.acme-corp.com Falcon` is replaced as the name
  `x.build.acme-corp.com`, and `Falcon` stays. A key under `sagiri/v2` replaces the whole
  term, and the part of the name before it (`x.`) keeps only its shape: its letters and
  digits are replaced one by one, also those of a URL's scheme, a suffix or an IP address
  (`192.0.2.10 Falcon` with the term `10 Falcon` keeps the number of digits of `192.0.2.`;
  `2001:db8:abcd::1 Falcon` with the term `1 Falcon` gives `9859:nu7:noro::5 Bemuli`, which
  keeps which positions of `2001:db8:abcd::` hold a digit or a letter and where `::` is,
  and is no valid address). That part gets its own replacement, not the one the same text gets elsewhere.
  `sagiri --upgrade-scheme` moves the key.
- **Terms that overlap each other, with a key under `sagiri/v1`.** Where two terms
  overlap, the one that starts first wins, and the other is not replaced as a term. With
  the terms `build.acme-corp.com` and `acme-corp.com Falcon`, `build.acme-corp.com Falcon`
  keeps `Falcon`. A term that overlaps itself is found only once there: with the term
  `ab ab`, `ab ab ab` keeps the last `ab`. A match that is not a whole word also hides an
  occurrence that starts inside it: with the term `a a`, `ba a a` stays. A key under
  `sagiri/v2` finds every occurrence and replaces overlapping terms as one term that spans
  them all: `build.acme-corp.com Falcon` gets the replacement it would get as a term of
  its own, not one derived from that of `build.acme-corp.com` alone.
  `sagiri --upgrade-scheme` moves the key.
- **The rest of a value that starts inside a term and goes on after it.** The term is
  replaced, the rest stays: with the term `Project Falcon`, `.acme-corp.com` in
  `Project Falcon.acme-corp.com` stays.
- **An address directly after `_` or a letter**, such as `HOST_192.0.2.10` or
  `ip192.0.2.10`. A single-letter option such as `-s192.0.2.10` is replaced. An IPv6
  address after a label that ends in three or more digits, such as `ens192:2001:db8::17`
  or `vlan123:2001:db8::17`, stays as well.
- **Text in a script that is written without spaces**, where a value follows a letter
  directly, such as `服务器192.0.2.10上`, and **internationalised names**, such as
  `jane@münchen.de` and `münchen.acme-corp.com`, of which no part is replaced. The
  `xn--` form of the same name is replaced.
- **Kinds that Sagiri does not know**: MAC addresses (`00:1a:2b:3c:4d:5e`), secrets and
  tokens outside a URL (`Authorization: Bearer abc123def456`), person names, UUIDs, and
  national identifiers other than the Swiss AHV number, the Dutch BSN, the French NIR, the
  US social security number and the UK National Insurance number, such as the German
  tax ID, the Swedish personnummer, the Spanish DNI or the Italian codice fiscale. A
  French NIR of a person born in Corsica (`2A` or `2B` in place of the department digits)
  is not replaced either.
- **A US social security number with the default settings.** It has no check digit, so
  any `ddd-dd-dddd` with valid fields matches, which also covers some order and reference
  numbers. It is replaced once `us_ssn` is in `[identifiers] enabled` (see
  [Configuration](#configuration)). Even then a number without separators, such as
  `219099999`, is replaced only when `SSN`, `SSNs`, `social security`, `social security
  number` or `social security no` ends at most 16 characters before it, as in
  `SSN: 219099999`.
- **A UK National Insurance number with the default settings.** It has no check
  character, so other codes of its shape match too. It is replaced once `uk_nino` is in
  `[identifiers] enabled`. Even then a number without spaces, such as `AB123456C`, is
  replaced only when `NINO`, `NI number`, `NI no`, `national insurance`, `national
  insurance number` or `national insurance no` ends at most 16 characters before it, as
  in `NINO: AB123456C`.
- **An identifier with other separators or next to other digits**: an AHV number or BSN
  with `-` or `/` between its groups, a NIR or National Insurance number with anything
  but a group space, any identifier with two kinds of separator (`756.1234-5678.97`), and
  an identifier directly after `<digit>.` or `<digit>-`, or directly before `.<digit>` or
  `-<digit>`, where it looks like part of a longer number (`1.756.1234.5678.97`,
  `12-219-09-9999`).

### Settings that surprise

- `hostname = false` in `[rules]` keeps only the names that stand on their own. The host of
  a URL and the domain of an email address are still replaced:
  `https://db01.acme-corp.com/x` still becomes `https://ob94.fase-efup.com/x`. To keep a
  particular host, add it to `allow`.
- In the findings list of the interactive UI (`Tab` moves there), a kind switched off with
  `t` stays off for the following pastes, until it is switched on again with `t` or
  everything is switched on with `a`. A single value kept with `Space` also stays kept
  when it appears in a later paste.

## Session mode

While a session is active, every text copied to the clipboard is replaced by its obfuscated
form, so that pasting it anywhere gives the obfuscated text. A session is switched on and off
with a hotkey that `sagiri-session` grabs itself, or with a command bound to a key in the
window manager. Both ways can be used side by side.

`sagiri-session run` starts the session process; it belongs in the login or window manager
startup. `sagiri-session toggle` switches the session on or off and belongs on a key. For
i3:

```
exec --no-startup-id sagiri-session run
bindsym $mod+Shift+o exec --no-startup-id sagiri-session toggle
```

`run` accepts `--active` (start the session right away), `--key-file` and `--config`. The
other commands talk to the running process and print its state afterwards, `active` or
`inactive`:

- `start` starts the session and prints `active`.
- `stop` stops the session and prints `inactive`.
- `toggle` switches the session and prints the new state.
- `status` changes nothing and prints the current state.
- `quit` ends the session process and prints `inactive`.

Without a running process these commands exit with status 1. `--socket <PATH>` selects
another control socket than `$XDG_RUNTIME_DIR/sagiri/session.sock`. The directory of the
socket must belong to the user and have mode 0700, because whoever can reach the socket
can stop the session: `sagiri-session run` creates a missing directory that way and
refuses any other.

`sagiri-session upgrade-scheme [--key-file <PATH>]` needs no running process: it moves the
key file to the newest scheme like `sagiri --upgrade-scheme` (see [Usage](#usage)). Restart
`sagiri-session run` afterwards to use it.

With `hotkey` set in the `[session]` table of the config file, `sagiri-session run` grabs
that key combination and the combination switches the session on and off:

```toml
[session]
hotkey = "ctrl+alt+o"
```

The `toggle` command keeps working while a hotkey is set. The syntax is described under
[Session settings](#session-settings).

- A combination that the window manager or another program already uses cannot be
  grabbed; `sagiri-session run` then exits with status 1 and says so.
- After a change of the keyboard layout, `sagiri-session run` has to be restarted.
- Holding the combination switches the session once.

Rules and limits:

- Copied text comes back as plain text; formatting is lost.
- Copied files and images are not changed. File names are not obfuscated.
- Content that offers no plain text is not changed. That includes text that a program
  offers only as HTML, RTF, `COMPOUND_TEXT` or `text/plain` with a charset other than
  UTF-8. Programs that copy text normally offer plain text as well; a program or web page
  that offers only such a format is not covered.
- For a short moment after each copy the original is on the clipboard. A clipboard manager
  with a history may record it; its history should be paused or switched off while a session
  is used. Session mode prevents accidental pasting and does not protect against other
  programs on the same machine.
- Copying a part of an already obfuscated text obfuscates that part again. Copying one of
  the last four texts that the session wrote to the clipboard, as a whole, leaves the text
  as it is; the session writes it again as plain text, so that the formatting of the
  program it was copied from is dropped. A text without anything to replace counts too:
  after the session has written the label of a link such as `Dashboard`, a later copy of
  a link with that label is such a copy while the label is among the last four texts.
- A clipboard manager or selection synchroniser that takes the clipboard back after every
  change could make the session write without end. To tell the rounds apart, the session
  reads every format the program offers besides the plain text, for at most one second in
  all, and keeps a hash of it in memory. Then:
  - A copied text that the session has not written itself is always obfuscated and written
    as plain text.
  - One of the session's texts offered back with the same formats as the time before is
    written again three times in a row at most: four writes for one copy.
  - One offered back with other formats each time, or with formats that cannot be read
    (no answer within the second, too many or too large), is written again 16 times in a
    row at most: 17 writes for one copy.
  - After that the program keeps the clipboard with whatever it offers, its own formats
    included. A program that offers back what it read from the session offers plain text
    only.
- The same limits apply to a person who copies a text that the session leaves as it is (a
  text without anything to replace, or an obfuscated text). Copying it with exactly the
  same formatting, such as the same link from the same page, a fifth time in a row leaves
  that formatting on the clipboard, and with it whatever the formatting carries beyond the
  visible text, such as the target of a link. A copy with other formatting, such as
  another link with the same label, is written again as plain text up to the 17th copy in
  a row; the 18th keeps its formatting. Copying other text in between, not a file or an
  image, starts both counts again.
- A copied text that cannot be replaced is cleared from the clipboard, and a notification
  says so. A text that cannot be read in time is cleared and reported like every other
  failure: the program offers text and does not deliver it within a few seconds. A very
  large copy from a slow program can end that way.
- Linux with X11 only. Under Wayland, on macOS, or without `DISPLAY`, `run` exits with
  status 1 and names the reason.
- Session mode needs a local X display (`DISPLAY` of the form `:0`, `:0.0`, `unix:0` or
  `unix:0.0`). A display with a host part, such as the forwarded display of `ssh -X`
  (`localhost:10.0`), would be reached over the network and is refused: `run` exits with
  status 1. The session watches the clipboard over the Unix socket of the display only.
  Reading and writing the clipboard, in session mode as in `sagiri` and `sagiri-cli`,
  follows `DISPLAY` as it is set: there a display with a host part is reached over the
  network, and for `:0` the X library falls back to TCP on `localhost` if the Unix socket
  cannot be reached at that moment.

On X11 a middle click pastes the PRIMARY selection, which is the text currently selected
with the mouse, not the clipboard. During a session a middle click therefore still pastes
the original. With `primary = "mirror"` in `[session]`, every text that the session writes
to the clipboard is written to PRIMARY as well, so after a copy both the paste shortcut and
a middle click give the obfuscated text. If PRIMARY cannot be written, the clipboard keeps
its obfuscated text and a notification says that a middle click may paste something else.
Two limits remain:

- Text that is selected but not copied is still pasted unchanged by a middle click.
- After a copy, the application that the text was copied from loses its visible selection,
  because PRIMARY now belongs to Sagiri.

`primary = "watch"` is experimental. Its costs come first:

- As soon as a selection is replaced, the application loses its visible selection: the
  highlight disappears.
- In terminals and other programs that copy "the current selection", a copy shortcut
  pressed after that copies nothing. With watch mode, select and middle-click; do not
  select and then copy.
- Selections made with the keyboard may be replaced before they are complete.
- The mode is experimental and may change or be removed.

With `primary = "watch"` in `[session]`, the session replaces the selected text itself, so
that selecting text with the mouse and middle-clicking somewhere else pastes the obfuscated
text without a copy in between. The selection is replaced once it has stopped changing:
150 ms after the last change while neither mouse button 1 nor Shift is held, and at the
latest 30 s after the selection started, even during a drag. Starting a session also
replaces what PRIMARY holds at that moment. In watch mode nothing is mirrored from the
clipboard to PRIMARY. If PRIMARY cannot be written, it is cleared and the clipboard is left
as it is.

How applications behaved in a test on X11 without a window manager (a Qt application was
not tested):

- xterm: the highlight disappears. xterm takes the selection when the button is released,
  so a drag is never interrupted.
- GTK3 (mousepad): the highlight disappears. GTK takes PRIMARY during the drag, but holding
  the button prevents the replacement; a 3 s drag over three lines was complete.
- Firefox: the highlight stays. Firefox takes the selection when the button is released, so
  a drag is not interrupted.

The session process shows a desktop notification when the session starts or stops, when a
selection cannot be replaced, and when the connection to the display is lost. Notifications
are shown through `notify-send` (package `libnotify` on Arch Linux). If `notify-send` is
missing, `run` prints one warning and keeps running without notifications. `notify = false`
in `[session]` switches them off. The same messages always go to the standard error of
`sagiri-session run` as well. Notifications never contain copied text.

The session process also puts an icon into the system tray. It shows three bars, like lines
of text: thin and grey while no session is active, thick and green, like redacted lines,
while one is. A click with the left mouse button on the icon switches the session on or
off, like the hotkey.

- The icon appears in trays that speak the XEmbed tray protocol: i3bar, polybar, the Xfce
  and Plasma panels, stalonetray, trayer. A desktop without such a tray (GNOME Shell
  without an extension, for example) shows no icon, and nothing else changes.
- A tray that starts after the session process, or restarts, gets the icon as well.
- A click with the right mouse button on the icon opens a menu. Its first line shows the
  version of the running session process, which after an update may still be the old one.
  The next click anywhere closes the menu. `sagiri-session quit` ends the session process.
- `tray = false` in `[session]` switches the icon off.

### Starting with systemd

On Linux, `make install` and the Arch package install the systemd user unit
`sagiri-session.service`. It runs `sagiri-session run` with the defaults, restarts it after
a failure and stops it at logout. The unit switches core dumps off and allows only Unix
sockets. A `sagiri-session run` started directly from the window manager config has
neither; `ulimit -c 0` in its start line is the equivalent for core dumps.

The Linux archive of a release contains the unit as
`lib/systemd/user/sagiri-session.service`, with `ExecStart=/usr/local/bin/sagiri-session run`.
It is copied to `~/.config/systemd/user/` (one user) or `/etc/systemd/user/` (all users);
with the binaries in another directory, `ExecStart=` in the copy is changed to match. Then
`systemctl --user daemon-reload` loads it:

```
install -Dm644 sagiri-<version>-<target>/lib/systemd/user/sagiri-session.service \
    ~/.config/systemd/user/sagiri-session.service
systemctl --user daemon-reload
```

Enabling and starting it:

```
systemctl --user enable --now sagiri-session.service
```

`systemctl --user disable --now sagiri-session.service` stops and disables it again.

After `make install`, `systemctl --user daemon-reload` loads the new or changed unit, and
`systemctl --user restart sagiri-session.service` replaces a session process that is
already running. Until the reload, systemd keeps the unit it loaded before, which can be the
one of the Arch package in `/usr/lib/systemd/user` with `ExecStart=/usr/bin/sagiri-session`.
`make install` prints these commands.

- The unit is started by `graphical-session.target`. In an X session that never reaches
  that target (plain i3 started from a display manager, for example) the fragment
  `/etc/X11/xinit/xinitrc.d/90-sagiri-session.sh` starts it; the display manager or
  `xinitrc` sources that directory when the X session starts. Both only start an enabled
  unit: the fragment does nothing for a user who did not enable it.
- The fragment is installed by `make install` with `PREFIX` `/usr` or `/usr/local`, and by
  the Arch package from the first release that contains it. It is not there, or not read,
  after an install into the home directory, on a system whose X session start-up does not
  source `/etc/X11/xinit/xinitrc.d` (Debian and Ubuntu, for example), and with a
  `~/.xinitrc` that does not source it. There the window manager starts the unit from its
  config instead:

  ```
  exec --no-startup-id systemctl --user start sagiri-session.service
  ```

- The user manager needs `DISPLAY` and `XAUTHORITY` in its environment. Most distributions
  import them at X start-up. Where they are missing, this line in the session start-up
  imports them:

  ```
  dbus-update-activation-environment --systemd DISPLAY XAUTHORITY
  ```

  Without `DISPLAY`, or with `WAYLAND_DISPLAY` set, the unit is skipped and not started.
- The unit replaces the line `exec --no-startup-id sagiri-session run`. With both in place
  the second process finds the first one running and exits with an error. The `bindsym`
  line for `sagiri-session toggle` stays.
- After a change of the config file or of the keyboard layout:
  `systemctl --user restart sagiri-session.service`.
- To start a session at login, a drop-in created with
  `systemctl --user edit sagiri-session.service` clears `ExecStart=` and sets it again with
  `--active` (the path is the one in the installed unit, `systemctl --user cat
  sagiri-session.service` shows it):

  ```ini
  [Service]
  ExecStart=
  ExecStart=/usr/bin/sagiri-session run --active
  ```

- `journalctl --user -u sagiri-session.service` shows the messages of the process. They
  never contain copied text.

A wrong `hotkey`, a combination that is already grabbed, or a second session process makes
the process exit with status 1. systemd restarts it 2 s after each failure, at most five
starts within 30 s, and then leaves the unit in the state `failed`; the journal names the
reason. The limit also applies to manual starts, so after the cause is fixed the counter is
cleared first:

```
systemctl --user reset-failed sagiri-session.service
systemctl --user restart sagiri-session.service
```

If the unit is not running:

- It is a user unit. Every command needs `--user`; a plain `systemctl start
  sagiri-session.service` asks the system manager, which does not find it.
- `systemctl --user status sagiri-session.service` tells the cases apart:
  - `inactive (dead)` with no condition named: nothing asked for the start. The unit is not
    enabled, or the session neither reached `graphical-session.target` nor sourced the
    fragment.
  - a failed condition (`ConditionEnvironment=DISPLAY` or `!WAYLAND_DISPLAY`): `DISPLAY` is
    missing from the environment of the user manager, or `WAYLAND_DISPLAY` is set.
  - `failed`: the process exited with an error; the journal names the reason.

The i3 lines above remain the way to start session mode without systemd.

## Configuration

An optional TOML file teaches Sagiri what it cannot detect on its own. The location is the
first of:

1. `--config <PATH>`
2. the `SAGIRI_CONFIG` environment variable, if set and not empty
3. `$XDG_CONFIG_HOME/sagiri/config.toml` (default `~/.config/sagiri/config.toml`)

A path given by flag or environment variable must exist. A missing file at the XDG path
means that all defaults apply. The same holds if the default location cannot be
determined because neither `XDG_CONFIG_HOME` nor `HOME` is usable.

```toml
# Values that are never replaced.
allow = ["intranet.acme.com", "*.github.com", "10.20.0.0/16", "192.0.2.7"]

# Literal terms that are always replaced.
terms = ["Acme Corp", "Project Falcon"]

# Rules are on unless switched off here.
[rules]
phone = false

# The identifier formats to run. Without this table: the formats on by default
# (ch_ahv, nl_bsn, fr_nir). A list replaces them: here the SSN is added.
[identifiers]
enabled = ["ch_ahv", "nl_bsn", "fr_nir", "us_ssn"]
```

- `allow` entries are exact values (case-insensitive; IP addresses compare as addresses),
  subdomain wildcards (`*.github.com` matches `api.github.com` but not `github.com`), or IP
  networks in CIDR notation. An allowed value is checked as a whole: `github.com` keeps
  `https://github.com/org/repo` but not `api.github.com`. In an email address an allowed
  domain is kept and the local part is still replaced. A wildcard or a network covers
  only a hostname or an IP address, also as the host of a URL or the domain of an email
  address; the userinfo, path, query and fragment of the URL and the local part of the
  address are still replaced. A query value that is an allowed value as a whole is kept.
  An address that an exact entry or a network covers is also kept inside a hostname, with
  a key under `sagiri/v2`: with `10.20.0.0/16`, `ip-10-20-30-40.ec2.internal` keeps
  `10-20-30-40` and the rest of the name is replaced.
- `terms` are matched literally, ignoring case, as whole words. They need at least two
  and at most 1000 characters.
- `[rules]` accepts `term`, `url`, `email`, `ipv4`, `ipv6`, `hostname`, `payment_card`,
  `iban`, `phone` and `identifier`. `identifier = false` switches off every identifier
  format.
- `[identifiers] enabled` lists the identifier formats to run: `ch_ahv` (the Swiss AHV
  number), `nl_bsn` (the Dutch BSN) and `fr_nir` (the French NIR), on by default, and
  `us_ssn` (the US social security number) and `uk_nino` (the UK National Insurance
  number), off by default. Without the key, the formats that are on by default run; an
  empty list runs none. The SSN is off by default because it has no check digit: any
  `ddd-dd-dddd` with valid fields matches, which also covers some order and reference
  numbers. The National Insurance number has no check character either. An unknown name is
  an error that names its position, such as `identifiers.enabled[0]`.
- `[[identifiers.custom]]` describes a custom identifier format, such as an employee,
  customer, contract or asset number (see below).
- Unknown keys are errors, so that a typo does not silently disable protection.

### Custom identifier formats

Each `[[identifiers.custom]]` table adds one format. Custom formats run whenever
`[rules] identifier` is on; `[identifiers] enabled` applies to the built-in formats only.

```toml
[[identifiers.custom]]
id = "acme_employee"      # a-z, 0-9 and _, at most 32 characters; unique
pattern = "EMP-######"    # the shape of a value, see below
separators = ["-", ""]    # optional: what may stand between the groups
checksum = "luhn"         # optional: "none" (default), "gs1_mod10" or "luhn"
keep = 0                  # optional: leading replaced positions kept as they are
keywords = []             # optional: words before a contiguous value without a checksum
```

With this table, `EMP-123455` and `EMP123455` are replaced, by `EMP-002964` and
`EMP002964` with the test key. `EMP-123456` stays, since its last digit is not the Luhn
check digit.

- `pattern` has one character per position of a value, at most 64 characters:
  - `#` is a digit, `A` a letter, `?` a letter or digit. The replacement draws these
    positions anew, and the pattern needs at least 6 of them.
  - Any other ASCII letter or digit is a literal and stays as it is, in either case:
    `EMP` stays `EMP`. `\A` is the literal letter `A`; `\` before anything else is an
    error.
  - A space, `-`, `.` or `/` separates two groups: `"756.####.####.##"` has the groups
    3-4-4-2. One pattern uses one kind of these characters, not at its start or end and
    not two in a row. Any other character is an error.
- `separators` lists what a value may have between its groups: `"-"`, `"."`, `"/"`,
  `" "` (also a no-break space) or `""` for none. A value uses one of them throughout.
  When `separators` is omitted, it is the separator character of the pattern, or `""`
  for a pattern with one group.
- `checksum` names the check digit of the format. It needs a pattern of `#` and literals
  only, whose last digit is a `#`; that digit is the check digit and is recomputed in the
  replacement. Literal digits count for the checksum, literal letters do not.
- `keep` keeps the first positions of `#`, `A` or `?`, such as a site or department
  code. It has to leave at least one position to replace besides the check digit.
- Without a checksum, a value without separators is replaced only when one of
  `keywords` ends at most 16 characters before it, as a whole word in any case. With
  no keywords, only the separated form is replaced. A format without a checksum whose
  values can only stand without separators (a pattern with one group, or
  `separators = [""]`) needs at least one keyword; without one it is an error, since it
  would never replace anything.
- An error names the entry and the key, such as `identifiers.custom[2].pattern`, never
  the value.

A pattern without a checksum and with few literals, such as `"######"` with a keyword
or `"###-###"`, also matches unrelated numbers, which are then replaced as well. A
checksum and a literal prefix keep a pattern narrow. The replacement of a custom format
differs from that of a built-in format for the same value, and a value that a built-in
format matches gets the replacement of the built-in format.

### Session settings

The `[session]` table is read by `sagiri-session` only. It has no effect on `sagiri` and
`sagiri-cli`.

```toml
[session]
hotkey = "ctrl+alt+o"
primary = "mirror"
notify = true
tray = true
```

- `hotkey` (default: none) is a key combination that `sagiri-session` grabs to switch the
  session on and off (X11 only). Parts are joined with `+`; case and spaces around a part
  do not matter, so `Ctrl + Alt + O` is the same as `ctrl+alt+o`.
  - Modifiers: `ctrl` (or `control`), `alt`, `shift`, `super` (or `win`). At least one of
    `ctrl`, `alt` or `super` is required.
  - Exactly one key: a letter `a` to `z`, a digit `0` to `9`, `f1` to `f12`, `insert` or
    `pause`. Keys that need Shift or AltGr on the current keyboard layout cannot be used.
  - A wrong value makes `sagiri-session run` exit with status 1 on every platform, before
    the display is checked. A combination already used by the window manager cannot be
    grabbed and also ends `run` with a message. After a change of the keyboard layout,
    `sagiri-session run` has to be restarted. The `toggle` command keeps working either
    way.
- `primary` (default: `"off"`) sets how the PRIMARY selection is treated: `"off"`,
  `"mirror"` or `"watch"`.
  - `"off"` leaves PRIMARY alone; a middle click after a copy pastes the original selection.
  - `"mirror"` writes every text that the session puts on the clipboard to PRIMARY too, so
    that a middle click after a copy pastes the obfuscated text. Text that is selected but
    not copied is still pasted unchanged by a middle click. After a copy, the application
    that the text was copied from loses its visible selection, because PRIMARY now belongs
    to Sagiri.
  - `"watch"` (experimental) replaces selected text on PRIMARY itself, without a copy.
    The selection loses its highlight and can no longer be copied afterwards; see
    [Session mode](#session-mode) for all costs.
- `notify` (default: `true`) switches desktop notifications on or off.
- `tray` (default: `true`) switches the tray icon on or off (X11 only).

Warning: the config file contains the sensitive terms in plain text. Do not share it and do
not commit it to a repository. A config file with terms should have mode 0600
(`chmod 600 ~/.config/sagiri/config.toml`); if group or others have any access to it,
every binary prints a warning that names the file before it starts, and still uses the
file.

## Checks

```
scripts/check.sh
```

This runs rustfmt, clippy with warnings as errors, and all tests, including the examples in
the documentation of `sagiri-core`. It also builds that documentation with warnings as errors;
`cargo doc -p sagiri-core --no-deps --open` shows it. The test
`crates/sagiri-core/tests/doc_examples.rs` fails for a public function of `sagiri-core`
without an example in its doc comment. CI runs `scripts/check.sh` on Linux and macOS.

Before clippy, `scripts/check.sh` runs `cargo fetch --locked`, which downloads the crates
of every target named in `Cargo.lock` once, and then `scripts/check-deps.sh`. That script
reads the dependency tree offline (`cargo tree --locked --offline`) and exits 1, naming
the crate, if `x11rb` has its feature `allow-unsafe-code`, if `x11rb` or `signal-hook`
appears in more than one version, if `rand` is a normal dependency of `sagiri-core`, or if
`sagiri` depends, through normal or build dependencies, directly or transitively, on a
crate of the deny list in the script: crates for HTTP, TLS, DNS and async runtimes such
as `reqwest`, `rustls` and `tokio`. Cargo unifies features across the tree, so a
dependency update could turn one of these on without any test failing. The deny list
catches the common crates; it does not prove that Sagiri opens no connection. The
compiler is pinned too: `rust-toolchain.toml` names a Rust version, which rustup installs
on first use.

`scripts/x11-test.sh` runs the X11 integration tests of session mode on Linux. They start
the real `sagiri-session` against a virtual X server and check clipboard replacement, the
hotkey and the tray icon. The script needs `xvfb-run`, which comes with the X server's Xvfb package,
`xdotool`, `xclip` and `xsel`; it exits 2 if one of them is missing. It unsets
`WAYLAND_DISPLAY`, so it also works from a Wayland session. The tests refuse to run unless
the script has set `SAGIRI_X11_TEST`, so that `cargo test -- --ignored` never takes over the
real clipboard or keyboard. The script is not part of `scripts/check.sh` and does not run in
CI, so it has to be run by hand.

`scripts/audit.sh` (or `make audit`) checks the built binaries against the RustSec
advisory database. Without arguments it builds `sagiri`, `sagiri-cli` and `sagiri-session`
in release mode with `cargo auditable`, through `make release CARGO='cargo auditable'`, and
then runs `cargo audit bin` on them. `cargo auditable` embeds the list of linked crates in
each binary, so the check covers exactly what is in the binary: development dependencies
and crates for other platforms do not count. With arguments, the script audits the
binaries at the given paths and builds nothing.

The script needs two tools; `cargo-auditable` only when it builds. Both are installed
with:

```
cargo install --locked cargo-audit cargo-auditable
```

The versions CI uses are the `_VERSION` variables at the top of
`.github/workflows/audit.yml`; appending `@<version>` to each name installs the same ones.

It needs network access, because it downloads the advisory database. Exit status:

- 0: no binary has a known vulnerability.
- 1: at least one binary has a known vulnerability.
- 2: `cargo-audit` is missing, `cargo-auditable` is missing and the script has to build
  (no arguments), or an argument is not a file.
- 3: the check is incomplete, for example because a binary was built without
  `cargo auditable` or the database could not be fetched.

Advisories of the kinds "unmaintained" and "yanked" are printed as warnings and do not
change the exit status.

Its result changes when a new advisory is published, so it is not part of
`scripts/check.sh`. CI runs it on Linux and macOS once a day, on every push to `master` and
on pull requests that change `Cargo.lock`, a `Cargo.toml`, the Makefile, the script or its
workflow (`.github/workflows/audit.yml`).

## Releasing

A release is one step: create the tag `v<version>` on a commit of `master` and push it. The
version is higher than the one in `Cargo.toml`.

```
git tag v<version>
git push origin v<version>
```

The tag starts `.github/workflows/release.yml`:

- It checks the tag (`scripts/release-tag-check.sh <tag>`).
- It sets the workspace version in its checkout to the version of the tag
  (`scripts/set-version.sh <version>`). That changes the version line of `Cargo.toml` and
  the two workspace entries of `Cargo.lock`, and nothing else.
- It runs `scripts/check.sh`, builds the three archives natively on Linux x86_64, Linux
  arm64 and macOS arm64 with `cargo auditable`, checks the binaries with
  `scripts/audit.sh`, attests the build provenance of each archive and publishes the
  release with the archives, the PKGBUILD and `SHA256SUMS`. The PKGBUILD is rendered from
  `packaging/arch/PKGBUILD` of the tagged commit and the checksums of the archives of the
  same run (`scripts/release-pkgbuild.sh`) and attested like the archives; `SHA256SUMS`
  lists it too. Before anything is published, the job `pkgbuild-check` builds the package
  from the PKGBUILD and the x86_64 archive of the run with `makepkg`, in an Arch Linux
  container without network: the pinned checksum, `check()` and `package()` must pass,
  and the binaries of the package must be those of the archive. Before the draft release
  is created, the workflow checks that the PKGBUILD names the version of the tag and the
  checksums of its two Linux archives.
- After the release is published, the job `record` commits the version and the PKGBUILD
  of the release to `master` as `github-actions[bot]`, with the message
  `Set the version to <version>`. It writes them with `scripts/release-record.sh`, which
  takes the two checksums of the PKGBUILD from the published `SHA256SUMS`. They come from
  the run that built and attested the archives, not from a copy by hand.

A manual run (`workflow_dispatch`) is a dry run: it builds the same archives as workflow
artifacts and publishes nothing. Started from a tag, it builds what the release of that
tag would build; started from a branch, it builds the workspace version.

`Cargo.toml` on `master` names the last recorded release. At the tagged commit it names the
release before it, so building a release from its tag needs
`scripts/set-version.sh <version>` first.

Between the publication and the commit of `record` the PKGBUILD on `master` names the
release before it. The asset `PKGBUILD` of the release is right from the publication. If
`record` fails, run the job again, or download `SHA256SUMS` of the release, run
`scripts/release-record.sh <version> <path of SHA256SUMS>` and commit the result to
`master`.

The workflow fails unless the tag is `v` followed by a version `X.Y.Z` that is not lower
than the workspace version, and the tagged commit is on `master`
(`scripts/release-tag-check.sh <tag>`). `scripts/package.sh <target>` packs the release
binaries that are already built into `dist/`. `scripts/pkgbuild-check.sh <directory>` is
the check of `pkgbuild-check` on an Arch machine: `<directory>` holds a PKGBUILD, for
example one written by `scripts/release-pkgbuild.sh`, and the Linux archive it names for
the machine; the script builds the package in a temporary directory, installs nothing and
does not run as root.

With the repository setting for immutable releases enabled (Settings, General, Releases),
a published release cannot be changed or repeated: its tag and assets are fixed. A mistake
needs a new version. Without the setting, anyone with write access to the repository can
change the assets of a published release, and its tag too unless a ruleset protects the
tag.

## Dependency updates

Renovate, as the hosted Mend Renovate GitHub App, opens one pull request per update. Its
configuration is `.github/renovate.json5`. It covers the crates in the `Cargo.toml` files
and `Cargo.lock`, the actions in the workflows, which stay pinned to a commit SHA, the
`*_VERSION` variables in the workflows, each of which has a `# renovate:` comment line above
it that names the crate, and the Rust version in `rust-toolchain.toml`. It does not cover
the container image `archlinux:base-devel` of the release workflow, which is pinned by
digest in the variable `ARCHLINUX_IMAGE`; a person updates the digest and the comment
above it with the tag and the date.

- A patch update of any version, and a minor update of a version from 1.0 on (`4.6` to
  `4.7`), gets its pull request seven days after the release. Before that, Renovate creates
  neither a branch nor a pull request. Renovate merges the pull request itself once all
  checks on it have passed, except for `psl` and `psl-types`, see below.
- A major update, and a minor update of a `0.x` version (`0.30` to `0.31`, which Cargo
  treats as incompatible), gets its pull request at once and is merged by a person.
- Every other kind of update, for example a new commit SHA for an unchanged action
  version, also gets its pull request at once and is merged by a person.

The checks include `scripts/check.sh`, and with it the golden vector tests, and the audit
for pull requests that change `Cargo.lock`. The golden vector tests catch an update that
changes a derivation: such an update changes their output and fails them. They do not
catch a change of the public suffix list, because they pin only a handful of suffixes. An
update of `psl`, which carries the list, can change which names are detected and where
the kept suffix of a hostname begins. Updates of `psl` and `psl-types` are therefore merged
by a person, even patch updates; their pull requests carry a note saying so, and the
release notes mention a list update. The test `psl_version_is_recorded` fails on every new
version of `psl` until the person who merges records it. A toolchain update can change
detection as well: the rules use the letter and digit classes of `std`, whose tables
follow one Unicode version. The test `unicode_version_is_recorded` fails on every Rust
release that brings a new Unicode version, so a person checks such an update, mentions it
in the release notes and records the new version; a release that leaves Unicode alone is
merged like any other update. A pull request with a failing check is not merged
automatically and stays open for a person. Such a pull request is never fixed by changing
a golden vector.

A version in `Cargo.toml` is raised together with `Cargo.lock`. Lock file maintenance is
off. The Dependency Dashboard issue lists the updates that are waiting for their seven
days. The pull requests for `x11rb` and `signal-hook` carry a note: `cargo tree -p sagiri
-i <crate>` must show one version after the update. The note is not the only guard:
`scripts/check-deps.sh`, part of `scripts/check.sh`, fails any pull request that brings in
a second version of either crate, so an automerged one cannot be merged either.

## More

- `PLAN.md`: how the MVP is planned.
- `tickets/README.md`: shared rules, architecture and the ticket index.

## License

Sagiri is licensed under either of the following, at the user's choice:

- Apache License, Version 2.0 (`LICENSE-APACHE`)
- MIT license (`LICENSE-MIT`)
