//! Golden vectors for the identifier rule (tickets 0090 and 0091), under `sagiri/v1` and
//! `sagiri/v2`. Test key: bytes 0x00..=0x1f.
//!
//! Changing any expected value here is a breaking change: every user's replacements change.

use sagiri_core::config::CustomFormat;
use sagiri_core::engine::Engine;
use sagiri_core::key::{Key, Scheme};
use sagiri_core::pseudo::Pseudonymizer;
use sagiri_core::rules::ident::IdentifierRule;

fn engine(scheme: Scheme) -> Engine {
    let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(scheme);
    let ids = ["ch_ahv", "us_ssn"].map(String::from);
    Engine::new(
        Pseudonymizer::new(&key),
        vec![Box::new(IdentifierRule::new(Some(&ids), &[]).unwrap())],
    )
}

fn check(scheme: Scheme, cases: &[(&str, &str)]) {
    let e = engine(scheme);
    for (input, want) in cases {
        assert_eq!(e.obfuscate(input), *want, "{scheme}: {input}");
    }
}

#[test]
fn ahv_vectors_v1() {
    check(
        Scheme::V1,
        &[
            ("756.1234.5678.97", "756.1802.8872.80"),
            ("756 0000 0000 02", "756 9972 5719 23"),
            ("7569876543217", "7564132947761"),
        ],
    );
}

#[test]
fn ssn_vectors_v1() {
    check(
        Scheme::V1,
        &[
            ("078-05-1120", "423-19-3550"),
            ("219 09 9999", "687 11 4106"),
            ("SSN: 123456789", "SSN: 730901720"),
        ],
    );
}

#[test]
fn ahv_vectors_v2() {
    check(
        Scheme::V2,
        &[
            ("756.1234.5678.97", "756.8035.1566.57"),
            ("756 0000 0000 02", "756 7174 4322 57"),
            ("7569876543217", "7565146084824"),
        ],
    );
}

#[test]
fn ssn_vectors_v2() {
    check(
        Scheme::V2,
        &[
            ("078-05-1120", "353-34-3354"),
            ("219 09 9999", "191 72 3716"),
            ("SSN: 123456789", "SSN: 831758775"),
        ],
    );
}

/// Formats of the user's own (ticket 0091), under the domain `id-custom/<id>`.
fn custom_engine(scheme: Scheme) -> Engine {
    let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(scheme);
    let formats = [
        CustomFormat {
            id: "acme_employee".into(),
            pattern: "EMP-######".into(),
            separators: Some(vec!["-".into(), "".into()]),
            checksum: Some("luhn".into()),
            ..CustomFormat::default()
        },
        CustomFormat {
            id: "acme_contract".into(),
            pattern: "CT ?? ####".into(),
            keep: 2,
            ..CustomFormat::default()
        },
    ];
    Engine::new(
        Pseudonymizer::new(&key),
        vec![Box::new(IdentifierRule::new(Some(&[]), &formats).unwrap())],
    )
}

fn check_custom(scheme: Scheme, cases: &[(&str, &str)]) {
    let e = custom_engine(scheme);
    for (input, want) in cases {
        assert_eq!(e.obfuscate(input), *want, "{scheme}: {input}");
    }
}

#[test]
fn custom_vectors_v1() {
    check_custom(
        Scheme::V1,
        &[
            ("EMP-123455", "EMP-002964"),
            ("EMP000000", "EMP393975"),
            ("emp-987651", "emp-882704"),
            ("CT AB 1234", "CT AB 9780"),
        ],
    );
}

#[test]
fn custom_vectors_v2() {
    check_custom(
        Scheme::V2,
        &[
            ("EMP-123455", "EMP-376061"),
            ("EMP000000", "EMP945840"),
            ("emp-987651", "emp-784397"),
            ("CT AB 1234", "CT AB 5988"),
        ],
    );
}
