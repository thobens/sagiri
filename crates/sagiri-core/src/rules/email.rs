//! Email address rule.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::hostname;
use crate::rule::{Context, Kind, Rule};

const LABEL: &str = r"[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?";

/// A domain with at least two labels, anchored at the start of the haystack.
static DOMAIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^{LABEL}(?:\.{LABEL})+")).expect("regex"));

fn is_local_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')
}

/// Start of the longest valid local part that ends at `end`, as a byte offset into `text`.
/// `None` if there is none.
fn local_start(text: &str, end: usize) -> Option<usize> {
    let run_start = text[..end]
        .char_indices()
        .rev()
        .take_while(|&(_, c)| is_local_char(c))
        .last()
        .map_or(end, |(i, _)| i);
    let run = &text[run_start..end];
    // Everything up to the last `..` is out, then leading dots.
    let skip = run.rfind("..").map_or(0, |i| i + 2);
    let tail = run[skip..].trim_start_matches('.');
    if tail.is_empty() || tail.ends_with('.') || tail.len() > 64 {
        return None;
    }
    let start = end - tail.len();
    // A run that starts inside a word (`müller@`) is not an address.
    if start == run_start
        && text[..start]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
    {
        return None;
    }
    Some(start)
}

/// The separator `@` as a percent escape.
const ENCODED_AT: &str = "%40";

