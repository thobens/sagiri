//! Inputs that once took time quadratic in their length. Test key: bytes 0x00..=0x1f.
//!
//! No exact timing: a quadratic path takes minutes at these sizes in a debug build, a
//! linear one well under a second, so a generous bound separates them.

use std::time::{Duration, Instant};

use sagiri_core::config::Allowlist;
use sagiri_core::engine::Engine;
use sagiri_core::key::{Key, Scheme};
use sagiri_core::pseudo::Pseudonymizer;
use sagiri_core::rule::Rule;
use sagiri_core::rules::default_rules;
use sagiri_core::rules::ident::IdentifierRule;
use sagiri_core::rules::term::TermRule;

const SIZE: usize = 400_000;
const LIMIT: Duration = Duration::from_secs(10);

fn test_engine() -> Engine {
    let mut b = [0u8; 32];
    for (i, x) in b.iter_mut().enumerate() {
        *x = i as u8;
    }
    Engine::new(Pseudonymizer::new(&Key::from_bytes(b)), default_rules())
}

/// `head`, then `piece` repeated until the text has about `SIZE` bytes, then `tail`.
fn build(head: &str, piece: &str, tail: &str) -> String {
    let mut s = String::with_capacity(SIZE + head.len() + tail.len());
    s.push_str(head);
    while s.len() < SIZE {
        s.push_str(piece);
    }
    s.push_str(tail);
    s
}

#[test]
fn worst_case_inputs_finish() {
    let e = test_engine();
    // Each case with the text and, where a check fits, a piece of the text that is
    // replaced: the case still takes the path whose cost it measures.
    let cases = [
        ("closing brackets", build("https://a.test/", ")", ""), None),
        (
            "escapes",
            build("http://localhost/?q=", "a%41", ""),
            Some("a%41a%41"),
        ),
        (
            "url host labels",
            build("http://", "a.", "com/"),
            Some("http://a.a."),
        ),
        (
            "urls between field separators",
            build("", "a://b;", ""),
            None,
        ),
        (
            "cut urls without a scheme after them",
            build("a://b", ";://", ""),
            None,
        ),
        (
            "query after a cut url",
            build("https://www.acme-corp.com;", "?a=b", ""),
            Some("?a=b?a=b?a=b"),
        ),
        (
            "file extensions",
            build("acme-corp.com", ".log", ""),
            Some("acme-corp.com"),
        ),
        ("encoded email separators", build("", "a%40", ""), None),
        (
            "encoded email list",
            build("?to=", "jane.doe%40acme-corp.com%2C", "x"),
            Some("jane.doe%40"),
        ),
    ];
    for (name, text, replaced) in cases {
        let t = Instant::now();
        let out = e.obfuscate(&text);
        let took = t.elapsed();
        assert!(took < LIMIT, "{name}: {took:?}");
        assert_eq!(out.len(), text.len(), "{name}");
        if let Some(piece) = replaced {
            assert!(!out.contains(piece), "{name}: {piece} is kept");
        }
    }
}

#[test]
fn long_url_host_is_replaced() {
    let e = test_engine();
    let host = format!("{}com", "ab.".repeat(299));
    assert_eq!(host.split('.').count(), 300);
    let out = e.obfuscate(&format!("https://{host}/x?y=1"));
    let new_host = out
        .strip_prefix("https://")
        .and_then(|s| s.split_once('/'))
        .map(|(h, _)| h)
        .unwrap();
    assert_ne!(new_host, host);
    assert_eq!(new_host.len(), host.len());
    assert!(!out.contains('\n'));
    // One mimic over the whole host: the suffix is replaced as well.
    assert!(!new_host.ends_with(".com"), "{new_host}");
    // Seeded by the lower-cased host: another spelling gives the same host.
    let upper = e.obfuscate(&format!("https://{}/x?y=1", host.to_uppercase()));
    assert_eq!(upper.to_lowercase(), out);
}

