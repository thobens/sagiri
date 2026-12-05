//! Golden vectors under the scheme `sagiri/v2`. Test key: bytes 0x00..=0x1f.
//!
//! The inputs are those of the `sagiri/v1` vectors in the other `golden_*.rs` files; the
//! outputs differ because the label begins every HMAC input. The tickets that change a rule
//! under `sagiri/v2` add their vectors here.
//!
//! Until a release has shipped `sagiri/v2`, the tickets that change rules under it (0052,
//! 0070 and the one for query values) may change these vectors. Once a release has shipped
//! it, the vectors are frozen: changing any expected value is then a breaking change, since
//! the replacements of every key with this scheme change.

use sagiri_core::engine::Engine;
use sagiri_core::key::{Key, Scheme};
use sagiri_core::pseudo::Pseudonymizer;
use sagiri_core::rule::{Kind, Rule};
use sagiri_core::rules::default_rules;
use sagiri_core::rules::term::TermRule;

fn test_bytes() -> [u8; 32] {
    std::array::from_fn(|i| i as u8)
}

fn key(scheme: Scheme) -> Key {
    Key::from_bytes(test_bytes()).with_scheme(scheme)
}

fn engine(scheme: Scheme) -> Engine {
    let terms = ["Acme Corp", "Project Falcon", "Zorblax"].map(String::from);
    let mut rules: Vec<Box<dyn Rule>> = vec![Box::new(TermRule::new(&terms).unwrap())];
    rules.extend(default_rules());
    Engine::new(Pseudonymizer::new(&key(scheme)), rules)
}

fn test_pseudo() -> Pseudonymizer {
    Pseudonymizer::new(&key(Scheme::V2))
}

fn test_engine() -> Engine {
    engine(Scheme::V2)
}

fn check(cases: &[(&str, &str)]) {
    let e = test_engine();
    for (input, want) in cases {
        assert_eq!(e.obfuscate(input), *want, "{input}");
    }
}

#[test]
fn stream_vectors() {
    let p = test_pseudo();
    let cases: [(&str, &[u8], [u8; 16]); 3] = [
        (
            "ip",
            b"192.0.2.1",
            [
                0x2c, 0x0d, 0x24, 0x6d, 0xab, 0xaa, 0xcf, 0x7b, 0x2e, 0x3d, 0x8a, 0xee, 0xf0, 0x2f,
                0xfc, 0x90,
            ],
        ),
        (
            "host",
            b"git.acme.com",
            [
                0x32, 0x5f, 0x29, 0xa2, 0x66, 0xe1, 0x54, 0x86, 0xc5, 0x6f, 0x92, 0xc0, 0xac, 0x0f,
                0x78, 0xb6,
            ],
        ),
        (
            "x",
            b"",
            [
                0xa5, 0xfb, 0x0a, 0xe5, 0x6b, 0x94, 0xd0, 0x3f, 0xb3, 0x0b, 0xc6, 0x4d, 0x1c, 0xfc,
                0x8c, 0x99,
            ],
        ),
    ];
    for (domain, input, expected) in cases {
        let mut got = [0u8; 16];
        p.stream(domain, input).fill(&mut got);
        assert_eq!(got, expected, "stream {domain}");
    }
}

#[test]
fn permute_vectors() {
    let p = test_pseudo();
    let cases: [(&str, u32, u64, u64); 5] = [
        ("ip4", 32, 3_221_225_985, 3_284_067_988),
        ("ip4", 32, 0, 1_947_320_040),
        ("card", 11, 1234, 686),
        ("odd", 33, 4_294_967_296, 2_869_604_912),
        ("small", 2, 3, 0),
    ];
    for (domain, bits, value, expected) in cases {
        assert_eq!(p.permute(domain, bits, value), expected, "{domain} {value}");
    }
}

#[test]
fn mimic_vectors() {
    let p = test_pseudo();
    let cases: [(&str, &[u8], &str, &str); 5] = [
        ("term", b"acme", "acme", "opes"),
        ("term", b"acme", "ACME", "OPES"),
        (
            "term",
            b"Project Phoenix",
            "Project Phoenix",
            "Zamebap Luzulip",
        ),
        ("num", b"x", "12-34 AB9", "97-84 PE4"),
        ("uni", b"u", "Zoë 7", "Fug 0"),
    ];
    for (domain, seed, shape, expected) in cases {
        assert_eq!(p.mimic(domain, seed, shape), expected, "{shape}");
    }
}

