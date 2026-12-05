# Sagiri tickets

Sagiri obfuscates pasted text. It finds sensitive values (IP addresses, URLs, hostnames,
email addresses, card numbers, IBANs, phone numbers, user-defined terms) and replaces each
with a realistic-looking fake value. The same original always gets the same replacement,
across pastes and across sessions.

Read this file before starting any ticket. It holds everything the tickets share.

## How tickets work

- One file per ticket: `NNNN-slug.md`. The id is the four digits.
- Front matter: `id`, `title`, `status` (`todo` | `in-progress` | `done`), `depends_on`.
- A ticket may start once every ticket in its `depends_on` is merged into `master`.
- Work happens on a branch named `ticket/NNNN`, cut from `master` (the default branch).
- The implementer builds exactly what **Scope** lists, nothing from **Out of scope**, and
  sets `status: done` in the final commit.
- The reviewer checks the branch against **Acceptance criteria** and the definition of done
  below.
- If a ticket contradicts this README, or something pinned here cannot work, stop and report
  it. Do not guess, and do not edit other tickets.
- `/ticket NNNN` runs a ticket end to end: implementer, reviewer, up to two fix rounds, then
  an offer to merge into `master`. It is defined in `.claude/skills/ticket/SKILL.md`; the
  two agents are defined in `.claude/agents/`.

## Index

