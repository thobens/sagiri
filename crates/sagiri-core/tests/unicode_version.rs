//! Makes every change of the Unicode tables in `std` a deliberate step.
//!
//! The rules decide where a value begins and ends with `char::is_alphanumeric` and the
//! other `char` classes of `std`, whose tables follow one Unicode version. A Rust release
//! that moves to a new Unicode version can change which characters count as letters or
//! digits, and with that what is detected. Renovate merges most toolchain updates on its
//! own, and the golden vectors do not cover the characters a new version reclassifies.
//! This test fails on every toolchain update that brings a new Unicode version, so a person
//! reviews that update; releases that leave Unicode alone still pass.

/// The Unicode version of `std` that a person has checked. Raised by hand, in the pull
/// request that raises the toolchain in `rust-toolchain.toml`.
const UNICODE_VERSION: (u8, u8, u8) = (18, 0, 0);

#[test]
fn unicode_version_is_recorded() {
    assert_eq!(
        char::UNICODE_VERSION,
        UNICODE_VERSION,
        "The toolchain brings Unicode {:?}, not the recorded {UNICODE_VERSION:?}. A new \
         Unicode version can change which characters count as letters or digits, and with \
         that what the rules detect. Check the changes of the Unicode character properties \
         for characters that matter at the boundaries of a value, mention the change in the \
         release notes, then set UNICODE_VERSION in \
         crates/sagiri-core/tests/unicode_version.rs to the new version in the same pull \
         request. Never change a golden vector for it.",
        char::UNICODE_VERSION
    );
}