/// Inputs that are linear under `sagiri/v1` and took time quadratic in their length under
/// `sagiri/v2`, where a host label may hold `_` (ticket 0075).
#[test]
fn worst_case_inputs_finish_under_v2() {
    let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
    let e = Engine::new(Pseudonymizer::new(&key), default_rules());
    let cases = [
        ("cuts of one candidate", build("", "a_a.", "com_x"), None),
        ("many small candidates", build("", "a_b.cc ", ""), None),
        ("names in every cut", build("", "com_com.", "com"), None),
        (
            "reserved names in every cut",
            build("", "a.example.com_", "a"),
            None,
        ),
        (
            "ambiguous domains between names",
            build("", "a.co_x.rs_x.rs_x.rs_x.rs_", "a"),
            None,
        ),
        ("underscores in one label", build("", "x_", "x.com"), None),
        (
            "file extensions",
            build("my_acme-corp.com", ".log", ""),
            Some("my_acme-corp.com"),
        ),
        (
            "short names",
            build("", "a.com_", "a"),
            Some("a.com_a.com_"),
        ),
        (
            "ambiguous domains under wildcard entries",
            build("", "ab.cd.run.app_", "a"),
            None,
        ),
        (
            "wildcard labels with digits before underscores",
            build("", "a1.cd.run.app_", "a"),
            None,
        ),
        (
            "names under wildcard entries",
            build("", "ec2-1.run.app_", "a"),
            Some("ec2-1.run.app_ec2-1.run.app_"),
        ),
    ];
    for (name, text, replaced) in cases {
        let t = Instant::now();
        let out = e.obfuscate(&text);
        let took = t.elapsed();
        assert!(took < LIMIT, "{name}: {took:?}");
        assert_eq!(out.len(), text.len(), "{name}");
        if let Some(piece) = replaced {
            assert!(!out.contains(piece), "{name}: {piece} is kept");
        }
    }
}

/// Terms that cross the end of other values, so that the engine cuts those values and
/// mimics the part before the term (ticket 0077).
#[test]
fn terms_crossing_values_finish_under_v2() {
    let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
    let terms = ["acme-corp.com Falcon", "a.com x", "a_a", "1 Falcon"].map(String::from);
    let mut rules: Vec<Box<dyn Rule>> = vec![Box::new(TermRule::new(&terms).unwrap())];
    rules.extend(default_rules());
    let e = Engine::new(Pseudonymizer::new(&key), rules);
    let cases = [
        (
            "many crossed names",
            build("", "x.acme-corp.com Falcon ", ""),
            Some("Falcon"),
        ),
        (
            "one long url before a term",
            build("https://acme-corp.com/", "a/", "1 Falcon"),
            Some("Falcon"),
        ),
        (
            "one long name before a term",
            build("", "a.", "a.com x"),
            None,
        ),
        (
            "overlapping terms in names",
            build("", "a_", "a.com x"),
            None,
        ),
        (
            "crossed names in a query",
            build("https://acme-corp.com/?q=", "x.acme-corp.com Falcon,", ""),
            None,
        ),
    ];
    for (name, text, kept) in cases {
        let t = Instant::now();
        let out = e.obfuscate(&text);
        let took = t.elapsed();
        assert!(took < LIMIT, "{name}: {took:?}");
        assert_eq!(out.len(), text.len(), "{name}");
        if let Some(piece) = kept {
            assert!(!out.contains(piece), "{name}: {piece} is kept");
        }
    }
}