| ID | Title | Depends on |
|---|---|---|
| [0001](0001-project-scaffolding.md) | Project scaffolding | – |
| [0002](0002-pseudonymization-primitives.md) | Keyed pseudonymization primitives and key file | 0001 |
| [0003](0003-detection-engine.md) | Detection and replacement engine | 0002 |
| [0004](0004-ip-address-rule.md) | IP address rules (IPv4 + IPv6) | 0003 |
| [0005](0005-filter-mode.md) | Filter mode: stdin to stdout | 0004 |
| [0006](0006-hostname-url-rules.md) | Hostname and URL rules | 0003, 0004 |
| [0007](0007-email-rule.md) | Email address rule | 0006 |
| [0008](0008-payment-card-iban-rules.md) | Payment card and IBAN rules | 0003 |
| [0009](0009-phone-number-rule.md) | Phone number rule | 0003 |
| [0010](0010-tui-paste-obfuscate-copy.md) | TUI: paste, obfuscate, copy | 0005 |
| [0011](0011-tui-findings-review.md) | TUI: findings review | 0010 |
| [0012](0012-config-file.md) | Config file | 0005, 0007 |
| [0013](0013-ci-workflow.md) | CI workflow | 0001 |
| [0014](0014-library-target-shared-clipboard.md) | Library target and shared clipboard module | – |
| [0015](0015-selection-aware-clipboard.md) | Selection-aware clipboard | 0014 |
| [0016](0016-cli-selectable-input.md) | `sagiri-cli`: selectable input | 0015 |
| [0017](0017-cli-clipboard-output.md) | `sagiri-cli`: clipboard output | 0016 |
| [0018](0018-session-settings-runtime-dir.md) | Session settings and runtime directory | 0014 |
| [0019](0019-session-core.md) | Session core | 0015 |
| [0020](0020-session-control-channel.md) | Control channel and `sagiri-session` | 0018, 0019 |
| [0021](0021-x11-clipboard-watcher.md) | X11 clipboard watcher | 0020 |
| [0022](0022-desktop-notifications.md) | Desktop notifications | 0020 |
| [0023](0023-x11-global-hotkey.md) | X11 global hotkey | 0021 |
| [0024](0024-primary-mirror.md) | PRIMARY mirror | 0020 |
| [0025](0025-primary-watch.md) | PRIMARY watch (experimental) | 0021, 0024 |
| [0026](0026-xvfb-integration-script.md) | Xvfb integration script | 0023 |
| [0027](0027-makefile.md) | Makefile | 0016, 0020 |
| [0028](0028-license.md) | License | – |
| [0029](0029-pkgbuild.md) | PKGBUILD | 0027, 0028 |
| [0030](0030-rules-not-a-table.md) | Reject a `rules` value that is not a table | 0018 |
| [0031](0031-image-owner-answers-text-request.md) | Leave an image alone when its owner answers a text request with other data | 0021 |
| [0032](0032-flaky-stale-socket-test.md) | Make `stale_socket_is_replaced` independent of tests that start processes | 0022 |
| [0033](0033-systemd-user-unit.md) | systemd user unit for `sagiri-session` | 0027, 0029 |
| [0034](0034-binary-vulnerability-check.md) | Vulnerability check of the built binaries | 0013, 0027 |
| [0035](0035-release-workflow.md) | Release workflow with immutable releases | 0028, 0033, 0034 |
| [0036](0036-renovate.md) | Renovate with automerge rules | 0013, 0034, 0035 |
| [0037](0037-core-api-docs.md) | Documented `sagiri-core` API with testable examples | – |
| [0038](0038-overlong-term-panics.md) | Reject a term that is too long instead of panicking | 0012, 0037 |
| [0039](0039-system-tray-icon.md) | System tray icon | 0022, 0023 |
| [0040](0040-own-write-by-ownership.md) | Recognise the session's own write by ownership, not by text | 0019, 0021 |
| [0041](0041-timed-out-read-fails-closed.md) | Treat a text read that times out as a failure | 0015, 0031 |
| [0042](0042-wildcard-allow-only-for-hosts.md) | Apply wildcard and network allow entries to hostnames and addresses only | 0012 |
| [0043](0043-linear-url-and-hostname-rules.md) | Make the URL and hostname rules linear in the length of the input | 0006 |
| [0044](0044-url-ends-at-field-separator.md) | End a URL's host at characters that cannot be part of it | 0006 |
| [0045](0045-percent-encoded-values.md) | Detect email addresses and IP addresses next to percent escapes | 0006, 0007 |
| [0046](0046-ip-addresses-in-tool-output.md) | Detect IP addresses in the formats of common tools | 0004 |
| [0047](0047-card-number-in-csv.md) | Detect a card number between commas | 0008 |
| [0048](0048-readme-kept-and-not-replaced.md) | State in the README what each kind keeps and what is not replaced | – |
| [0049](0049-hostname-with-file-name-tail.md) | Detect a hostname or email address that is followed by a file-name tail | 0006, 0007 |
| [0050](0050-rich-only-text-in-session-mode.md) | Document that text offered only in a rich or legacy format is left untouched | 0021 |
| [0051](0051-psl-updates-merged-by-a-person.md) | Let a person merge updates of the public suffix list | 0036 |
| [0052](0052-unknown-last-label-of-url-host.md) | Replace the last label of a URL host that is no known suffix | 0071 |
| [0053](0053-query-part-without-value.md) | Run the other rules on a query part without a value | 0006 |
| [0054](0054-nesting-limit-keeps-nothing.md) | Do not return a fragment unchanged at the nesting limit | 0003 |
| [0055](0055-no-break-space-as-separator.md) | Accept a no-break space between the groups of a number | 0008, 0009 |
| [0056](0056-config-file-permissions.md) | Warn about a config file that group or others can read | 0012 |
| [0057](0057-config-error-echoes-key.md) | Do not echo an unknown config key as it was typed | 0012 |
| [0058](0058-debug-of-config-and-action.md) | Hand-written Debug for Config and for the paste action | 0011, 0012 |
| [0059](0059-tui-display-hardening.md) | Sanitize every line the review screen draws, and test the panic hook | 0011 |
| [0060](0060-x11-connection-is-local.md) | Refuse an X display that is reached over TCP in session mode | 0021 |
| [0061](0061-control-socket-directory.md) | Refuse a control socket in a directory that others can enter | 0020 |
| [0062](0062-systemd-unit-hardening.md) | Harden the systemd user unit | 0033 |
| [0063](0063-pinned-toolchain-and-dependency-checks.md) | Pin the Rust toolchain and check the dependency invariants | 0036 |
| [0064](0064-readme-release-verification.md) | Make the documented release verification check what the README says | 0035 |
| [0065](0065-filter-tests-ignore-real-config.md) | Keep the filter tests away from a real config file | 0012 |
| [0066](0066-fictional-reference-address.md) | Use a documentation address as the reference example | 0004 |
| [0067](0067-relative-home-is-ignored.md) | Ignore a relative HOME when resolving paths | 0002 |
| [0068](0068-small-detection-edges.md) | Three small detection edges of the URL and hostname rules | 0006 |
| [0069](0069-arboard-without-image-support.md) | Build arboard without image support | 0015 |
| [0070](0070-ip-address-inside-hostname.md) | Replace an IP address inside a hostname as that address | 0071 |
| [0071](0071-second-scheme-label.md) | A second scheme label next to sagiri/v1 | – |
| [0072](0072-bound-rewrites-of-own-output.md) | Bound the rewrites of Sagiri's own output that other programs copy back | 0040 |
| [0073](0073-query-in-field-after-cut-url.md) | Replace the query values in the field after a cut URL | 0044 |
| [0074](0074-linear-percent-encoded-email.md) | Make the percent-encoded email detection linear, and keep never-replaced addresses after an escape | 0045 |
| [0075](0075-underscore-in-host-label.md) | Accept an underscore in a host label under sagiri/v2 | 0068, 0071 |
| [0076](0076-address-under-wildcard-suffix.md) | Replace an IP address in a name that is only a wildcard public suffix | 0070 |
| [0077](0077-term-priority-over-names.md) | Give configured terms priority over names that overlap them | 0075 |
| [0078](0078-wildcard-suffix-under-ambiguous-tld.md) | Detect a bare name below a wildcard suffix under an ambiguous top-level domain | 0076 |
| [0079](0079-overlapping-terms.md) | Replace every byte of terms that overlap each other | 0077 |
| [0080](0080-term-overlapping-itself.md) | Find every occurrence of a term, also where it overlaps itself | 0079 |
| [0081](0081-makefile-target-platform.md) | Build and install all binaries for a given platform with the Makefile | 0027, 0033 |
| [0082](0082-pkgbuild-from-release.md) | PKGBUILD that packages the archive of a GitHub release | 0029, 0035, 0064, 0081 |
| [0083](0083-unit-starts-after-reboot.md) | Start the enabled systemd unit in an X session that never reaches graphical-session.target | 0033, 0062, 0081, 0082 |
| [0084](0084-release-version-from-tag.md) | Take the release version from the tag and record it on master | 0035, 0064, 0082 |
| [0085](0085-release-pkgbuild-script.md) | Render the PKGBUILD of a release with a script of its own | 0084 |
| [0086](0086-pkgbuild-release-asset.md) | Publish the PKGBUILD as an asset of each release | 0085 |
| [0087](0087-pkgbuild-checked-before-publication.md) | Build the package from the PKGBUILD before the release is published | 0086 |
| [0088](0088-tray-menu-with-version.md) | Menu on the tray icon that shows the version | 0039 |
| [0089](0089-core-docs-brought-up-to-date.md) | Bring the `sagiri-core` documentation up to date and test its examples | 0037, 0080 |
| [0090](0090-identifier-formats.md) | Identifier rule driven by format descriptions, with the Swiss AHV number and the US SSN | 0089 |
| [0091](0091-custom-identifier-formats.md) | Identifier formats of the user's own in the config | 0090 |
| [0092](0092-more-national-identifiers.md) | Built-in formats for the Dutch BSN, the French NIR and the UK National Insurance number | 0090 |

