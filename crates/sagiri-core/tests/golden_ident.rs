//! Golden vectors for the identifier rule (tickets 0090, 0091 and 0092), under
//! `sagiri/v1` and `sagiri/v2`. Test key: bytes 0x00..=0x1f.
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

/// The formats of ticket 0092: the Dutch BSN, the French NIR and the UK National
/// Insurance number.
fn national_engine(scheme: Scheme) -> Engine {
    let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(scheme);
    let ids = ["nl_bsn", "fr_nir", "uk_nino"].map(String::from);
    Engine::new(
        Pseudonymizer::new(&key),
        vec![Box::new(IdentifierRule::new(Some(&ids), &[]).unwrap())],
    )
}

fn check_national(scheme: Scheme, cases: &[(&str, &str)]) {
    let e = national_engine(scheme);
    for (input, want) in cases {
        assert_eq!(e.obfuscate(input), *want, "{scheme}: {input}");
    }
}

#[test]
fn bsn_vectors_v1() {
    check_national(
        Scheme::V1,
        &[
            ("111222333", "983056626"),
            ("1234.56.782", "2622.09.421"),
            ("999 999 990", "940 361 000"),
        ],
    );
}

#[test]
fn nir_vectors_v1() {
    check_national(
        Scheme::V1,
        &[
            ("2 55 08 14 168 025 38", "2 96 53 34 902 623 35"),
            ("185057800608491", "181055024539858"),
            ("2 93 01 75 123 456 52", "2 62 25 03 405 709 36"),
        ],
    );
}

#[test]
fn nino_vectors_v1() {
    check_national(
        Scheme::V1,
        &[
            ("AB 12 34 56 C", "PH 23 16 62 B"),
            ("NINO: JG103259A", "NINO: BS015520B"),
            ("ce 98 76 54 d", "aa 68 82 96 b"),
        ],
    );
}

#[test]
fn bsn_vectors_v2() {
    check_national(
        Scheme::V2,
        &[
            ("111222333", "948058031"),
            ("1234.56.782", "4079.27.943"),
            ("999 999 990", "556 843 861"),
        ],
    );
}

#[test]
fn nir_vectors_v2() {
    check_national(
        Scheme::V2,
        &[
            ("2 55 08 14 168 025 38", "1 53 86 42 596 563 07"),
            ("185057800608491", "284633003795825"),
            ("2 93 01 75 123 456 52", "2 69 40 99 038 106 30"),
        ],
    );
}

#[test]
fn nino_vectors_v2() {
    check_national(
        Scheme::V2,
        &[
            ("AB 12 34 56 C", "LT 30 30 07 B"),
            ("NINO: JG103259A", "NINO: RN077155B"),
            ("ce 98 76 54 d", "te 60 80 76 b"),
        ],
    );
}