/// Separators in `text`, `@` and `%40`, as (byte offset, separator) in text order.
fn separators(text: &str) -> impl Iterator<Item = (usize, &'static str)> + '_ {
    text.bytes().enumerate().filter_map(|(i, b)| match b {
        b'@' => Some((i, "@")),
        b'%' if text[i..].starts_with(ENCODED_AT) => Some((i, ENCODED_AT)),
        _ => None,
    })
}

/// Detects and replaces email addresses.
///
/// The separator is `@` or its percent escape `%40`. The replacement keeps the separator
/// as written; the canonical form has `@`, so both spellings of an address get one
/// replacement.
pub struct EmailRule;

impl Rule for EmailRule {
    fn kind(&self) -> Kind {
        Kind::Email
    }

    fn detect(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut last_end = 0;
        for (at, sep) in separators(text) {
            let Some(start) = local_start(text, at) else {
                continue;
            };
            if start < last_end {
                continue;
            }
            let Some(m) = DOMAIN.find(&text[at + sep.len()..]) else {
                continue;
            };
            let domain = m.as_str();
            let end = at + sep.len() + domain.len();
            // `a%40b.com@c.org` is one address whose local part holds an escape.
            if sep == ENCODED_AT
                && text[end..]
                    .trim_start_matches(is_local_char)
                    .starts_with('@')
            {
                continue;
            }
            let last = domain.rsplit('.').next().unwrap_or(domain);
            if domain.len() > hostname::MAX_NAME_LEN
                || domain.split('.').any(|l| l.len() > 63)
                || last.len() < 2
                || !last.bytes().all(|b| b.is_ascii_alphabetic())
                || !hostname::has_known_suffix(domain)
            {
                continue;
            }
            let mut after = text[end..].chars();
            match after.next() {
                Some(c) if c.is_alphanumeric() || c == '_' || c == '-' => continue,
                Some('.') if after.next().is_some_and(char::is_alphanumeric) => continue,
                _ => {}
            }
            out.push(start..end);
            last_end = end;
        }
        out
    }

    fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
        let Some((local, sep, domain)) = original
            .rsplit_once('@')
            .map(|(l, d)| (l, "@", d))
            .or_else(|| {
                original
                    .rsplit_once(ENCODED_AT)
                    .map(|(l, d)| (l, ENCODED_AT, d))
            })
        else {
            return original.to_string();
        };
        // The canonical form has `@`, so both spellings get one replacement.
        let seed = format!("{local}@{domain}").to_ascii_lowercase();
        let mut out = ctx.pseudo().mimic("email-local", seed.as_bytes(), local);
        out.push_str(sep);
        out.push_str(&hostname::pseudonymize(domain, ctx));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::key::Key;
    use crate::pseudo::Pseudonymizer;

    fn test_pseudo() -> Pseudonymizer {
        let mut b = [0u8; 32];
        for (i, x) in b.iter_mut().enumerate() {
            *x = i as u8;
        }
        Pseudonymizer::new(&Key::from_bytes(b))
    }

    fn engine() -> Engine {
        Engine::new(test_pseudo(), vec![Box::new(EmailRule)])
    }

    fn found(text: &str) -> Vec<&str> {
        EmailRule
            .detect(text)
            .into_iter()
            .map(|r| &text[r])
            .collect()
    }

    fn map(addr: &str) -> String {
        let e = engine();
        EmailRule.replace(addr, &e.context())
    }

    #[test]
    fn detects_address_only() {
        let cases = [
            ("<john@acme.com>", "john@acme.com"),
            ("mailto:john@acme.com", "john@acme.com"),
            ("\"john@acme.com\"", "john@acme.com"),
            ("Contact john@acme.com.", "john@acme.com"),
            ("john@acme.com,", "john@acme.com"),
            ("git@github.com:org/repo.git", "git@github.com"),
            (".john@acme.com", "john@acme.com"),
            ("john..doe@acme.com", "doe@acme.com"),
        ];
        for (text, want) in cases {
            assert_eq!(found(text), [want], "{text}");
        }
        assert_eq!(found("a@b.com x@y.org"), ["a@b.com", "x@y.org"]);
    }

    #[test]
    fn rejects() {
        for text in [
            "@mention",
            "foo@bar",
            "a@b.c",
            "icon@2x.png",
            "user@localhost",
            "john.@acme.com",
            "john@acme.com_x",
            "john@acme.com-x",
            "john@acme.comx1",
            "user@[10.0.0.1]",
            "éjohn@acme.com",
            "müller@acme.com",
            "john@acme.com.é",
        ] {
            assert!(found(text).is_empty(), "{text}: {:?}", found(text));
        }
        let long = format!("{}@acme.com", "a".repeat(65));
        assert!(found(&long).is_empty());
        let ok = format!("{}@acme.com", "a".repeat(64));
        assert_eq!(found(&ok).len(), 1);
    }

    #[test]
    fn domain_matches_bare_hostname() {
        let e = engine();
        let ctx = e.context();
        let out = map("john.doe@acme.com");
        let (local, domain) = out.split_once('@').unwrap();
        assert_eq!(domain, hostname::pseudonymize("acme.com", &ctx));
        assert_eq!(local.len(), 8);
        assert_eq!(local.as_bytes()[4], b'.');
        assert_ne!(local, "john.doe");
    }

    #[test]
    fn deterministic_and_case_insensitive() {
        assert_eq!(map("john.doe@acme.com"), map("john.doe@acme.com"));
        let lower = map("john.doe@acme.com");
        let mixed = map("John.Doe@ACME.com");
        assert_eq!(mixed.to_ascii_lowercase(), lower.to_ascii_lowercase());
        let recased: String = "John.Doe@ACME.com"
            .chars()
            .zip(lower.chars())
            .map(|(o, l)| {
                if o.is_ascii_uppercase() {
                    l.to_ascii_uppercase()
                } else {
                    l
                }
            })
            .collect();
        assert_eq!(mixed, recased);
    }

    #[test]
    fn separators_and_suffix_kept() {
        let out = map("first_last+tag-1@mail.acme.co.uk");
        let (local, domain) = out.split_once('@').unwrap();
        let b = local.as_bytes();
        assert_eq!(b.len(), "first_last+tag-1".len());
        assert_eq!((b[5], b[10], b[14]), (b'_', b'+', b'-'));
        assert!(b[15].is_ascii_digit());
        assert!(domain.ends_with(".co.uk"));
    }

    #[test]
    fn percent_stays_in_place() {
        let out = map("a%b.c%d@acme.com");
        let local = out.split_once('@').unwrap().0;
        assert_eq!(local.len(), "a%b.c%d".len());
        assert_eq!((local.as_bytes()[1], local.as_bytes()[3]), (b'%', b'.'));
        assert_eq!(local.as_bytes()[5], b'%');
        assert_ne!(local, "a%b.c%d");
    }

    #[test]
    fn percent_encoded_separator_is_detected() {
        assert_eq!(
            found("jane.doe%40acme-corp.com"),
            ["jane.doe%40acme-corp.com"]
        );
        assert_eq!(
            found("https://a.test/?email=jane.doe%40acme-corp.com"),
            ["jane.doe%40acme-corp.com"]
        );
        assert_eq!(
            found("to jane.doe%40acme-corp.com, bob@acme.com"),
            ["jane.doe%40acme-corp.com", "bob@acme.com"]
        );
        // An escape inside the local part of an address with `@` stays in the address.
        assert_eq!(found("a%40acme.com@mail.org"), ["a%40acme.com@mail.org"]);
        assert_eq!(
            found("a%40acme.com+x@mail.org"),
            ["a%40acme.com+x@mail.org"]
        );
        for text in [
            "%40acme.com",
            "jane%40acme",
            "jane%40localhost",
            "jane%4acme.com",
        ] {
            assert!(found(text).is_empty(), "{text}: {:?}", found(text));
        }
    }

    #[test]
    fn percent_encoded_address_maps_like_the_plain_one() {
        let encoded = map("jane.doe%40acme-corp.com");
        assert!(encoded.contains("%40"));
        assert_eq!(encoded.replace("%40", "@"), map("jane.doe@acme-corp.com"));
        assert_eq!(
            map("Jane.Doe%40Acme-Corp.com").replace("%40", "@"),
            map("Jane.Doe@Acme-Corp.com")
        );

        let e = Engine::new(test_pseudo(), crate::rules::default_rules());
        let out = e.obfuscate("https://a.test/?email=jane.doe%40acme-corp.com");
        let plain = e.obfuscate("jane.doe@acme-corp.com");
        assert_eq!(
            out,
            format!("https://a.test/?email={}", plain.replace('@', "%40"))
        );
        assert_eq!(
            e.obfuscate("jane.doe%40acme-corp.com").replace("%40", "@"),
            plain
        );
    }

    #[test]
    fn reserved_domain_kept_local_replaced() {
        let out = map("jane@example.com");
        assert!(out.ends_with("@example.com"));
        assert!(!out.starts_with("jane@"));
    }
}
