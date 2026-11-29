//! Inputs that once took time quadratic in their length. Test key: bytes 0x00..=0x1f.
//!
//! No exact timing: a quadratic path takes minutes at these sizes in a debug build, a
//! linear one well under a second, so a generous bound separates them.

use std::time::{Duration, Instant};

use sagiri_core::engine::Engine;
use sagiri_core::key::{Key, Scheme};
use sagiri_core::pseudo::Pseudonymizer;
use sagiri_core::rule::Rule;
use sagiri_core::rules::default_rules;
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