/// Under `sagiri/v2` the first attempt for seed "4" yields "7" itself, so this vector locks
/// the retry encoding. The seed differs from the `sagiri/v1` vector, whose first attempt
/// under this scheme is no retry.
#[test]
fn mimic_retry_vector() {
    assert_eq!(test_pseudo().mimic("d", b"4", "7"), "1");
}

/// Under `sagiri/v2` the first attempt for seed "103" yields "42" itself.
#[test]
fn mimic_retry_vector_two_digits() {
    assert_eq!(test_pseudo().mimic("d", b"103", "42"), "63");
}

#[test]
fn ip_vectors() {
    check(&[
        ("10.1.2.3", "10.158.50.105"),
        ("172.16.5.6", "172.24.5.7"),
        ("192.168.1.10", "192.168.77.168"),
        ("169.254.9.9", "169.254.26.54"),
        ("100.64.0.1", "100.75.3.168"),
        ("198.51.100.7", "37.128.80.39"),
        ("fe80::1234:5678", "fe80::5f57:80b9:417b:2dc2"),
        ("fd12:3456::1", "fdd5:44ce:2da0:6dfb:2a17:4409:8b48:5b2e"),
        ("2001:db8::1", "3f27:27d1:f7ef:49f0:3096:5d3:85e1:32d2"),
        ("64:ff9b::1", "64:b7a3:9e25:5d29:95de:12f0:d8d3:ed9a"),
        ("::ffff:192.168.1.10", "::ffff:192.168.77.168"),
    ]);
}

#[test]
fn hostname_vectors() {
    check(&[
        ("acme.com", "igum.com"),
        ("git.acme.com", "ize.igum.com"),
        ("www.acme.co.uk", "zin.mama.co.uk"),
        ("db-prod-01.corp.internal", "ta-ubis-41.bafa.internal"),
        ("ACME.github.io", "IDOM.github.io"),
    ]);
}

#[test]
fn url_vectors() {
    check(&[
        (
            "https://git.acme.com/team/repo",
            "https://ize.igum.com/team/repo",
        ),
        (
            "postgres://admin:s3cret@db01.corp.internal:5432/app?sslmode=require",
            "postgres://bavun:e3sugo@id33.bafa.internal:5432/app?sslmode=abaseso",
        ),
        (
            "http://10.0.0.5:8080/nodes/10.0.0.6?peer=10.0.0.7#top",
            "http://10.237.193.53:8080/nodes/10.12.124.133?peer=10.220.85.96#top",
        ),
        (
            "https://acme.com/?q=ab%2Fcd%41ef&r=https%3A%2F%2Fgit.acme.com%2F",
            "https://igum.com/?q=su%2Fap%41fi&r=https%3A%2F%2Fize.igum.com%2F",
        ),
    ]);
}

/// Under `sagiri/v2` a host keeps only a known suffix: a last label that is neither in the
/// public suffix list nor an internal suffix is replaced like the others (ticket 0052).
#[test]
fn unknown_suffix_vectors() {
    check(&[
        (
            "http://payments.acme-prod:8080/health",
            "http://ezorudum.ezog-datu:8080/health",
        ),
        ("http://db01.acme/x", "http://ud53.ubot/x"),
        (
            "http://jenkins.office.acme/job/1",
            "http://vavolef.unokag.ubot/job/1",
        ),
        ("http://www.acme.co.uk/", "http://zin.mama.co.uk/"),
        ("http://db01.corp/", "http://vi84.corp/"),
    ]);
}

/// Under `sagiri/v2` an IPv4 address inside a hostname gets the replacement of the bare
/// address, in the notation of the name (ticket 0070). The last line is the bare address.
#[test]
fn address_in_name_vectors() {
    check(&[
        ("10.20.30.40.nip.io", "10.93.8.18.imu.io"),
        ("40.30.20.10.in-addr.arpa", "18.8.93.10.in-addr.arpa"),
        ("ip-10-20-30-40.ec2.internal", "ug-10-93-8-18.er7.internal"),
        ("10.20.30.40", "10.93.8.18"),
    ]);
}

/// Under `sagiri/v2` a label that a wildcard entry of the public suffix list matches
/// (`*.compute-1.amazonaws.com`) and that holds an address is replaced; the suffix to its
/// right is kept (ticket 0076). The last line is the bare address.
#[test]
fn address_under_wildcard_suffix_vectors() {
    check(&[
        (
            "ec2-198-51-100-7.compute-1.amazonaws.com",
            "me9-37-128-80-39.compute-1.amazonaws.com",
        ),
        ("198.51.100.7", "37.128.80.39"),
    ]);
}

