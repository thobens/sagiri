//! A URL in an unquoted CSV or `;`-separated field ends at the separator, so the values in
//! the next fields are replaced by their own rules. Test key: bytes 0x00..=0x1f.

use sagiri_core::engine::Engine;
use sagiri_core::key::Key;
use sagiri_core::pseudo::Pseudonymizer;
use sagiri_core::rules::default_rules;

fn test_engine() -> Engine {
    let mut b = [0u8; 32];
    for (i, x) in b.iter_mut().enumerate() {
        *x = i as u8;
    }
    Engine::new(Pseudonymizer::new(&Key::from_bytes(b)), default_rules())
}

/// The host of the first `https://` URL in `text`, up to the next separator.
fn url_host(text: &str) -> &str {
    let rest = text.split_once("https://").expect("a URL").1;
    rest.split([',', ';', '/']).next().unwrap()
}

#[test]
fn values_after_a_url_field_are_replaced() {
    let e = test_engine();
    let bare = e.obfuscate("https://www.acme-corp.com");
    let host = url_host(&bare);
    assert_ne!(host, "www.acme-corp.com");

    // `+44 20 7946 0958` is in the range Ofcom keeps for drama: no real subscriber.
    let cases = [
        (
            "Acme AG,https://www.acme-corp.com,+44 20 7946 0958,info@acme-corp.com",
            "+44 20 7946 0958",
        ),
        (
            "https://deploy:a,b@build.acme-corp.com,4111111111111111",
            "4111111111111111",
        ),
        (
            "https://www.acme-corp.com,4111111111111111",
            "4111111111111111",
        ),
        (
            "https://www.acme-corp.com;DE89370400440532013000",
            "DE89370400440532013000",
        ),
    ];
    for (text, value) in cases {
        let out = e.obfuscate(text);
        assert!(!out.contains("acme-corp.com"), "{text}");
        assert!(!out.contains(value), "{text}");
        if text.contains("www.") {
            assert_eq!(url_host(&out), host, "{text}");
        }
    }
}

#[test]
fn url_in_the_next_field_is_replaced() {
    let e = test_engine();
    let cases = [
        (
            "https://www.acme-corp.com;https://git.acme-corp.com/reset?token=s3cretvalue",
            "s3cretvalue",
        ),
        (
            "https://www.acme-corp.com|http://192.0.2.40:8080/x?id=12345",
            "12345",
        ),
    ];
    for (text, value) in cases {
        let out = e.obfuscate(text);
        assert!(!out.contains("acme-corp.com"), "{text}");
        assert!(!out.contains(value), "{text}");
        assert_eq!(e.analyze(text).len(), 2, "{text}");
    }
    let out = e.obfuscate(cases[1].0);
    assert!(!out.contains("192.0.2.40"), "{}", cases[1].0);
}

/// The lines that kept their token between tickets 0044 and 0073.
const QUERY_AFTER_CUT: [&str; 4] = [
    "https://www.acme-corp.com;git.acme-corp.com/reset?token=s3cretvalue",
    "https://www.acme-corp.com,reset?token=s3cretvalue",
    "https://www.acme-corp.com;/reset?token=s3cretvalue",
    "https://www.acme-corp.com;1https://git.acme-corp.com/?token=s3cretvalue",
];

#[test]
fn query_after_cut_url_is_replaced() {
    let e = test_engine();
    let www = e.obfuscate("https://www.acme-corp.com");
    let host = url_host(&www);
    for text in QUERY_AFTER_CUT {
        let out = e.obfuscate(text);
        assert!(!out.contains("s3cretvalue"), "{text}");
        assert!(!out.contains("acme-corp.com"), "{text}");
        assert_eq!(url_host(&out), host, "{text}");
    }
}

/// The example of `README.md`: the path of the field after a cut URL stays.
#[test]
fn path_after_a_cut_url_stays() {
    let e = test_engine();
    let text = "https://www.acme-corp.com;git.acme-corp.com/reset/abc123def456?token=s3cretvalue";
    let out = e.obfuscate(text);
    assert!(!out.contains("acme-corp.com"), "{out}");
    assert!(!out.contains("s3cretvalue"), "{out}");
    let git = e.obfuscate("git.acme-corp.com");
    let field = format!(";{git}/reset/abc123def456?token=");
    assert!(out.contains(&field), "{out}");
}

