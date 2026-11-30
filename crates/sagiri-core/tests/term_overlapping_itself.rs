//! A term that overlaps itself, and an occurrence that starts inside a match that is not a
//! whole word (ticket 0080). Test key: bytes 0x00..=0x1f.
//!
//! Under `sagiri/v1` one search per term never returns two overlapping occurrences and
//! does not try again inside a match it skips. Under `sagiri/v2` every whole-word
//! occurrence is found. Inputs where neither happens give the same output as before.

use std::ops::Range;

use proptest::prelude::*;
use regex::RegexBuilder;
use sagiri_core::engine::Engine;
use sagiri_core::key::{Key, Scheme};
use sagiri_core::pseudo::Pseudonymizer;
use sagiri_core::rule::{Kind, Rule};
use sagiri_core::rules::default_rules;
use sagiri_core::rules::term::TermRule;

fn engine_with(scheme: Scheme, terms: &[&str]) -> Engine {
    let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(scheme);
    let mut rules: Vec<Box<dyn Rule>> = vec![Box::new(rule(terms))];
    rules.extend(default_rules());
    Engine::new(Pseudonymizer::new(&key), rules)
}

fn rule(terms: &[&str]) -> TermRule {
    let terms: Vec<String> = terms.iter().map(|t| t.to_string()).collect();
    TermRule::new(&terms).unwrap()
}

/// Every range where `term` matches, ignoring case, at a character boundary of `text`,
/// whole word or not: the regex of the term, anchored at each boundary in turn.
fn every_match(term: &str, text: &str) -> Vec<Range<usize>> {
    let re = RegexBuilder::new(&format!(r"\A(?:{})", regex::escape(term.trim())))
        .case_insensitive(true)
        .build()
        .unwrap();
    text.char_indices()
        .filter_map(|(i, _)| re.find(&text[i..]).map(|m| i..i + m.end()))
        .collect()
}

fn is_whole_word(text: &str, r: &Range<usize>) -> bool {
    let before = text[..r.start].chars().next_back();
    let after = text[r.end..].chars().next();
    !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
}

/// Terms that overlap themselves, or whose occurrence starts inside a skipped match. Each
/// case: term, text, the output under `sagiri/v1`, the output under `sagiri/v2`.
const SELF_OVERLAPPING: [(&str, &str, &str, &str); 5] = [
    ("ab ab", "ab ab ab", "le mi ab", "it en ak"),
    ("a a", "ba a a", "ba a a", "ba o i"),
    (
        "ab ab",
        "x ab ab ab ab y",
        "x le mi le mi y",
        "x al mo ze ro y",
    ),
    ("a a", "a a a a", "i z i z", "t o b p"),
    ("AB AB", "Ab aB AB", "Le mI AB", "It eN AK"),
];

#[test]
fn term_overlapping_itself_keeps_no_byte() {
    for (term, text, _, want) in SELF_OVERLAPPING {
        let e = engine_with(Scheme::V2, &[term]);
        assert_eq!(e.obfuscate(text), want, "{term:?}: {text}");
        let occurrences: Vec<_> = every_match(term, text)
            .into_iter()
            .filter(|r| is_whole_word(text, r))
            .collect();
        assert!(!occurrences.is_empty(), "{term:?}: {text}");
        // Every byte of every occurrence lies in a term finding that is replaced.
        let findings = e.analyze(text);
        for r in occurrences {
            for i in r.clone() {
                assert!(
                    findings
                        .iter()
                        .any(|f| f.kind == Kind::Term && f.span.contains(&i)),
                    "{term:?}: byte {i} of {r:?} in {text:?} is kept"
                );
            }
        }
    }
}

#[test]
fn sagiri_v1_keeps_terms_overlapping_themselves_as_before() {
    for (term, text, want, _) in SELF_OVERLAPPING {
        let e = engine_with(Scheme::V1, &[term]);
        assert_eq!(e.obfuscate(text), want, "{term:?}: {text}");
    }
    // The case the ticket names: the valid `a a` after the skipped match is not found.
    assert!(rule(&["a a"]).detect("ba a a").is_empty());
    assert_eq!(rule(&["a a"]).detect_for("ba a a", Scheme::V2), vec![3..6]);
}