Order of the MVP tickets: 0001 → 0002 → 0003 are strictly sequential. After 0003, the
tickets 0004, 0008 and 0009 are independent of each other. After 0004, the tickets 0005 and
0006 are independent. Parallel rule tickets each add one line to `default_rules()`; expect a
trivial merge conflict there.

Order of the tickets from 0014 on:

- 0014 comes first. After it, 0015, 0018 and 0028 are independent of each other.
- After 0015, the tickets 0016 and 0019 are independent. 0017 follows 0016.
- 0020 needs 0018 and 0019.
- After 0020, the tickets 0021, 0022, 0024 and 0027 are independent.
- 0023, 0025 and 0026 run one after another: all three build on `session/x11.rs`.
- 0029 comes last of the tickets 0014 to 0029.
- 0030 needs only 0018 and is independent of every other ticket. It may run at any point
  after 0018.
- 0031 and 0032 are bug tickets found while running 0021 and 0022. They are independent of
  each other and of the tickets 0023 to 0029. 0031 can use the script of 0026 for its
  reproduction if that ticket is merged first.
- Milestones: the pure CLI is complete after 0017. Session mode works with a window-manager
  binding after 0021 and with its own hotkey after 0023.
- Expected trivial merge conflicts: module lines in `crates/sagiri/src/lib.rs`,
  `Cargo.toml` and `Cargo.lock`, and the user-facing `README.md`.

Order of the tickets from 0033 on:

- 0033, 0034 and 0037 are independent of each other and may run in any order.
- 0035 needs 0033 (the unit is part of the release archives) and 0034 (the release audits
  its binaries with the script of that ticket).
- 0036 comes last of the tickets 0033 to 0036, so that it covers every workflow.
- 0037 touches only `sagiri-core`, `scripts/check.sh` and two documentation lines.
- 0034, 0035 and 0036 can be written and checked locally, but their workflows only run
  once `master` is pushed to GitHub. Each ticket lists what can only be verified there.
- Expected trivial merge conflicts: the user-facing `README.md`, the `Makefile` and
  `CLAUDE.md`.
- 0038 is a bug ticket found while running 0037. It touches `rules/term.rs`, the tests of
  the config file and one line of the user-facing `README.md`, and is independent of the
  tickets 0033 to 0036.
- 0039 adds the tray icon of session mode. It touches the `[session]` table, the wiring of
  `sagiri-session run`, `tests/session_x11.rs` and the user-facing `README.md`, and is
  independent of the tickets 0033 to 0038.

Order of the tickets from 0040 on. They come from the security review of the whole
repository at commit `5feb6b7`
(`.claude/skills/sagiri-security-review/references/guarantees.md` holds its baseline):

- Each ticket is one finding of that review. The tickets are independent of each other
  unless a line here says otherwise.
- By severity: 0040 to 0049 are the high findings, 0050 to 0055 the medium ones, 0056 to
  0069 the low ones. 0070 and 0071 follow from decisions taken after the review.
- 0040 and 0041 change what session mode does on a copy and come first.
- 0071 introduces a second scheme label that the key file records. 0052 and 0070 change
  replacements for existing keys and wait for it.
- 0048 writes down limits that 0044 to 0047, 0049 and 0053 to 0055 narrow. Whichever is
  merged later adjusts the README section.
- 0060 comes before 0062: the unit then allows Unix sockets only.
- Several tickets touch the same file: `rules/url.rs` (0043, 0044, 0045, 0053, 0068),
  `rules/hostname.rs` (0043, 0049, 0052, 0068, 0070), `rules/ip.rs` (0045, 0046),
  `session/core.rs` and `clipboard.rs` (0040, 0041). They run one after another.
- 0072 is a bug ticket found while running 0040. It touches `session/core.rs` and
  `tests/session_x11.rs` and runs after 0041.
- 0073 is a bug ticket found while running 0044. It touches `rules/url.rs` and runs after
  the other tickets on that file (0045, 0053, 0068).
- 0074 is a bug ticket found while running 0045. It touches `rules/email.rs`, `rules/ip.rs`
  and `tests/cost.rs`, and runs before 0046.
- 0075 is the part of 0068 that changes `sagiri/v1` replacements. It touches `rule.rs`,
  `engine.rs` and `rules/hostname.rs`, runs after 0070 (same file), and should be merged
  before `sagiri/v2` is released.
- 0076 is a bug ticket found while running 0070. It touches `rules/hostname.rs` and runs
  after 0070, one at a time with 0075.
- 0077 is a bug ticket found while running 0075. It touches `engine.rs` and runs after 0075.
- 0078 is a bug ticket found while running 0076. It touches `rules/hostname.rs` and runs
  after 0076.
- 0079 is a bug ticket found while running 0077. It touches `engine.rs` and runs after
  0077.
- 0080 is a bug ticket found while running 0079. It touches `rules/term.rs` and runs after
  0079.
- Expected trivial merge conflicts: the user-facing `README.md` and `guarantees.md`.

Order of the tickets from 0081 on. They change packaging only, no Rust code, and are
independent of the tickets 0075 to 0080:

- 0081, 0082 and 0083 run one after another, in that order. All three touch the `Makefile`
  and the "Installing" section of the user-facing `README.md`.
- 0081 gives the `Makefile` a `TARGET` and moves the decision about the systemd unit from
  the building machine to the platform of the binaries. 0083 installs its file under the
  same condition.
- 0082 replaces the PKGBUILD of 0029. Its `package()` installs a directory `etc/` of the
  release archive, which 0083 then adds to the archive.
- 0082 needs network access and `makepkg`. The new file of 0083 reaches the Arch package
  with the first release after it, when `pkgver` is moved to that release.
