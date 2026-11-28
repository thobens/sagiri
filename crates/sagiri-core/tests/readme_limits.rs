//! Keeps the limits stated in the user-facing `README.md` in step with the code.

use sagiri_core::rules::hostname::ambiguous_tlds;

const README: &str = include_str!("../../../README.md");

#[test]
fn readme_lists_every_ambiguous_tld() {
    let missing: Vec<&str> = ambiguous_tlds()
        .iter()
        .copied()
        .filter(|tld| !README.contains(&format!("`.{tld}`")))
        .collect();
    assert!(
        missing.is_empty(),
        "README.md does not list these top-level domains as `.tld`: {missing:?}"
    );
}
