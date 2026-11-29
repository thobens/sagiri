//! Makes every update of the public suffix list a deliberate step.
//!
//! The crate `psl` carries the public suffix list, and every list update is a new version
//! of it. A list update can change which bare names the hostname rule detects and where the
//! kept suffix of a hostname begins, so the same key can give another replacement. The
//! golden vectors pin only a handful of suffixes and do not catch that. This test fails on
//! every change of the version, whoever makes it.

/// The version of `psl` that a person has checked. Raised by hand, in the pull request that
/// raises `psl`.
const PSL_VERSION: &str = "2.1.251";

const CARGO_LOCK: &str = include_str!("../../../Cargo.lock");

/// The versions of the package `name` in a `Cargo.lock` text.
fn locked_versions<'a>(lock: &'a str, name: &str) -> Vec<&'a str> {
    let name_line = format!("name = \"{name}\"");
    let mut lines = lock.lines();
    let mut versions = Vec::new();
    while let Some(line) = lines.next() {
        if line.trim() == name_line
            && let Some(version) = lines
                .next()
                .and_then(|l| l.trim().strip_prefix("version = \""))
                .and_then(|v| v.strip_suffix('"'))
        {
            versions.push(version);
        }
    }
    versions
}

#[test]
fn psl_version_is_recorded() {
    let versions = locked_versions(CARGO_LOCK, "psl");
    assert_eq!(
        versions,
        [PSL_VERSION],
        "Cargo.lock does not have exactly one `psl` at the recorded version {PSL_VERSION}. \
         A new `psl` can bring a new public suffix list: check the list changes for suffixes \
         that were added, removed or moved, since they change which names are detected and \
         where the kept suffix of a hostname begins. Mention the list update in the release \
         notes, then set PSL_VERSION in crates/sagiri-core/tests/psl_version.rs to the new \
         version in the same pull request. Never change a golden vector for it."
    );
}

#[test]
fn locked_versions_reads_the_line_after_the_name() {
    let lock = "[[package]]\nname = \"psl\"\nversion = \"1.2.3\"\n\n\
                [[package]]\nname = \"psl-types\"\nversion = \"9.9.9\"\n";
    assert_eq!(locked_versions(lock, "psl"), ["1.2.3"]);
    assert_eq!(locked_versions(lock, "psl-types"), ["9.9.9"]);
    assert!(locked_versions(lock, "other").is_empty());
}