- 0083 has manual checks that only the owner can do: a reboot and a new login.
- 0084 runs after 0083. It makes the tag the only place a release version is typed: the
  release workflow sets the workspace version from the tag and commits it, with the
  PKGBUILD of the release, to `master`. It touches `scripts/`, the release workflow, the
  comment of the PKGBUILD and the "Releasing" section of the user-facing `README.md`. Its
  workflow changes only run on GitHub, and the first release under it is a tag on a commit
  that contains it.

Order of the tickets from 0085 on. They make the PKGBUILD an asset of each release, change
no Rust code, and run one after another:

- 0085 moves the rendering of the PKGBUILD of one release out of
  `scripts/release-record.sh` into `scripts/release-pkgbuild.sh`. It is local: no workflow
  changes, nothing to verify on GitHub.
- 0086 adds the job `pkgbuild` to the release workflow. It renders the PKGBUILD from the
  tagged commit and the archives of the run, attests it and hands it to `publish`, which
  lists it in `SHA256SUMS` and uploads it to the draft. The first release with the asset
  is a tag on a commit that contains the ticket.
- 0087 adds the job `pkgbuild-check`, which builds the package from that PKGBUILD with
  `makepkg` in an Arch Linux container before `publish` starts. It brings the first
  container image into the workflows. The release has its asset without this ticket; with
  it, a PKGBUILD that does not build stops the release.
- 0086 and 0087 touch `.github/workflows/release.yml`, the "Releasing" section of the
  user-facing `README.md` and `guarantees.md`. Their workflow changes only run on GitHub.

Order of the tickets from 0088 on. The two are independent of each other and of the
tickets 0081 to 0087, and may run in any order:

- 0088 gives the tray icon of ticket 0039 a menu on a click with the right mouse button.
  Its first and only entry shows the version. It touches `session/tray.rs`,
  `session/x11_tray.rs`, `tests/session_x11.rs`, the "Session mode" section of the
  user-facing `README.md` and `guarantees.md`. Its X11 tests run under `scripts/x11-test.sh`
  only, and it has a manual check on a desktop with a tray.
- 0089 reads the documentation of `sagiri-core` against the code as it is after ticket
  0080, corrects it, and adds `tests/doc_examples.rs`, which fails for a public function
  without an example. It changes comment lines only in `crates/sagiri-core/src`, and one
  line each in `CLAUDE.md` and the "Checks" section of the user-facing `README.md`.
- Expected trivial merge conflict: the user-facing `README.md`.

Order of the tickets from 0090 on:

- 0090 adds `Kind::Identifier` and the rule `rules/ident.rs`, which reads format
  descriptions, with the Swiss AHV number and the US SSN as built-in formats. It follows
  0089 so that its new public items are checked by `tests/doc_examples.rs`.
- 0091 and 0092 both need 0090 and are independent of each other. Both touch
  `rules/ident.rs`, `golden_ident.rs`, the user-facing `README.md` and `guarantees.md`;
  expect merge conflicts there if they run in parallel.

This file already describes the state after all of these tickets (layout, pinned API, files,
crates, workflows). A ticket from 0014 on edits the user-facing `README.md` and `CLAUDE.md`
where its scope says so, and leaves this file alone.

## Definition of done (every ticket)

- `scripts/check.sh` passes (format, clippy with warnings as errors, all tests).
- New behaviour has tests; every acceptance criterion maps to a named test or a command.
- No pasted text, original value or key material is logged, printed in an error message or
  written to disk. Error messages name files, keys and positions, never content.
- Existing golden vectors are unchanged, unless the ticket says otherwise.
- No new `unsafe`. No dependency added that the ticket does not need.
- Test data is fictional: made-up names, documentation IP ranges, published test card
  numbers.
- Nothing that `scripts/check.sh` runs touches a real clipboard, a display server or a
  notification daemon. CI has none of them.
- Once ticket 0037 is merged: every public item of `sagiri-core` has a doc comment, and a
  new public entry point comes with an example that runs as a doc test. The rules for
  examples are in that ticket.

## Product decisions

- **Three binaries, one package.** They share the library target of `crates/sagiri` and the
  same key and config.
  - `sagiri`: the terminal UI, the primary interface. With a pipe on stdin it is a
    stdin-to-stdout filter, used for scripting and for end-to-end tests.
  - `sagiri-cli`: non-interactive. Input from stdin or a clipboard selection, output to
    stdout or a clipboard selection.
  - `sagiri-session`: session mode. A long-running process that, while a session is active,
    replaces copied text on the clipboard with its obfuscated form.
- **One-way.** Replacements are derived from a secret key. Sagiri never stores original
  values and has no restore feature.
- **Local only.** No network access at run time.
- **Unix only** (Linux, macOS). Windows is not a target.
- **Session mode is Linux with X11 only.** On Wayland and macOS `sagiri-session run` exits
  with a message saying so. `sagiri` and `sagiri-cli` work wherever the clipboard crate
  does.
- **Session mode rules**, the same for every way of starting a session:
  - Text is always written back as plain text. Rich formats such as HTML are dropped,
    because they can carry originals (link targets, for example).
  - File lists, images and other content without text are left untouched.
  - Starting a session also processes what is on the clipboard at that moment.
  - Fail closed: if the obfuscated text cannot be written, the selection is cleared and the
    user is told.
  - Between a copy and its replacement the original is on the clipboard for a short time,
    and a clipboard manager may record it. Session mode prevents accidental pasting. It is
    not a boundary against other software on the same machine. The user-facing README says
    this in plain words.

## Architecture

### Layout

