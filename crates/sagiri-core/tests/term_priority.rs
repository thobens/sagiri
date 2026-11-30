//! Terms that overlap values of other rules. Test key: bytes 0x00..=0x1f.
//!
//! The expected outputs of inputs without a term that crosses another value are those of
//! the engine before terms had priority; they must not change.

use sagiri_core::config::Allowlist;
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
}

/// The part of a value before the term keeps no more than the whole value kept: it is
/// mimicked as a whole and not searched again, so a label of the name that is also a
/// public suffix (`co.uk`, `dev`) is replaced, as it is in the whole name.
#[test]
fn cut_part_keeps_no_more_than_the_value() {
    let terms = [
        "acme-corp.com Falcon",
        "Project Falcon",
        "10 Falcon",
        "1111 Falcon",
        "1 Falcon",
    ];
    let e = engine_with(Scheme::V2, &terms);
    let cases = [
        // (text, term, at, output, parts of the original that the output must not keep,
        // kind of the finding of the part)
        (
            "x.build.acme-corp.com Falcon",
            "acme-corp.com Falcon",
            8,
            "u.amoba.asin-fipo.afe Onegal",
            &["build"][..],
            Kind::Hostname,
        ),
        (
            "secret-project.co.uk.acme-corp.com Falcon",
            "acme-corp.com Falcon",
            21,
            "esukeg-nineben.od.fe.asin-fipo.afe Onegal",
            &["secret", "project", ".co.", ".uk."][..],
            Kind::Hostname,
        ),
        (
            "https://payroll.dev.acme-corp.com Falcon",
            "acme-corp.com Falcon",
            20,
            "vovum://soranal.abi.asin-fipo.afe Onegal",
            &["payroll", ".dev."][..],
            Kind::Url,
        ),
        // A URL is mimicked as a whole, its scheme included.
        (
            "https://jane:pw@wiki.acme-corp.com/Project Falcon",
            "Project Falcon",
            35,
            "bizot://beso:be@itin.efik-zezi.egi/Zemoseb Nimili",
            &["https", "jane", "wiki", "acme", "corp", ".com"][..],
            Kind::Url,
        ),
        // The number of digits of each part of an address before the term stays.
        (
            "192.0.2.10 Falcon",
            "10 Falcon",
            8,
            "693.8.2.25 Goloto",
            &["192.0.2."][..],
            Kind::Ipv4,
        ),
        // A card number keeps its grouping, not its brand prefix.
        (
            "4111 1111 1111 1111 Falcon",
            "1111 Falcon",
            15,
            "7416 9315 9037 8693 Arosal",
            &["4111"][..],
            Kind::PaymentCard,
        ),
        // An IPv6 part keeps which positions hold a digit or a letter and where `::` is.
        (
            "2001:db8:abcd::1 Falcon",
            "1 Falcon",
            15,
            "9859:nu7:noro::5 Bemuli",
            &["2001", "db8", "abcd"][..],
            Kind::Ipv6,
        ),
    ];
    for (text, term, at, want, gone, kind) in cases {
        assert_term_replaced(&e, text, term, at);
        let out = e.obfuscate(text);
        assert_eq!(out, want, "{text}");
        for g in gone {
            assert!(!out.contains(g), "{text} -> {out} keeps {g}");
        }
        // One finding before the term: the part, of the kind of the value it was cut from.
        let findings = e.analyze(text);
        assert_eq!(findings.len(), 2, "{text}");
        assert_eq!(findings[0].span, 0..at, "{text}");
        assert_eq!(findings[0].kind, kind, "{text}");
    }
}

/// Where a term does not win over a value, the term stays as the value leaves it. These
/// are accepted limits (README, What is replaced, and what is not).
#[test]
fn terms_that_do_not_win() {
    let e = engine_with(Scheme::V2, &["Falcon"]);
    // Inside a query key: the URL wins, and the key stays.
    assert_eq!(
        e.obfuscate("https://build.acme-corp.com/?Falcon=1"),
        "https://isisa.redo-obud.com/?Falcon=3"
    );
}

/// One case of [`OVERLAPPING`].
type Overlap = (
    &'static [&'static str],
    &'static str,
    (usize, usize),
    &'static str,
    &'static str,
);

/// Terms that overlap each other, with inputs where they do. Each case: terms,
/// text, the byte range of the merged term, the output under `sagiri/v1`, the output
/// under `sagiri/v2`.
const OVERLAPPING: [Overlap; 6] = [
    (
        &["build.acme-corp.com", "acme-corp.com Falcon"],
        "build.acme-corp.com Falcon",
        (0, 26),
        "bazod.suvu-pigo.gun Falcon",
        "zutom.gota-feze.kef Mofovu",
    ),
    (
        &["build.acme-corp.com", "acme-corp.com Falcon"],
        "x.build.acme-corp.com Falcon",
        (2, 28),
        "b.ovone.fase-efup.com Falcon",
        "i.zutom.gota-feze.kef Mofovu",
    ),
    (
        &["acme-corp", "corp.com Falcon"],
        "acme-corp.com Falcon",
        (0, 20),
        "fase-efup.com Falcon",
        "asin-fipo.afe Onegal",
    ),
    (
        &["acme-corp", "corp.com Falcon"],
        "build.acme-corp.com Falcon",
        (6, 26),
        "ovone.fase-efup.com Falcon",
        "lilim.asin-fipo.afe Onegal",
    ),
    (
        &["acme-corp", "corp.com Falcon"],
        "x.build.acme-corp.com Falcon",
        (8, 28),
        "b.ovone.fase-efup.com Falcon",
        "u.amoba.asin-fipo.afe Onegal",
    ),
    // A chain of three terms, each overlapping the next.
    (
        &["alpha beta", "beta gamma", "gamma delta"],
        "x alpha beta gamma delta y",
        (2, 24),
        "x varil kofe azapi pifav y",
        "x kofin pipe ovasu nupek y",
    ),
];

