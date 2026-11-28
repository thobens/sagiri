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

    let cases = [
        (
            "Acme AG,https://www.acme-corp.com,+41 44 668 18 00,info@acme-corp.com",
            "+41 44 668 18 00",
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
        assert!(!out.contains("www.acme-corp.com"), "{text}");
        assert!(!out.contains(value), "{text}");
        assert_eq!(url_host(&out), host, "{text}");
    }
}