```
Cargo.toml                    workspace
crates/sagiri-core/           library: detection and pseudonymization, no terminal I/O
  src/paths.rs                0002  XDG paths
  src/key.rs                  0002  secret key, key file
  src/pseudo.rs               0002  Pseudonymizer: stream, permute, mimic
  src/rule.rs                 0003  Kind, Rule, Context
  src/engine.rs               0003  Engine, Finding, render
  src/rules/mod.rs            0003  default_rules()
  src/rules/ip.rs             0004
  src/rules/hostname.rs       0006
  src/rules/url.rs            0006
  src/rules/email.rs          0007
  src/rules/card.rs           0008
  src/rules/iban.rs           0008
  src/rules/phone.rs          0009
  src/rules/term.rs           0012
  src/rules/ident.rs          0090  identifier formats; 0091 custom formats, 0092 more built-ins
  src/config.rs               0012  0018 adds the [session] table
  tests/doc_examples.rs       0089  every public function has an example
crates/sagiri/                library `sagiri` and three binaries
  src/lib.rs                  0014  the modules below, shared by all binaries
  src/main.rs                 0001  binary `sagiri`: clap; 0005 mode dispatch
  src/bin/sagiri-cli.rs       0016  binary `sagiri-cli`
  src/bin/sagiri-session.rs   0020  binary `sagiri-session`
  src/setup.rs                0005  build_engine(); 0018 load()
  src/filter.rs               0005
  src/clipboard.rs            0014  moved out of tui/; 0015 selections
  src/cli.rs                  0016, 0017  logic of `sagiri-cli`
  src/holder.rs               0017  keeps clipboard content alive after exit
  src/tui/                    0010, 0011
  src/session/mod.rs          0019
  src/session/core.rs         0019  Session, Event, run_loop; 0024 mirror
  src/session/notify.rs       0019  Notice, Notifier; 0020 stderr; 0022 notify-send
  src/session/tray.rs         0039  TrayState, TrayNotifier, icon, protocol helpers;
                                    0088 menu entries, layout, position
  src/session/control.rs      0020  socket protocol, single instance
  src/session/daemon.rs       0020  wires session, control, signals, backend
  src/session/backend.rs      0020  seam; 0021 detect(); 0039 starts the tray
  src/session/x11.rs          0021  watcher thread; 0023 key grab; 0025 PRIMARY
  src/session/x11_tray.rs     0039  tray thread: docks the icon, draws it, reports clicks;
                                    0088 opens, draws and closes the menu
  src/session/hotkey.rs       0023  hotkey parser and pure helpers
  src/session/settle.rs       0025  PRIMARY settle state machine
scripts/check.sh              0001  the quality gate; 0037 builds the core docs
scripts/x11-test.sh           0026  opt-in tests against a real X server (Xvfb)
scripts/audit.sh              0034  vulnerability check of the built binaries
scripts/package.sh            0035  release archive for one target; 0083 adds etc/
scripts/release-tag-check.sh  0035  tag check of the release workflow; 0084 accepts a
                                    tag from the workspace version up
scripts/set-version.sh        0084  sets the workspace version in Cargo.toml, Cargo.lock
scripts/release-record.sh     0084  version and PKGBUILD as master holds them after a
                                    release
scripts/release-pkgbuild.sh   0085  the PKGBUILD of one release, written to a given path
scripts/pkgbuild-check.sh     0087  builds the package from a PKGBUILD and its archive
Makefile                      0027  0033 installs the unit; 0034 audit; 0081 TARGET;
                                    0083 installs the X session fragment
LICENSE-MIT, LICENSE-APACHE   0028
packaging/arch/PKGBUILD       0029  0082 packages the archive of a release; 0084 has
                                    the release workflow write pkgver and checksums;
                                    0086 makes it an asset of each release
packaging/systemd/sagiri-session.service.in
                              0033  user unit, rendered at install time
packaging/xsession/90-sagiri-session.sh
                              0083  starts the enabled unit when an X session starts
.github/workflows/ci.yml      0013  runs scripts/check.sh
.github/workflows/audit.yml   0034  runs scripts/audit.sh
.github/workflows/release.yml 0035  builds, audits, packs and publishes a tag; 0084
                                    sets the version from the tag and records it;
                                    0086 publishes the PKGBUILD; 0087 builds the
                                    package from it first
.github/renovate.json5        0036
```

### Core API (pinned; tickets 0002 and 0003 implement it)

```rust
// key.rs
pub struct Key(/* 32 secret bytes, zeroized on drop */);

// pseudo.rs
pub struct Pseudonymizer { /* .. */ }
impl Pseudonymizer {
    pub fn new(key: &Key) -> Self;
    /// Deterministic byte stream for (domain, input).
    pub fn stream(&self, domain: &str, input: &[u8]) -> DetStream;
    /// Keyed bijection on 0..2^bits.
    pub fn permute(&self, domain: &str, bits: u32, value: u64) -> u64;
    /// Keyed bijection on the subset of 0..2^bits for which `member` is true.
    pub fn permute_within(&self, domain: &str, bits: u32, value: u64,
                          member: impl Fn(u64) -> bool) -> u64;
    /// Pseudo-text with the same shape as `shape`, seeded by (domain, seed).
    pub fn mimic(&self, domain: &str, seed: &[u8], shape: &str) -> String;
}
pub struct DetStream { /* .. */ }
impl DetStream {
    pub fn fill(&mut self, buf: &mut [u8]);
    pub fn next_u64(&mut self) -> u64;
    pub fn below(&mut self, n: u64) -> u64;            // uniform in 0..n
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T;
}

// rule.rs
pub enum Kind { Term, Url, Email, Ipv4, Ipv6, Hostname, PaymentCard, Iban, Phone, Identifier } // 0090: Identifier
pub trait Rule: Send + Sync {
    fn kind(&self) -> Kind;
    /// Byte ranges in `text` that this rule wants to replace. Already validated.
    fn detect(&self, text: &str) -> Vec<std::ops::Range<usize>>;
    /// `detect` for a key of `scheme`; the engine calls this. 0075; default `detect`.
    fn detect_for(&self, text: &str, scheme: Scheme) -> Vec<std::ops::Range<usize>> { .. }
    /// Replacement for one matched string.
    fn replace(&self, original: &str, ctx: &Context<'_>) -> String;
    /// True if `replace` calls `Context::nested`. 0054; default false.
    fn nests(&self) -> bool { false }
}
pub struct Context<'a> { /* .. */ }
impl Context<'_> {
    pub fn pseudo(&self) -> &Pseudonymizer;
    /// Runs the whole engine over a fragment of the matched string.
    pub fn nested(&self, fragment: &str) -> String;
    /// True if the user's allowlist covers `value`. Always false until 0012.
    pub fn is_allowed(&self, value: &str) -> bool;
}

// engine.rs
pub struct Finding {
    pub span: std::ops::Range<usize>,   // in the input text
    pub kind: Kind,
    pub original: String,
    pub replacement: String,
}
pub struct Rendered { pub text: String, pub spans: Vec<RenderedSpan> }
pub struct RenderedSpan {
    pub range: std::ops::Range<usize>,  // in Rendered::text
    pub finding: usize,                 // index into the findings slice
    pub replaced: bool,                 // false if the filter kept the original
}
pub struct Engine { /* .. */ }
impl Engine {
    pub fn new(pseudo: Pseudonymizer, rules: Vec<Box<dyn Rule>>) -> Self;
    pub fn context(&self) -> Context<'_>;
    pub fn analyze(&self, text: &str) -> Vec<Finding>;
    pub fn obfuscate(&self, text: &str) -> String;
}
pub fn render(text: &str, findings: &[Finding],
              include: impl Fn(&Finding) -> bool) -> Rendered;

// rules/mod.rs
pub fn default_rules() -> Vec<Box<dyn Rule>>;
```

