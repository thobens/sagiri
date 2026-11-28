//! Keeps the limits stated in the user-facing `README.md` in step with the code.

use std::collections::BTreeSet;

use sagiri_core::rules::hostname::ambiguous_tlds;

const README: &str = include_str!("../../../README.md");

/// The start of the list item in `README.md` that names the ambiguous top-level domains.
const ITEM_START: &str = "- **A bare name under one of these top-level domains**";

/// The list item of `README.md` that starts with [`ITEM_START`], up to the next item.
fn ambiguous_tld_item() -> &'static str {
    let start = README
        .find(ITEM_START)
        .expect("README.md has the list item of the ambiguous top-level domains");
    let rest = &README[start + ITEM_START.len()..];
    let end = rest.find("\n- ").unwrap_or(rest.len());
    &rest[..end]
}

/// Every code span of the form `` `.tld` `` in `text`, where `tld` is lower-case ASCII
/// letters, digits and `-`.
fn listed_tlds(text: &str) -> BTreeSet<&str> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .filter_map(|span| span.strip_prefix('.'))
        .filter(|tld| {
            !tld.is_empty()
                && tld
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        .collect()
}

#[test]
fn readme_lists_every_ambiguous_tld() {
    let listed = listed_tlds(ambiguous_tld_item());
    let code: BTreeSet<&str> = ambiguous_tlds().iter().copied().collect();
    let missing: Vec<&&str> = code.difference(&listed).collect();
    let extra: Vec<&&str> = listed.difference(&code).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "README.md and AMBIGUOUS_TLDS differ: missing in README.md {missing:?}, \
         not in the code {extra:?}"
    );
}
