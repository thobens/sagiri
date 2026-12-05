//! The allowlist, terms and rule toggles in a running engine.

use sagiri_core::config::{Allowlist, Config, CustomFormat};
use sagiri_core::engine::Engine;
use sagiri_core::key::Key;
use sagiri_core::pseudo::Pseudonymizer;
use sagiri_core::rule::{Kind, Rule};
use sagiri_core::rules::default_rules;
use sagiri_core::rules::ident::IdentifierRule;
use sagiri_core::rules::term::TermRule;

/// Builds an engine the way the binary does.
fn engine(config: &Config) -> Engine {
    let mut b = [0u8; 32];
    for (i, x) in b.iter_mut().enumerate() {
        *x = i as u8;
    }
    let mut rules: Vec<Box<dyn Rule>> = default_rules()
        .into_iter()
        .filter(|r| config.rules.enabled(r.kind()))
        .collect();
    let ids = &config.identifiers;
    if (ids.enabled.is_some() || !ids.custom.is_empty())
        && let Some(slot) = rules.iter_mut().find(|r| r.kind() == Kind::Identifier)
    {
        *slot = Box::new(IdentifierRule::new(ids.enabled.as_deref(), &ids.custom).unwrap());
    }
    if config.rules.term && !config.terms.is_empty() {
        rules.insert(0, Box::new(TermRule::new(&config.terms).unwrap()));
    }
    Engine::new(Pseudonymizer::new(&Key::from_bytes(b)), rules)
        .with_allowlist(Allowlist::new(&config.allow).unwrap())
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn allowlist_keeps_values() {
    let e = engine(&Config {
        allow: strings(&["10.20.0.0/16", "*.github.com", "intranet.acme.com"]),
        ..Config::default()
    });
    for kept in [
        "10.20.3.4",
        "api.github.com",
        "https://api.github.com/x",
        "http://10.20.3.4:8080/",
    ] {
        assert!(e.analyze(kept).is_empty(), "{kept}");
        assert_eq!(e.obfuscate(kept), kept);
    }
    let out = e.obfuscate("jane@intranet.acme.com");
    assert!(out.ends_with("@intranet.acme.com"), "{out}");
    assert!(!out.starts_with("jane@"), "{out}");
    assert_ne!(e.obfuscate("10.21.0.1"), "10.21.0.1");
    assert_ne!(e.obfuscate("acme.com"), "acme.com");
}

#[test]
fn wildcard_keeps_domain_and_replaces_local_part() {
    let e = engine(&Config {
        allow: strings(&["*.github.com"]),
        ..Config::default()
    });
    let out = e.obfuscate("jane-doe@users.noreply.github.com");
    assert!(out.ends_with("@users.noreply.github.com"), "{out}");
    assert!(!out.starts_with("jane-doe"), "{out}");
}

#[test]
fn wildcard_does_not_keep_a_url_by_its_tail() {
    let e = engine(&Config {
        allow: strings(&["*.github.com"]),
        ..Config::default()
    });
    let out = e.obfuscate(
        "https://deploy:hunter2@build.acme-corp.com/?token=abc123&upstream=api.github.com",
    );
    for gone in ["hunter2", "build.acme-corp.com", "abc123"] {
        assert!(!out.contains(gone), "{gone} in {out}");
    }
    assert!(out.contains("api.github.com"), "{out}");
}

#[test]
fn query_value_that_is_not_allowed_is_replaced() {
    let e = engine(&Config {
        allow: strings(&["*.github.com"]),
        ..Config::default()
    });
    let out = e.obfuscate("https://api.github.com/?upstream=build.acme-corp.com&id=abc123");
    assert!(
        out.starts_with("https://api.github.com/?upstream="),
        "{out}"
    );
    for gone in ["build.acme-corp.com", "abc123"] {
        assert!(!out.contains(gone), "{gone} in {out}");
    }
}

#[test]
fn network_and_exact_entries_keep_a_query_value() {
    let e = engine(&Config {
        allow: strings(&["10.20.0.0/16", "intranet.acme-corp.com"]),
        ..Config::default()
    });
    for kept in ["10.20.3.4", "intranet.acme-corp.com"] {
        let out = e.obfuscate(&format!(
            "https://build.acme-corp.com/?peer={kept}&id=abc123"
        ));
        assert!(out.contains(&format!("?peer={kept}&id=")), "{out}");
        for gone in ["build.acme-corp.com", "abc123"] {
            assert!(!out.contains(gone), "{gone} in {out}");
        }
    }
    for replaced in ["10.21.3.4", "api.acme-corp.com"] {
        let out = e.obfuscate(&format!("https://build.acme-corp.com/?peer={replaced}"));
        assert!(!out.contains(replaced), "{out}");
    }
}

#[test]
fn allowing_a_domain_does_not_allow_its_subdomains() {
    let e = engine(&Config {
        allow: strings(&["github.com"]),
        ..Config::default()
    });
    assert_eq!(
        e.obfuscate("https://github.com/org/repo"),
        "https://github.com/org/repo"
    );
    assert_ne!(e.obfuscate("api.github.com"), "api.github.com");
}

#[test]
fn toggles_switch_rules_off() {
    let mut config = Config::default();
    config.rules.ipv4 = false;
    let e = engine(&config);
    assert_eq!(e.obfuscate("198.51.100.7"), "198.51.100.7");
    assert_ne!(e.obfuscate("git.acme.com"), "git.acme.com");

    let mut config = Config {
        terms: strings(&["Acme Corp"]),
        ..Config::default()
    };
    assert_ne!(engine(&config).obfuscate("Acme Corp"), "Acme Corp");
    config.rules.term = false;
    assert_eq!(engine(&config).obfuscate("Acme Corp"), "Acme Corp");
}

#[test]
fn terms_work_next_to_other_rules() {
    let e = engine(&Config {
        terms: strings(&["Project Falcon"]),
        ..Config::default()
    });
    let out = e.obfuscate("Project Falcon runs on 198.51.100.7");
    assert!(
        !out.contains("Falcon") && !out.contains("198.51.100.7"),
        "{out}"
    );
}

#[test]
fn identifiers_follow_the_config() {
    let ssn = "SSN 219-09-9999";
    let ahv = "AHV 756.1234.5678.97";
    let e = engine(&Config::default());
    assert_eq!(e.obfuscate(ssn), ssn);
    assert_ne!(e.obfuscate(ahv), ahv);

    let mut config = Config::default();
    config.identifiers.enabled = Some(strings(&["us_ssn"]));
    let e = engine(&config);
    assert_ne!(e.obfuscate(ssn), ssn);
    assert_eq!(e.obfuscate(ahv), ahv);

    config.identifiers.enabled = Some(Vec::new());
    let e = engine(&config);
    assert_eq!(e.obfuscate(ssn), ssn);
    assert_eq!(e.obfuscate(ahv), ahv);

    config.identifiers.enabled = Some(strings(&["ch_ahv", "us_ssn"]));
    config.rules.identifier = false;
    let e = engine(&config);
    assert_eq!(e.obfuscate(ssn), ssn);
    assert_eq!(e.obfuscate(ahv), ahv);
}

#[test]
fn custom_identifiers_follow_the_config() {
    let emp = "staff EMP-123456";
    let ahv = "AHV 756.1234.5678.97";
    let mut config = Config::default();
    config.identifiers.custom = vec![CustomFormat {
        id: "acme_staff".into(),
        pattern: "EMP-######".into(),
        ..CustomFormat::default()
    }];
    // Custom formats run along the built-in formats that are on by default.
    let e = engine(&config);
    assert_ne!(e.obfuscate(emp), emp);
    assert_ne!(e.obfuscate(ahv), ahv);

    // `enabled` applies to built-in formats only.
    config.identifiers.enabled = Some(Vec::new());
    let e = engine(&config);
    assert_ne!(e.obfuscate(emp), emp);
    assert_eq!(e.obfuscate(ahv), ahv);

    // `[rules] identifier = false` turns them off too.
    config.rules.identifier = false;
    let e = engine(&config);
    assert_eq!(e.obfuscate(emp), emp);
}