`default_rules()` returns the rules in this order, which is also the order of `Kind`:
term, url, email, ipv4, ipv6, hostname, payment_card, iban, phone, identifier. A ticket adds its rule at
its position in that order.

### Binary crate API (pinned; tickets 0014 to 0025 implement it)

Tickets from 0014 on build on each other through these items. The ticket named in a comment
introduces the item; later tickets use it as written here. Private helpers are free.

```rust
// crates/sagiri/src/clipboard.rs
pub trait Clipboard {                                  // 0010; used by the TUI, unchanged
    fn get_text(&mut self) -> anyhow::Result<String>;
    fn set_text(&mut self, text: &str) -> anyhow::Result<()>;
}
pub enum Selection { Clipboard, Primary }              // 0015
pub enum Content { Text(String), Files, Other }        // 0015
pub trait SelectionClipboard {                         // 0015
    /// What the selection holds right now.
    fn read(&mut self, selection: Selection) -> anyhow::Result<Content>;
    fn write_text(&mut self, selection: Selection, text: &str) -> anyhow::Result<()>;
    fn clear(&mut self, selection: Selection) -> anyhow::Result<()>;
}
pub struct SystemClipboard { /* .. */ }                // implements both traits

// crates/sagiri/src/setup.rs
pub struct Options { pub key_file: Option<PathBuf>, pub config: Option<PathBuf> }
pub struct Loaded { pub engine: Engine, pub config: Config }       // 0018
pub fn load(opts: &Options) -> anyhow::Result<Loaded>;             // 0018
pub fn build_engine(opts: &Options) -> anyhow::Result<Engine>;     // 0005

// crates/sagiri-core/src/config.rs                    // 0018
pub struct SessionConfig {
    pub hotkey: Option<String>,   // raw text, parsed by ticket 0023
    pub primary: PrimaryMode,     // default Off
    pub notify: bool,             // default true
    pub tray: bool,               // 0039; default true
}
pub enum PrimaryMode { Off, Mirror, Watch }            // "off" | "mirror" | "watch"
// `Config` gains `pub session: SessionConfig`.

// crates/sagiri-core/src/paths.rs                     // 0018
pub fn runtime_dir() -> Result<PathBuf, PathError>;    // $XDG_RUNTIME_DIR/sagiri
pub fn runtime_dir_with(env: EnvLookup<'_>) -> Result<PathBuf, PathError>;

// crates/sagiri/src/session/notify.rs                 // 0019
/// What the user is told. No variant carries text, so no content can leak.
pub enum Notice {
    Started,
    Stopped,
    ClipboardCleared,           // replacing failed; the selection was cleared
    OriginalStillOnClipboard,   // replacing and clearing both failed
    PrimaryNotUpdated,          // 0024: the mirror write failed
    BackendLost,                // the display connection ended
}
pub trait Notifier { fn notify(&mut self, notice: Notice); }

// crates/sagiri/src/session/core.rs                   // 0019
pub enum Command { Start, Stop, Toggle, Status, Quit }
pub enum Event {
    /// The selection has a new owner.
    Changed(Selection),
    /// A request from the control socket. The reply is the state after the command.
    Command { command: Command, reply: std::sync::mpsc::Sender<bool> },
    /// The hotkey was pressed.
    Toggle,
    BackendLost,
    /// SIGINT or SIGTERM.
    Shutdown,
}
pub enum Outcome { Inactive, Replaced, Own, Skipped, Failed }
pub enum Exit { Quit, Shutdown, BackendLost }
pub struct Session { /* .. */ }
impl Session {
    pub fn new(engine: Engine, clipboard: Box<dyn SelectionClipboard>,
               notifier: Box<dyn Notifier>) -> Self;
    pub fn with_primary(self, mode: PrimaryMode) -> Self;          // 0024
    pub fn is_active(&self) -> bool;
    pub fn set_active(&mut self, active: bool);
    pub fn on_change(&mut self, selection: Selection) -> Outcome;
}
pub fn run_loop(session: &mut Session, events: &std::sync::mpsc::Receiver<Event>) -> Exit;

// crates/sagiri/src/session/tray.rs                   // 0039
/// What the tray icon shows. Written by the session thread, read by the tray thread.
pub struct TrayState { /* .. */ }
impl TrayState {
    pub fn new() -> std::sync::Arc<Self>;              // inactive
    pub fn is_active(&self) -> bool;
    pub fn set_active(&self, active: bool);
    /// `waker` runs after every change of the state.
    pub fn set_waker(&self, waker: impl Fn() + Send + Sync + 'static);
}
pub struct TrayNotifier { /* .. */ }                   // a Notifier that feeds a TrayState
/// One line of the menu on the tray icon.                // 0088
pub enum MenuEntry {
    /// Shows text and does nothing.
    Info(String),
}
/// The entries from top to bottom. The first is `Info("Sagiri <version>")`.
pub fn menu(version: &str) -> Vec<MenuEntry>;
```

