---
id: "0089"
title: Bring the `sagiri-core` documentation up to date and test its examples
status: todo
depends_on: ["0037", "0080"]
---

# 0089 — Bring the `sagiri-core` documentation up to date and test its examples

## Why

Ticket 0037 documented every public item of `sagiri-core` and gave the entry points
examples that run as doc tests. Since then about thirty tickets have changed the crate
(0038 to 0080): a second scheme, new behaviour of the hostname, URL, email, IP and term
rules, new public items. Each of them kept the comments near its change, but nobody read
the documentation as a whole again. Known gaps at version 0.2.1:

- The crate overview in `lib.rs` does not mention schemes, and its quick start runs under
  `sagiri/v1` without saying so, although every new key is `sagiri/v2`.
- `lib.rs`, the comment of `Engine` and the module comment of `pseudo` promise the same
  output "in every future version". The contract holds per scheme.
- Public functions added or left without an example: `Key::generate`, `Key::scheme`,
  `Engine::context`, `DetStream::fill`, `DetStream::next_u64`, `Allowlist::empty`.

The rule "a new public entry point comes with an example that runs as a doc test"
(`CLAUDE.md`, definition of done) is checked by nobody but the reviewer. `missing_docs`
catches a missing comment, nothing catches a missing example.

## Scope

In `crates/sagiri-core`. Comments and one new test file. No change of behaviour.

### Audit of the comments

- Every doc comment in `crates/sagiri-core/src` is read against the code and its tests:
  the crate, every module, and every public struct, enum, trait, type alias, constant,
  function, method, field and variant. A statement that does not hold is corrected, a
  missing one that a caller needs is added. What a caller needs is what ticket 0037
  names: what the item is for, what can be relied on, `# Errors`, `# Panics`.
- The tickets that changed the crate since 0037 are the checklist: 0038, 0042 to 0049,
  0052 to 0055, 0057, 0058, 0066 to 0068, 0070, 0071 and 0073 to 0080. For each, the
  comments of the items it touched say what the item does now.
- Where behaviour differs between `sagiri/v1` and `sagiri/v2`, the comment of the item
  says so and names what each scheme does.
- A comment that describes the implementation instead of the contract is left alone
  unless it is wrong. This is an update, not a rewrite.

### Crate overview (`lib.rs`)

- A section "Schemes" after the module list: what a scheme is, that the stability
  contract holds per scheme, that a new key gets `Scheme::NEWEST` and an existing key
  moves only through `Key::upgrade_scheme`, and that a rule can ask `Context::scheme`.
- The module list names `Scheme` under `key`.
- The quick start uses a key under `Scheme::NEWEST` and says in one comment line why
  (`Key::from_bytes` alone is `sagiri/v1`, like a key file without a scheme line).
- Every "in every future version" in the crate (`lib.rs`, `engine.rs`, `pseudo.rs`, and
  any other the audit finds) reads "under the same scheme, in every future version" or
  the like.

### Examples

- Every public function and method of the crate has an example in its own doc comment
  that runs as a doc test. The six named under "Why" get one.
- Exceptions, each with its reason in the list of the test below:
  - a function that reads the process environment or the default paths
    (`paths::config_dir`, `data_dir`, `runtime_dir`): an example must not touch them;
  - a function that the example of its own type or trait already calls
    (`Scheme::label` and `from_label` in the example of `Scheme`; `Context::pseudo`,
    `nested` and `is_allowed` in the example of `Rule`).
- The existing examples are run through the same audit: an example that still passes but
  no longer shows how the item is meant to be used is brought up to date.
- The rules for examples of ticket 0037 apply unchanged: no real files and no real
  environment, fictional data, assertions and no output, literal replacements only from
  golden vectors (`golden_*.rs` for `sagiri/v1`, `golden_v2.rs` for `sagiri/v2`), no
  `ignore` and no `no_run`.

### Test (`crates/sagiri-core/tests/doc_examples.rs`)

- `every_public_function_has_an_example`: the test reads the files under
  `crates/sagiri-core/src` and fails for every public function or method outside a test
  module whose doc comment holds no code block, unless the function is in the list of
  exceptions of the test. The failure names file and function.
- `exceptions_are_still_needed`: every entry of the list names a public function that
  exists and has no example of its own. An entry that no longer does fails the test, so
  that the list cannot grow stale.