/// Inputs where no term overlaps itself and no occurrence starts inside a skipped match:
/// `sagiri/v2` finds what `sagiri/v1` finds, so the output is that of the engine before.
#[test]
fn terms_not_overlapping_themselves_are_unchanged() {
    let terms = ["Acme Corp", "Project Falcon", "Zorblax", "ab ab", "a a"];
    let r = rule(&terms);
    let e = engine_with(Scheme::V2, &terms);
    for (text, want) in [
        ("Zorblax and ZORBLAX", "Gapudar and GAPUDAR"),
        ("ab ab, ab ab", "om az, om az"),
        ("ab abab ab", "ab abab ab"),
        ("a a", "o i"),
        ("ba a", "ba a"),
        ("xAcme Corp at (Acme Corp).", "xAcme Corp at (Moza Akuv)."),
        (
            "Project Falcon.acme-corp.com",
            "Zemoseb Nimili.acme-corp.com",
        ),
    ] {
        assert_eq!(r.detect_for(text, Scheme::V2), r.detect(text), "{text}");
        assert_eq!(e.obfuscate(text), want, "{text}");
    }
}

/// Letters whose simple case folding is not plain ASCII, so that the search of
/// `sagiri/v2` is checked against the regex on them.
const ALPHABET: &[char] = &[
    'a', 'b', 'k', 'K', '\u{212a}', 's', 'S', '\u{17f}', '\u{df}', '\u{1e9e}', '\u{3c3}',
    '\u{3c2}', '\u{3a3}', '\u{130}', 'i', '\u{131}', '\u{e9}', '\u{c9}', ' ', '.', '1',
];

fn word(max: usize) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(ALPHABET), 0..max)
        .prop_map(|cs| cs.into_iter().collect())
}

/// The search of `sagiri/v2` reports what the regex finds anchored at every boundary, as
/// whole words. Without matches that overlap each other, `sagiri/v1` finds the same.
fn check_against_regex(term: &str, text: &str) -> Result<(), TestCaseError> {
    let r = rule(&[term]);
    let all = every_match(term, text);
    let want: Vec<_> = all
        .iter()
        .filter(|m| is_whole_word(text, m))
        .cloned()
        .collect();
    prop_assert_eq!(
        r.detect_for(text, Scheme::V2),
        want.clone(),
        "{:?} in {:?}",
        term,
        text
    );
    if all.windows(2).all(|w| w[0].end <= w[1].start) {
        prop_assert_eq!(r.detect(text), want, "{:?} in {:?}", term, text);
    }
    Ok(())
}

/// A term made of one short unit repeated, so that it overlaps itself.
fn periodic_term() -> impl Strategy<Value = String> {
    (word(3), prop::sample::select(vec!["", " ", "."]), 1usize..5)
        .prop_map(|(unit, sep, n)| vec![unit; n].join(sep))
}

/// A text made of copies of `term`, its prefixes and suffixes, an upper-case copy, and
/// single characters, so that occurrences overlap and follow each other closely.
fn pieces_of(term: String) -> impl Strategy<Value = (String, String)> {
    let piece = (0u8..5, 0usize..ALPHABET.len());
    prop::collection::vec(piece, 0..10).prop_map(move |pieces| {
        let chars: Vec<char> = term.chars().collect();
        let text = pieces
            .into_iter()
            .map(|(kind, n)| match kind {
                0 => term.clone(),
                1 => chars[..n % (chars.len() + 1)].iter().collect(),
                2 => chars[n % (chars.len() + 1)..].iter().collect(),
                3 => term.to_uppercase(),
                _ => ALPHABET[n].to_string(),
            })
            .collect();
        (term.clone(), text)
    })
}

proptest! {
    #[test]
    fn every_whole_word_match_is_found(term in word(5), text in word(24)) {
        prop_assume!(term.trim().chars().count() >= 2);
        check_against_regex(&term, &text)?;
    }

    #[test]
    fn every_occurrence_of_a_repeated_term_is_found(
        (term, text) in periodic_term().prop_flat_map(pieces_of)
    ) {
        prop_assume!(term.trim().chars().count() >= 2);
        check_against_regex(&term, &text)?;
    }
}