Threads in `sagiri-session`: the main thread owns the `Session` and with it the clipboard.
Every other thread (control socket, signals, X11 watcher, tray) only sends `Event`s. Nothing
but the main thread reads or writes a selection.

Control protocol on the socket (ticket 0020): the client sends one line, `start`, `stop`,
`toggle`, `status` or `quit`. The server answers with one line, `active`, `inactive` or
`error <reason>`, and closes the connection. A reason is a fixed text.

### How consistency works

- **Derivation, not storage.** A replacement is a pure function of
  (key, domain label, canonical form of the original). Nothing is remembered between runs
  except the key.
- **Canonical form.** Each rule defines one: the parsed address for IPs, lowercase for
  hostnames and emails, digits only for cards and phone numbers. Two spellings of the same
  value map to the same replacement. The original's formatting (case, separators, grouping)
  is re-applied to the output.
- **Composite values delegate.** A URL's host goes through the hostname or IP mapping, an
  email's domain through the hostname mapping. That is what keeps `git.acme.com` identical
  whether it appears bare, in a URL or in an email address.
- **Stability contract.** The contract holds per scheme label: the same key under the
  same scheme must give the same replacements in every future version. Therefore:
  - no `rand` crate anywhere in the derivation path (its algorithms may change between
    versions); all randomness comes from `Pseudonymizer`;
  - every derivation is domain-separated under the scheme label of the key, `sagiri/v1` or
    `sagiri/v2`;
  - every rule has a golden-vector test per scheme: fixed test key, literal inputs, literal
    expected outputs. The `sagiri/v1` vectors live in `golden_*.rs`, the `sagiri/v2`
    vectors in `golden_v2.rs`. Once a release has shipped a scheme, changing an existing
    vector of that scheme is a breaking change and needs its own ticket. Before that, the
    tickets that change rules under the scheme may change its vectors.
  - the one exception is the public suffix list: a hostname under a suffix whose status
    in the list changed can get a different replacement, or be detected or not, after an
    update of `psl`. The golden vectors do not catch that, so a person merges `psl`
    (ticket 0051).
- **Schemes.** The key file records the scheme of its key in a second line
  `scheme sagiri/v2`; a file without it is `sagiri/v1`. A new key gets the newest scheme,
  and an existing key moves only on the user's explicit request. A fix that changes a
  replacement for an existing key goes in under a scheme label that no released version
  has used yet, and a rule asks `Context::scheme` to keep its old behaviour under the old
  label.
- **Test key.** Golden vectors use the key whose bytes are `0x00, 0x01, … 0x1f`.

### Rules for writing rules

- Validate before reporting: checksums, numeric ranges, known prefixes. A false positive
  mangles the user's text.
- The `regex` crate has no look-around. Match the candidate with a regex, then check the
  neighbouring characters in code.
- A match never contains `\n` or `\r`. A replacement never contains them either. The number
  of lines in the output always equals the number in the input.
- Return a range from `detect` only if the value should be replaced. If `replace` returns
  the original unchanged, the engine drops the finding.
- Compile regexes once (`std::sync::LazyLock`).

### Files Sagiri touches

Paths follow the XDG Base Directory specification, resolved in `paths.rs` only.

| File | Path | Default when the variable is unset |
|---|---|---|
| Config | `$XDG_CONFIG_HOME/sagiri/config.toml` | `~/.config/sagiri/config.toml` |
| Key | `$XDG_DATA_HOME/sagiri/key` | `~/.local/share/sagiri/key` |
| Session socket | `$XDG_RUNTIME_DIR/sagiri/session.sock` | none: an error |

- An unset, empty or relative `XDG_*` value is ignored and the default is used.
- An empty or relative `HOME` is ignored like an unset one. Without a usable `HOME` the `~`
  defaults do not exist: no config file is read, and the key needs `--key-file` or
  `SAGIRI_KEY_FILE`.
- `XDG_RUNTIME_DIR` is the exception: it has no default. If it is unset, empty or relative,
  `sagiri-session` needs `--socket <PATH>`. The directory `sagiri/` is created with mode
  0700. The socket carries commands and states, never text from the clipboard.
- The layout is the same on Linux and macOS.
- An explicit flag wins over a `SAGIRI_*` environment variable, which wins over the XDG path.
- The key is kept out of the config directory on purpose: config directories often end up in
  dotfiles repositories.

### Threat model in one paragraph

Without the key, a replacement reveals nothing about the original beyond its kind and shape.
With the key, small value spaces such as IPv4 can be enumerated, so the key file must stay
private. Losing or replacing the key changes every replacement.

## Workflows and automation (pinned; tickets 0034 to 0036 implement it)

Rules for everything under `.github/`:

- **Logic lives in `scripts/`.** A workflow installs tools and calls a script. Whatever CI
  does can be run the same way on a developer's machine.
- **`scripts/check.sh` stays offline and repeatable.** A check that needs the network or
  whose result depends on the day (the audit) is its own script and its own workflow.