/// Terms that overlap themselves at every word, so that each occurrence overlaps the next,
/// and terms of which every match is skipped or starts inside a skipped one (ticket 0080).
///
/// The search of `sagiri/v2` finds every occurrence in time linear in the length of the
/// text. The engine then gets ranges whose lengths add up to about n * m for a text of n
/// bytes and a term of m bytes. Its check for line breaks takes O(log n) per range, but its
/// allowlist check of the parts of a merged term costs the length of each part, so the
/// engine is O(n * m) with a small constant, m at most 1000 characters. Hence the term of
/// the most characters allowed, with and without an allowlist, and with parts that differ
/// in non-ASCII case, which the allowlist matches one by one.
#[test]
fn terms_overlapping_themselves_finish_under_v2() {
    #[derive(PartialEq)]
    enum Want {
        /// The first and last occurrences are replaced. A piece of the text is no check
        /// here: the replacement of a merged term this long holds any short piece
        /// somewhere by chance.
        Replaced,
        /// The output is the input.
        Kept,
    }
    let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
    let longest_words = "a ".repeat(500);
    let longest_words = longest_words.trim();
    let long_letters = "b".repeat(1000);
    let mixed_case = build("", "a A ", "");
    // 999 characters of two bytes each, and the two spellings that start with either case.
    let accented = "\u{e9} ".repeat(500);
    let accented = accented.trim();
    let accented_mixed = "\u{e9} \u{c9} ".repeat(250);
    let accented_mixed = accented_mixed.trim();
    let accented_mixed_other = "\u{c9} \u{e9} ".repeat(250);
    let accented_mixed_other = accented_mixed_other.trim();
    let cases: [(&str, &str, String, &[&str], Want); 9] = [
        (
            "longest accented words, mixed case, both spellings allowed",
            accented,
            build("", "\u{e9} \u{c9} ", ""),
            &[accented_mixed, accented_mixed_other],
            Want::Kept,
        ),
        (
            "short words",
            "ab ab",
            build("", "ab ", ""),
            &[],
            Want::Replaced,
        ),
        (
            "longest words",
            longest_words,
            build("", "a ", ""),
            &[],
            Want::Replaced,
        ),
        (
            "longest words, other entry",
            longest_words,
            build("", "a ", ""),
            &["b b"],
            Want::Replaced,
        ),
        (
            "longest words, mixed case, other entry",
            longest_words,
            mixed_case.clone(),
            &["b b"],
            Want::Replaced,
        ),
        (
            "longest words, allowed",
            longest_words,
            build("", "a ", ""),
            &[longest_words],
            Want::Kept,
        ),
        (
            "longest words, mixed case, allowed",
            longest_words,
            mixed_case,
            &[longest_words],
            Want::Kept,
        ),
        (
            "skipped matches",
            &long_letters,
            build("", "b", ""),
            &[],
            Want::Kept,
        ),
        (
            "skipped words",
            "a a",
            build("b", "a ", ""),
            &[],
            Want::Replaced,
        ),
    ];
    for (name, term, text, allow, want) in cases {
        let mut rules: Vec<Box<dyn Rule>> =
            vec![Box::new(TermRule::new(&[term.to_string()]).unwrap())];
        rules.extend(default_rules());
        let entries: Vec<String> = allow.iter().map(|a| a.to_string()).collect();
        let e = Engine::new(Pseudonymizer::new(&key), rules)
            .with_allowlist(Allowlist::new(&entries).unwrap());
        let t = Instant::now();
        let out = e.obfuscate(&text);
        let took = t.elapsed();
        assert!(took < LIMIT, "{name}: {took:?}");
        assert_eq!(out.len(), text.len(), "{name}");
        let n = text.len();
        if want == Want::Replaced {
            assert_ne!(out[..12], text[..12], "{name}");
            assert_ne!(out[n - 12..], text[n - 12..], "{name}");
        } else {
            assert!(out == text, "{name}");
        }
    }
    for (name, term, text) in [
        ("longest words", longest_words, build("", "a ", "")),
        ("longest letters", &long_letters, build("", "b", "")),
    ] {
        let rule = TermRule::new(&[term.to_string()]).unwrap();
        let t = Instant::now();
        let found = rule.detect_for(&text, Scheme::V2);
        let took = t.elapsed();
        assert!(took < LIMIT, "{name}: {took:?}");
        if name == "longest words" {
            // Every second byte starts an occurrence, up to the last one.
            assert_eq!(found.len(), (text.len() - term.len()) / 2 + 1, "{name}");
        } else {
            assert!(found.is_empty(), "{name}");
        }
    }
}

/// Long runs of digit groups that the identifier formats nearly match (ticket 0090), with
/// every built-in format on. A rejected match is searched again from its next character,
/// which stays linear because every pattern has a fixed length.
#[test]
fn identifier_digit_groups_finish() {
    let mut rules: Vec<Box<dyn Rule>> = default_rules();
    let ids = ["ch_ahv", "us_ssn"].map(String::from);
    let last = rules.len() - 1;
    rules[last] = Box::new(IdentifierRule::new(Some(&ids), &[]).unwrap());
    let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
    let e = Engine::new(Pseudonymizer::new(&key), rules);
    let cases = [
        ("digits", build("", "7", ""), None),
        (
            "ssn groups joined by hyphens",
            build("", "219-09-", "9999"),
            None,
        ),
        (
            "ahv groups joined by dots",
            build("", "756.1234.", "5678.97"),
            None,
        ),
        (
            "digit groups joined by spaces",
            build("", "756 1234 ", ""),
            None,
        ),
        ("ssn keywords", build("", "SSN 1", ""), None),
        (
            "ssns between spaces",
            build("", "219 09 9999 ", ""),
            Some("219 09 9999"),
        ),
        (
            "ahv numbers between commas",
            build("", "756.1234.5678.97,", ""),
            Some("756.1234.5678.97"),
        ),
    ];
    for (name, text, replaced) in cases {
        let t = Instant::now();
        let out = e.obfuscate(&text);
        let took = t.elapsed();
        assert!(took < LIMIT, "{name}: {took:?}");
        assert_eq!(out.len(), text.len(), "{name}");
        if let Some(piece) = replaced {
            assert!(!out.contains(piece), "{name}: {piece} is kept");
        }
    }
}
