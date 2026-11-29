//! Terms that overlap values of other rules. Test key: bytes 0x00..=0x1f.
//!
//! The expected outputs of inputs without a term that crosses another value are those of
//! the engine before terms had priority; they must not change.

use sagiri_core::engine::Engine;
use sagiri_core::key::{Key, Scheme};
use sagiri_core::pseudo::Pseudonymizer;
use sagiri_core::rule::{Kind, Rule};
use sagiri_core::rules::default_rules;
use sagiri_core::rules::term::TermRule;

const TERMS: [&str; 4] = [
    "build.acme-corp.com Falcon",
    "acme-corp.com_secretx",
    "Project Falcon",
    "Falcon",
];

fn test_engine(scheme: Scheme) -> Engine {
    engine_with(scheme, &TERMS)
}

fn engine_with(scheme: Scheme, terms: &[&str]) -> Engine {
    let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(scheme);
    let terms: Vec<String> = terms.iter().map(|t| t.to_string()).collect();
    let mut rules: Vec<Box<dyn Rule>> = vec![Box::new(TermRule::new(&terms).unwrap())];
    rules.extend(default_rules());
    Engine::new(Pseudonymizer::new(&key), rules)
}

/// `text` with the term `term` at byte `at`: the term is one finding of its own, replaced
/// as it is on its own, and no part of it is in the output.
fn assert_term_replaced(e: &Engine, text: &str, term: &str, at: usize) {
    assert_eq!(&text[at..at + term.len()], term);
    let findings = e.analyze(text);
    let f = findings
        .iter()
        .find(|f| f.kind == Kind::Term && f.span == (at..at + term.len()))
        .unwrap_or_else(|| panic!("no term finding in {text:?}"));
    assert_eq!(f.replacement, e.obfuscate(term), "{text}");
    let out = e.obfuscate(text);
    let tail = term.rsplit([' ', '_', '.']).next().unwrap();
    assert!(!out.contains(tail), "{text} -> {out}");
}

#[test]
fn term_wins_over_an_overlapping_name() {
    let e = test_engine(Scheme::V2);
    let cases = [
        // A name that starts before the term.
        (
            "x.build.acme-corp.com Falcon",
            "build.acme-corp.com Falcon",
            2,
            "i.zutom.gota-feze.kef Mofovu",
        ),
        // A `_` joins a label to the term.
        (
            "ci_build.acme-corp.com Falcon",
            "build.acme-corp.com Falcon",
            3,
            "ad_zutom.gota-feze.kef Mofovu",
        ),
        // The name ends inside the term, before the `_` of its last label.
        (
            "ab_acme-corp.com_secretx",
            "acme-corp.com_secretx",
            3,
            "to_atob-atob.epu_gegisuz",
        ),
    ];
    for (text, term, at, want) in cases {
        assert_term_replaced(&e, text, term, at);
        assert_eq!(e.obfuscate(text), want, "{text}");
    }
}

#[test]
fn term_wins_over_other_values_that_start_before_it() {
    let e = test_engine(Scheme::V2);
    let cases = [
        // The URL is found again before the term, with its usual host and userinfo.
        (
            "https://jane:pw@wiki.acme-corp.com/Project Falcon",
            "Project Falcon",
            35,
            "https://inik:af@zevo.redo-obud.com/Zemoseb Nimili",
        ),
        // The part before the term is not a name on its own: it is mimicked.
        (
            "db01.acme-corp.com_secretx",
            "acme-corp.com_secretx",
            5,
            "ve54.atob-atob.epu_gegisuz",
        ),
        // The local part is mimicked, not left in the clear.
        (
            "jane@build.acme-corp.com Falcon",
            "build.acme-corp.com Falcon",
            5,
            "inud@zutom.gota-feze.kef Mofovu",
        ),
    ];
    for (text, term, at, want) in cases {
        assert_term_replaced(&e, text, term, at);
        assert_eq!(e.obfuscate(text), want, "{text}");
    }
    // The URL before the term gets the replacement it gets on its own.
    let url = e.obfuscate("https://jane:pw@wiki.acme-corp.com/");
    assert!(e.obfuscate(cases[0].0).starts_with(&url));
}

#[test]
fn sagiri_v1_resolves_overlaps_as_before() {
    // Without the term `Falcon`, which hides what the longer term leaves.
    let e = engine_with(Scheme::V1, &TERMS[..2]);
    for (text, want) in [
        (
            "x.build.acme-corp.com Falcon",
            "b.ovone.fase-efup.com Falcon",
        ),
        (
            "ci_build.acme-corp.com Falcon",
            "ci_simin.adem-naku.fov Esibig",
        ),
        ("ab_acme-corp.com_secretx", "ab_leni-doze.ofu_lekipul"),
    ] {
        assert_eq!(e.obfuscate(text), want, "{text}");
    }
}

#[test]
fn inputs_without_crossing_terms_are_unchanged() {
    let inputs = [
        "https://wiki.acme-corp.com/Falcon/x",
        "https://build.acme-corp.com/?Falcon=1",
        "build.acme-corp.com Falcon",
        "Falcon on build.acme-corp.com",
        "jane@acme-corp.com Falcon",
        "Project Falcon.acme-corp.com",
        "x.build.acme-corp.com Falconry",
        "192.0.2.10 Falcon, +44 20 7946 0958 Falcon",
        "4111 1111 1111 1111 Project Falcon",
        "ci_build.acme-corp.com and ab_acme-corp.com_old",
        "see acme-corp.com_secretx and Falcon",
    ];
    let v1 = [
        "https://bedi.fase-efup.com/Nonopi/x",
        "https://ovone.fase-efup.com/?Falcon=7",
        "simin.adem-naku.fov Esibig",
        "Nonopi on ovone.fase-efup.com",
        "ekom@fase-efup.com Nonopi",
        "Olipumi Mesura.acme-corp.com",
        "b.ovone.fase-efup.com Falconry",
        "31.186.109.208 Nonopi, +44 54 8368 0537 Nonopi",
        "4304 2320 3316 5444 Olipumi Mesura",
        "ci_ovone.fase-efup.com and ab_fase-efup.com_old",
        "see leni-doze.ofu_lekipul and Nonopi",
    ];
    let v2 = [
        "https://zevo.redo-obud.com/Kavuvo/x",
        "https://isisa.redo-obud.com/?Falcon=3",
        "zutom.gota-feze.kef Mofovu",
        "Kavuvo on isisa.redo-obud.com",
        "tita@redo-obud.com Kavuvo",
        "Zemoseb Nimili.acme-corp.com",
        "t.isisa.redo-obud.com Falconry",
        "124.248.13.137 Kavuvo, +44 98 7799 8325 Kavuvo",
        "4045 9407 6483 4541 Zemoseb Nimili",
        "op_otosi.redo-obud.com and na_ibav-rope.com_old",
        "see atob-atob.epu_gegisuz and Kavuvo",
    ];
    for (scheme, wants) in [(Scheme::V1, v1), (Scheme::V2, v2)] {
        let e = test_engine(scheme);
        for (text, want) in inputs.iter().zip(wants) {
            assert_eq!(e.obfuscate(text), want, "{scheme}: {text}");
        }
    }
}