- **Official actions only**: actions of the `actions` organisation. Everything else is
  done with tools that are on the runners (`rustup`, `cargo`, `gh`).
- **Actions are pinned by commit.** From ticket 0035 on, every `uses:` names a full commit
  SHA with the version as a trailing comment. Renovate (ticket 0036) keeps both current.
- **Least permissions.** A workflow starts with `permissions: contents: read`. A job that
  needs more declares it for itself.
- **No secret other than the `GITHUB_TOKEN`** of the run.
- **Tools are installed with `cargo install --locked` at a pinned version.** The version
  is a workflow `env` variable whose name ends in `_VERSION`.

Release rules (ticket 0035, the version from ticket 0084):

- A release is a tag `v<version>` on a commit of `master`. The tag names the version, and
  it is not lower than the workspace version of that commit. The workflow builds the tagged
  commit with the workspace version set to `<version>`, and after the publication commits
  that version and the PKGBUILD of the release to `master`. Nobody sets either by hand.
- Published releases are immutable. A mistake is fixed with a new version, never by
  changing a release or moving a tag.
- Release binaries are built with `cargo auditable`, audited, and published with a build
  provenance attestation.

Dependency update rules (ticket 0036):

- Major updates, and minor updates of a `0.x` version, are merged by a person.
- Other minor updates and all patch updates wait seven days after their release and are
  then merged automatically if every check passes.
- A failing golden vector test on an update is a finding, never a reason to change the
  vector.
- `psl` and `psl-types` are merged by a person, patch updates included (ticket 0051): an
  update of the public suffix list can change replacements without failing a golden
  vector. The test `psl_version_is_recorded` pins the version of `psl` and is updated in
  the same pull request.

Repository settings are the owner's steps. No ticket changes them: pushing `master`,
enabling immutable releases, tag and branch rulesets, installing the Renovate app.

## Crates (versions seen on crates.io on 2026-11-11)

Add dependencies with `cargo add` and read the current docs on docs.rs; several of these
changed their API recently.

| Purpose | Crate | Note |
|---|---|---|
| CLI | `clap` 4.6 | derive feature |
| Keyed hashing | `hmac` 0.13, `sha2` 0.11 | new major versions of the RustCrypto traits |
| Key handling | `zeroize` 1.9, `getrandom` | |
| Regex | `regex` 1.13 | no look-around, no backreferences |
| Public suffix list | `psl` 2.1 | list is compiled in |
| TUI | `ratatui` 0.30, `crossterm` 0.29 | `tui-textarea` 0.7 needs ratatui 0.29: do not use it |
| Display width | `unicode-width` 0.2 | |
| Clipboard | `arboard` 3.7 | no default features (no image support); enable `wayland-data-control` |
| Config | `toml` 0.9, `serde` 1 | |
| Errors | `thiserror` 2 (core), `anyhow` 1 (binary) | |
| Tests | `proptest` 1.12, `assert_cmd` 2.2, `predicates` 3.1, `tempfile` | `predicates` without default features |
| X11 events and key grab | `x11rb` 0.13 | feature `xfixes`; Linux-only dependency; the same version `arboard` already brings in |
| Signals | `signal-hook` 0.3 | the same version `crossterm` already brings in; do not add 0.4 next to it |

Rules for the two crates added from ticket 0020 on:

- Both are already in `Cargo.lock` through other crates. After adding them,
  `cargo tree -p sagiri -i <crate>` must show one version.
- `x11rb` goes under `[target.'cfg(target_os = "linux")'.dependencies]`, and the code that
  uses it under `#[cfg(target_os = "linux")]`. No cargo feature: `scripts/check.sh` must
  build and test the same code on every machine.
- `x11rb` forbids unsafe code unless its `allow-unsafe-code` feature is on. Do not enable
  that feature.

## Backlog (not ticketed)

- MAC addresses
- Secrets: API keys, tokens, JWTs, private keys
- National-format phone numbers with a configurable default region
- National identifiers that need a constraint kind the identifier rule of ticket 0090 does
  not have: German Steuer-ID (repeated digits), numbers that start with a birth date
  (Swedish personnummer), Spanish DNI/NIE, Italian codice fiscale, Corsican NIR
- Card and IBAN replacement on the shared replacement step of the identifier rule
  (ticket 0090), only if every golden vector stays identical; detection stays as it is
- Person names: dictionary first, NER as a spike
- Prefix-preserving IP mode and CIDR-aware mapping
- Optional obfuscation of URL paths
- Profiles (several keys) and a key rotation command
- Auto-copy on paste
- OSC 52 clipboard for SSH sessions
- File arguments (`sagiri file.log`)
- UUIDs and cloud account identifiers
- Release packaging beyond the PKGBUILD of ticket 0082 and the archives of ticket 0035: an
  AUR package, static (musl) builds, man pages, shell completions
- Archives for a platform other than the building machine (`scripts/package.sh` with the
  `TARGET` of ticket 0081, a `dist` target)
- Starting the systemd unit where `/etc/X11/xinit/xinitrc.d` is not sourced: an XDG
  autostart entry, a fragment for `/etc/X11/Xsession.d`
- Session mode on Wayland
- Starting the session process from `sagiri-session toggle` when none is running, and
  socket activation of the systemd unit
- An exit code of `sagiri-session run` that tells a configuration error from a lost
  display, so that systemd does not restart after the former
- Lock file maintenance for transitive dependencies, and update pull requests from
  security advisories
- Doc comments and examples for the library target of `crates/sagiri`
- Following keyboard layout changes while `sagiri-session` runs
- Keeping rich clipboard formats in session mode when they hold no finding
- Entries of the tray menu that do something (start, stop, quit), keyboard control of the
  menu and a menu font that follows the resolution of the screen
- An icon state of the tray icon for failures, and a StatusNotifierItem icon for desktops
  whose tray does not speak XEmbed