/// Under `sagiri/v2` a label left of the last may hold `_`, which stays in place; a name
/// with `_` right after `::` is code (ticket 0075). The bare name and the host of a URL
/// get one replacement. A `_` before a dashed address ends a part as a `-` does.
#[test]
fn underscore_vectors() {
    check(&[
        ("my_build.acme-corp.com", "pa_tezak.redo-obud.com"),
        (
            "http://my_build.acme-corp.com/",
            "http://pa_tezak.redo-obud.com/",
        ),
        ("_ldap._tcp.acme-corp.com", "_ldap._daz.redo-obud.com"),
        (
            "build.acme-corp.com_backup.tar.gz",
            "isisa.redo-obud.com_backup.tar.gz",
        ),
        ("std::net_util.io", "std::net_util.io"),
        ("ip_10-20-30-40.ec2.internal", "tu_10-93-8-18.er7.internal"),
    ]);
}

#[test]
fn email_vectors() {
    check(&[
        ("john.doe@acme.com", "bafa.uti@igum.com"),
        ("John.Doe@ACME.com", "Bafa.Uti@IGUM.com"),
        (
            "first_last+tag-1@mail.acme.co.uk",
            "ulevi_zudu+rap-6@bofu.mama.co.uk",
        ),
        ("jane@example.com", "dama@example.com"),
        ("ops-team@db01.corp.internal", "omu-volo@id33.bafa.internal"),
    ]);
}

#[test]
fn card_vectors() {
    check(&[
        ("4111 1111 1111 1111", "4045 9407 6483 4541"),
        ("378282246310005", "373371330924808"),
        ("6011-1111-1111-1117", "6011-8768-0939-4841"),
    ]);
}

#[test]
fn iban_vectors() {
    check(&[
        ("DE89 3704 0044 0532 0130 00", "DE06 0628 8561 9959 8036 17"),
        ("GB82WEST12345698765432", "GB52DEWQ54731543365224"),
        ("fr1420041010050500013m02606", "fr7755111649749839392q03148"),
    ]);
}

#[test]
fn phone_vectors() {
    check(&[
        ("+41 79 123 45 67", "+41 57 089 25 28"),
        ("+41 (0)79 123 45 67", "+41 (0)57 089 25 28"),
        ("+1 (415) 555-0132", "+1 (221) 236-5223"),
        ("+44 20 7946 0958", "+44 98 7799 8325"),
    ]);
}

#[test]
fn term_vectors() {
    check(&[
        ("Acme Corp", "Moza Akuv"),
        ("ACME CORP", "MOZA AKUV"),
        ("Project Falcon", "Zemoseb Nimili"),
        ("zorblax", "gapudar"),
    ]);
}

/// The same key under the two schemes gives different outputs for every kind, so the
/// replacements of one scheme do not reveal those of the other.
#[test]
fn schemes_are_not_linkable() {
    let cases: [(Kind, &str); 10] = [
        (Kind::Term, "Project Falcon"),
        (Kind::Url, "https://git.acme.com/team/repo"),
        (Kind::Email, "john.doe@acme.com"),
        (Kind::Ipv4, "192.0.2.10"),
        (Kind::Ipv6, "2001:db8::1"),
        (Kind::Hostname, "git.acme.com"),
        (Kind::PaymentCard, "4111 1111 1111 1111"),
        (Kind::Iban, "DE89 3704 0044 0532 0130 00"),
        (Kind::Phone, "+41 79 123 45 67"),
        (Kind::Identifier, "756.1234.5678.97"),
    ];
    assert_eq!(cases.map(|(k, _)| k), Kind::ALL);
    let v1 = engine(Scheme::V1);
    let v2 = engine(Scheme::V2);
    for (kind, input) in cases {
        let a = v1.analyze(input);
        let b = v2.analyze(input);
        assert_eq!(a.len(), 1, "{input}");
        assert_eq!(b.len(), 1, "{input}");
        assert_eq!((a[0].kind, b[0].kind), (kind, kind), "{input}");
        assert_ne!(a[0].replacement, b[0].replacement, "{input}");
        assert_ne!(v1.obfuscate(input), v2.obfuscate(input), "{input}");
    }
}