/// The example of `README.md`: a query in a later field stays, as on its own.
#[test]
fn query_in_a_later_field_stays() {
    let e = test_engine();
    let www = e.obfuscate("https://www.acme-corp.com");
    let text = "https://www.acme-corp.com;acme;x?token=s3cretvalue";
    assert_eq!(e.obfuscate(text), format!("{www};acme;x?token=s3cretvalue"));
    // A `#` before the `?` leaves no query.
    let text = "https://www.acme-corp.com,x#frag?a=s3cretvalue";
    assert_eq!(e.obfuscate(text), format!("{www},x#frag?a=s3cretvalue"));
}

/// Lines in which a wider query of the field after a cut URL pushed out values that the
/// other rules replace: each of these values still gets its replacement on its own.
#[test]
fn values_around_the_query_after_a_cut_url_keep_their_replacements() {
    let e = test_engine();
    let cases = [
        (
            "https://user:pw@acme-corp.com;?;192.0.2.40,reset?token=s3cretvalue.",
            vec!["192.0.2.40"],
        ),
        (
            "<xhttps://db01.corp;?|1https://git.acme-corp.com/?token=s3cretvalue;x?t=jane@acme-corp.com,x?t=1)",
            vec!["git.acme-corp.com", "jane@acme-corp.com"],
        ),
        (
            "x=xhttps://payments.acme-prod|?,2001:db8::1?x=1)",
            vec!["2001:db8::1"],
        ),
        (
            "https://www.acme-corp.com;x?192.0.2.40=1",
            vec!["192.0.2.40"],
        ),
        (
            "https://www.acme-corp.com,reset?host=git.acme-corp.com&git.acme-corp.com=1",
            vec!["git.acme-corp.com"],
        ),
        (
            "https://www.acme-corp.com,reset?token=s3cretvalue,192.0.2.40",
            vec!["192.0.2.40", "s3cretvalue"],
        ),
        (
            "https://www.acme-corp.com,reset?token=s3cretvalue,info@acme-corp.com",
            vec!["info@acme-corp.com", "s3cretvalue"],
        ),
        (
            "https://www.acme-corp.com;x?t=1-+44 20 7946 0958",
            vec!["+44 20 7946 0958"],
        ),
    ];
    for (text, values) in cases {
        let out = e.obfuscate(text);
        for value in values {
            assert!(!out.contains(value), "{text}: {value}");
            if value != "s3cretvalue" {
                assert!(out.contains(&e.obfuscate(value)), "{text}: {value}");
            }
        }
    }
    // A value with a query of such a field in it is still mimicked as a whole.
    let text = "(https://db01.corp/?a=b)|http://example.com|reset?token=s3cretvalue\"";
    let out = e.obfuscate(text);
    let value = out.split_once("/?a=").unwrap().1;
    assert!(!value.starts_with("b)"), "{out}");
    assert!(!out.contains("example.com"), "{out}");
    assert!(!out.contains("s3cretvalue"), "{out}");
}

/// The field after a cut URL is detected as if it stood alone, except that its query
/// values are replaced: the host in front keeps the mapping it has alone, and a field
/// without `?` is exactly what it is alone.
#[test]
fn field_after_a_cut_url_is_on_its_own() {
    let e = test_engine();
    let git = e.obfuscate("git.acme-corp.com");
    let www = e.obfuscate("https://www.acme-corp.com");
    let token = e.obfuscate("https://git.acme-corp.com/?token=s3cretvalue");
    let token = token.split_once("?token=").unwrap().1;
    assert_ne!(token, "s3cretvalue");
    let cases = [
        (
            QUERY_AFTER_CUT[0],
            format!("{www};{git}/reset?token={token}"),
        ),
        (QUERY_AFTER_CUT[1], format!("{www},reset?token={token}")),
        (QUERY_AFTER_CUT[2], format!("{www};/reset?token={token}")),
        (
            QUERY_AFTER_CUT[3],
            format!("{www};1https://{git}/?token={token}"),
        ),
    ];
    for (text, want) in cases {
        assert_eq!(e.obfuscate(text), want, "{text}");
    }
    for (sep, field) in [
        (';', "git.acme-corp.com/reset"),
        (',', "reset/s3cretvalue"),
        (';', "1https://git.acme-corp.com/s3cretvalue"),
        ('|', "192.0.2.40"),
    ] {
        let text = format!("https://www.acme-corp.com{sep}{field}");
        let want = format!("{www}{sep}{}", e.obfuscate(field));
        assert_eq!(e.obfuscate(&text), want, "{text}");
    }
}