- `no_example_is_skipped`: no code block of a doc comment is marked `ignore` or `no_run`.
- The list of exceptions holds file, function and reason. The test needs no new
  dependency: it scans the lines of the sources, which `cargo fmt` keeps regular.

### Documentation

- `CLAUDE.md`, "Hard rules": the line about doc comments says that the example of a
  public function is checked by `doc_examples.rs`.
- `README.md`, "Checks": one sentence saying the same.

## Out of scope

- Any change of behaviour, signature or visibility. An item that looks public by
  accident is documented as it is and named in the report.
- A change to a golden vector, and new golden vectors.
- The library target of `crates/sagiri` (backlog).
- The user-facing `README.md` beyond the sentence named above, `guarantees.md`, and the
  pinned API in `tickets/README.md`. If the audit finds that one of them contradicts the
  code, that goes into the report and is not fixed here.
- Examples for structs, enums, traits, fields and variants that have none. The test
  covers functions and methods.
- Publishing the documentation.

## Design notes

- **Why a test and not a lint.** `rustdoc::missing_doc_code_examples` exists on the
  nightly toolchain only, and the toolchain is pinned to a stable release (ticket 0063).
  A test that scans the sources is cruder, but it runs in `scripts/check.sh` without a
  new tool. `readme_limits.rs` is the precedent for a test that keeps documentation and
  code in step.
- **Why exceptions are a list with reasons.** Two kinds of function should stay without
  an example of their own, and both are a judgement. A list in the test makes each one a
  visible decision that a reviewer can question, and `exceptions_are_still_needed` keeps
  it from outliving its reason.
- **`#[doc(hidden)]` functions count.** `ambiguous_tlds` is public and has an example.
  The test makes no difference, so that it needs no knowledge of attributes.
- **The quick start under the newest scheme.** It is the first code a reader copies, and
  what it shows should be what a new key does. Its literal replacement must then be a
  vector of `golden_v2.rs`; if none fits, the quick start asserts properties instead.
- **The audit is reported, not only done.** A reviewer cannot check "every comment was
  read" on a diff. The report therefore lists each correction with the reason, and for
  each ticket of the checklist the items looked at.

## Acceptance criteria

- [ ] `cargo test -p sagiri-core --doc --locked` passes with at least as many doc tests
      as on `master` (46). The report gives the number before and after.
- [ ] `cargo test -p sagiri-core --test doc_examples --locked` passes.
- [ ] With the example of one public function removed,
      `every_public_function_has_an_example` fails and names file and function. With an
      entry for a function that has an example
      added to the list, `exceptions_are_still_needed` fails. With one example marked
      `no_run`, `no_example_is_skipped` fails. All three changes are reverted; the report
      shows the three failures.
- [ ] The list of exceptions holds only functions of the two kinds of the scope, each
      with its reason. The reviewer checks the second kind against the example named.
- [ ] `RUSTDOCFLAGS='-D warnings' cargo doc -p sagiri-core --no-deps --locked` passes.
- [ ] The crate overview has the section "Schemes", and
      `grep -rn 'every future version' crates/sagiri-core/src` shows no line that leaves
      the scheme out.
- [ ] The report has a table of every corrected or added statement: file, item, what
      was wrong or missing. And a table of the tickets of the checklist with the items
      whose comments were read for each.
- [ ] `git diff master -- crates/sagiri-core/src` changes only comment lines. The
      reviewer checks this on the diff.
- [ ] `git diff master --stat -- crates/sagiri-core/tests` shows the new file
      `doc_examples.rs` and nothing else.
- [ ] Every literal replacement value in an example also occurs in a golden vector file
      of the scheme the example runs under (the report lists the pairs and their files).
- [ ] No example names a path outside a temporary directory, and none reads the process
      environment. The reviewer checks this by reading the new and changed examples.
- [ ] `CLAUDE.md` and `README.md` have the lines of the scope.
- [ ] `scripts/check.sh` passes.

## Test plan

- The commands of the acceptance criteria.
- Run the doc tests with `HOME` and the `XDG_*` variables pointing to an empty temporary
  directory, and check afterwards that the directory is still empty.
- Open the built documentation (`cargo doc -p sagiri-core --no-deps --open`) and read the
  crate page and the page of `key` once from top to bottom, as a reader who has not seen
  the code.