#[test]
fn overlapping_terms_keep_no_byte() {
    for (terms, text, (start, end), _, want) in OVERLAPPING {
        let e = engine_with(Scheme::V2, terms);
        let out = e.obfuscate(text);
        assert_eq!(out, want, "{terms:?}: {text}");
        // The terms are merged into one term finding that covers both.
        let findings = e.analyze(text);
        let merged = &text[start..end];
        let f = findings
            .iter()
            .find(|f| f.kind == Kind::Term && f.span == (start..end))
            .unwrap_or_else(|| panic!("{terms:?}: no merged term in {text:?}"));
        for term in terms {
            assert!(merged.contains(term), "{terms:?}: {text}");
        }
        // Its replacement is that of the merged text as a term of its own.
        assert_eq!(
            f.replacement,
            engine_with(Scheme::V2, &[merged]).obfuscate(merged),
            "{terms:?}: {text}"
        );
        // No word of either term stays.
        for word in terms.iter().flat_map(|t| t.split(['.', '-', ' '])) {
            assert!(!out.contains(word), "{text} -> {out} keeps {word}");
        }
    }
}

/// The allowlist keeps a merged term only if it keeps every term in it on its own. An
/// entry equal to the merged text keeps nothing, and an allowed term merged with one that
/// is not allowed is replaced with it.
#[test]
fn merged_term_is_allowed_only_through_its_parts() {
    let cases: [(&[&str], &str, &[&str], bool); 6] = [
        (
            &["alpha beta", "beta gamma"],
            "x alpha beta gamma y",
            &["alpha beta gamma"],
            false,
        ),
        (
            &["alpha beta", "beta gamma"],
            "x alpha beta gamma y",
            &["alpha beta"],
            false,
        ),
        (
            &["alpha beta", "beta gamma"],
            "x alpha beta gamma y",
            &["beta gamma"],
            false,
        ),
        (
            &["alpha beta", "beta gamma"],
            "x alpha beta gamma y",
            &["alpha beta", "beta gamma"],
            true,
        ),
        (
            &["build.acme", "acme.example"],
            "x build.acme.example y",
            &["build.acme.example"],
            false,
        ),
        (
            &["build.acme", "acme.example"],
            "x build.acme.example y",
            &["build.acme", "acme.example"],
            true,
        ),
    ];
    for (terms, text, allow, kept) in cases {
        let entries: Vec<String> = allow.iter().map(|a| a.to_string()).collect();
        let e = engine_with(Scheme::V2, terms).with_allowlist(Allowlist::new(&entries).unwrap());
        let out = e.obfuscate(text);
        if kept {
            assert_eq!(out, text, "{allow:?}");
        } else {
            // Replaced as without the allowlist, every byte of every term included.
            assert_eq!(
                out,
                engine_with(Scheme::V2, terms).obfuscate(text),
                "{allow:?}"
            );
            for word in terms.iter().flat_map(|t| t.split(['.', ' '])) {
                assert!(!out.contains(word), "{allow:?}: {out} keeps {word}");
            }
        }
    }
    // A term wholly inside the terms that extend the merged term does not count: with
    // those allowed it stays, as a term inside an allowed term does.
    let entries = ["alpha beta".to_string(), "beta gamma".to_string()];
    let e = engine_with(Scheme::V2, &["alpha beta", "beta gamma", "beta"])
        .with_allowlist(Allowlist::new(&entries).unwrap());
    assert_eq!(e.obfuscate("x alpha beta gamma y"), "x alpha beta gamma y");
    assert_ne!(e.obfuscate("x beta y"), "x beta y");
    // A term on its own is still kept by its entry.
    let e = engine_with(Scheme::V2, &["alpha beta", "beta gamma"])
        .with_allowlist(Allowlist::new(&["alpha beta".to_string()]).unwrap());
    assert_eq!(e.obfuscate("x alpha beta y"), "x alpha beta y");
}

#[test]
fn sagiri_v1_keeps_overlapping_terms_as_before() {
    for (terms, text, _, want, _) in OVERLAPPING {
        let e = engine_with(Scheme::V1, terms);
        assert_eq!(e.obfuscate(text), want, "{terms:?}: {text}");
    }
}

/// Terms of which one lies inside the other, or that do not overlap, are not merged: the
/// output is that of the engine before overlapping terms were merged.
#[test]
fn terms_that_do_not_overlap_partially_are_unchanged() {
    let terms = [
        "build.acme-corp.com",
        "acme-corp.com Falcon",
        "Falcon",
        "build",
    ];
    let e = engine_with(Scheme::V2, &terms);
    for (text, want) in [
        (
            "see build.acme-corp.com and Falcon",
            "see nefak.usom-mife.uno and Kavuvo",
        ),
        ("acme-corp.com Falcon", "asin-fipo.afe Onegal"),
        ("build build.acme-corp.com", "peduz nefak.usom-mife.uno"),
        ("build/acme-corp.com Falcon", "peduz/asin-fipo.afe Onegal"),
        ("Falcon build.acme-corp.com", "Kavuvo nefak.usom-mife.uno"),
    ] {
        assert_eq!(e.obfuscate(text), want, "{text}");
    }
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
