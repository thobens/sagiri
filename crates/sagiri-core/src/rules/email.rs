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

/// Whether the percent escape `%` `hi` `lo` stands for a character that cannot be in a
/// local part without quotes: a control character, space, DEL, or one of `"(),:;<>[\]`
/// (RFC 5322, the characters outside `atext` other than `@`). Such an escape separates
/// values, as in `a%40x.com%2Cb%40y.com`.
fn is_separating_escape(hi: u8, lo: u8) -> bool {
    let (Some(hi), Some(lo)) = (hex_value(hi), hex_value(lo)) else {
        return false;
    };
    // Two hex digits are at most 0xff, so this cannot overflow.
    let b = hi * 16 + lo;
    b <= b' ' || b == 0x7f || b"\"(),:;<>[\\]".contains(&b)
}

/// The value of an ASCII hex digit.
fn hex_value(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// What [`local_start`] needs to know about the text before an offset, kept up to date
/// while the offset moves forward. Each byte is looked at once, however many separators a
/// run of local-part characters holds, so that detection stays linear in the text.
struct Scan<'a> {
    bytes: &'a [u8],
    /// The offset that the fields below describe.
    pos: usize,
    /// Start of the run of local-part characters that ends at `pos`.
    run_start: usize,
    /// End of the last `..` that ends at or before `pos`.
    dots_end: Option<usize>,
    /// Offset of the `%` of the last separating escape that ends at or before `pos`.
    escape: Option<usize>,
}

impl<'a> Scan<'a> {
    fn new(text: &'a str) -> Self {
        Scan {
            bytes: text.as_bytes(),
            pos: 0,
            run_start: 0,
            dots_end: None,
            escape: None,
        }
    }

    /// Moves to `end`, which must not be before the current offset: separators come in
    /// text order, and so do the run ends after them, so [`EmailRule::detect`] only moves
    /// forward. Should a caller move back anyway, a release build starts over from the
    /// start of the text, which is correct but not linear.
    fn advance_to(&mut self, end: usize) {
        debug_assert!(end >= self.pos, "Scan moves forward only");
        if end < self.pos {
            (self.pos, self.run_start, self.dots_end, self.escape) = (0, 0, None, None);
        }
        let b = self.bytes;
        for i in self.pos..end {
            // Every local-part character is ASCII, so no byte of a multi-byte character
            // is one.
            if !is_local_char(char::from(b[i])) {
                self.run_start = i + 1;
            }
            if i >= 1 && b[i - 1] == b'.' && b[i] == b'.' {
                self.dots_end = Some(i + 1);
            }
            if i >= 2 && b[i - 2] == b'%' && is_separating_escape(b[i - 1], b[i]) {
                self.escape = Some(i - 2);
            }
        }
        self.pos = end;
    }
}

/// Start of the longest valid local part that ends at `end`, as a byte offset into `text`.
/// `None` if there is none, or if it would start before `floor`, the end of the previous
/// address. Moves `scan` to `end`.
///
/// A run right after a backslash escape (`\n`, `\t`, `\r`) starts after the escape.
/// Otherwise, only to keep apart from the previous address does the local part start after a
/// separating escape ([`is_separating_escape`]): the last one at or after `floor`. An
/// address on its own keeps every escape in its run (`x%20jane@acme.com`).
fn local_start(text: &str, end: usize, floor: usize, scan: &mut Scan<'_>) -> Option<usize> {
    scan.advance_to(end);
    let run_start = scan.run_start;
    // A backslash escape (`\n`, `\t`, `\r`) before the run is a boundary: the `n` of
    // `\njane@acme.com` is not part of the local part.
    let skip = if run_start < end {
        hostname::backslash_escape_len(text, run_start)
    } else {
        0
    };
    if let Some(start) =
        local_from(text, run_start + skip, end, scan.dots_end, skip > 0).filter(|&s| s >= floor)
    {
        return Some(start);
    }
    if run_start >= floor {
        return None;
    }
    // `floor` is after the start of the run, so an escape at or after it is in the run.
    scan.escape
        .filter(|&i| i >= floor)
        .and_then(|i| local_from(text, i + 3, end, scan.dots_end, true))
}

/// The local part in the run `text[run_start..end]`. `dots_end`: the end of the last `..`
/// that ends at or before `end`. `after_escape`: the run starts right after a separating
/// escape or a backslash escape, which is a boundary.
fn local_from(
    text: &str,
    run_start: usize,
    end: usize,
    dots_end: Option<usize>,
    after_escape: bool,
) -> Option<usize> {
    // The run is ASCII, so every byte offset in it is a character boundary.
    let bytes = text.as_bytes();
    // Everything up to the last `..` in the run is out, then leading dots.
    let mut start = dots_end
        .filter(|&d| d >= run_start + 2)
        .unwrap_or(run_start);
    while start < end && bytes[start] == b'.' {
        start += 1;
    }
    if start == end || bytes[end - 1] == b'.' || end - start > 64 {
        return None;
    }
    // A run that starts inside a word (`müller@`) is not an address.
    if start == run_start
        && !after_escape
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

/// Whether `domain`, the domain of an address or a shortened form of it, is reported.
/// A `shortened` domain needs a public suffix.
fn is_domain(domain: &str, shortened: bool) -> bool {
    if domain.len() > hostname::MAX_NAME_LEN {
        return false;
    }
    let last = domain.rsplit('.').next().unwrap_or(domain);
    domain.split('.').all(|l| l.len() <= 63)
        && last.len() >= 2
        && last.bytes().all(|b| b.is_ascii_alphabetic())
        && if shortened {
            hostname::has_public_suffix(&domain.to_ascii_lowercase())
        } else {
            hostname::has_known_suffix(domain)
        }
}

/// Detects and replaces email addresses.
///
/// The domain has at least two labels and a known suffix (see
/// [`has_known_suffix`](hostname::has_known_suffix)). A file-name tail after it is not part
/// of the range, as for [`HostnameRule`](hostname::HostnameRule): `jane@acme.com.csv`
/// reports `jane@acme.com`. One of the escapes `\n`, `\t` and `\r` directly before the
/// local part is a boundary. The local part gets pseudo-text of the same shape, seeded by
/// the whole address in lower case, and the domain gets [`hostname::pseudonymize`], the
/// replacement of the same name standing alone.
///
/// The separator is `@` or its percent escape `%40`. The replacement keeps the separator
/// as written; the canonical form has `@`, so both spellings of an address get one
/// replacement, and an exact allow entry for the address keeps both (see
/// [`Allowlist::matches`](crate::config::Allowlist::matches)). Between two addresses, the
/// local part of the second starts after a percent escape of a character that cannot be
/// in it, such as `%2C` or `%20`, so `a%40x.com%2Cb%40y.com` is two addresses.
pub struct EmailRule;

impl Rule for EmailRule {
    fn kind(&self) -> Kind {
        Kind::Email
    }

    fn detect(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut last_end = 0;
        // Both scans only move forward: separators come in text order, and so do the ends
        // of the runs after an encoded address. `run` is the last such run, as
        // (start, end); every byte in it is a local-part character.
        let mut scan = Scan::new(text);
        let mut ahead = Scan::new(text);
        let mut run = (0, 0);
        for (at, sep) in separators(text) {
            let Some(start) = local_start(text, at, last_end, &mut scan) else {
                continue;
            };
            let Some(m) = DOMAIN.find(&text[at + sep.len()..]) else {
                continue;
            };
            let domain = m.as_str();
            let end = at + sep.len() + domain.len();
            // `a%40b.com@c.org` is one address whose local part holds an escape: the local
            // part of the later `@` address would reach back before `end`.
            if sep == ENCODED_AT {
                if !(run.0..=run.1).contains(&end) {
                    let rest = text[end..].trim_start_matches(is_local_char);
                    run = (end, text.len() - rest.len());
                }
                if text[run.1..].starts_with('@')
                    && local_start(text, run.1, end, &mut ahead).is_none()
                {
                    continue;
                }
            }
            let mut after = text[end..].chars();
            match after.next() {
                Some(c) if c.is_alphanumeric() || c == '_' || c == '-' => continue,
                Some('.') if after.next().is_some_and(char::is_alphanumeric) => continue,
                _ => {}
            }
            // A file-name tail after the domain (`.csv`, `-old`) is not part of it.
            let Some(len) = hostname::shorten(domain, true, is_domain) else {
                continue;
            };
            let end = at + sep.len() + len;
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
    fn escape_before_an_address_is_a_boundary() {
        for (text, want) in [
            (
                r#""to":"jane@acme.com\njoe@acme.com""#,
                vec!["jane@acme.com", "joe@acme.com"],
            ),
            (r"\tjane@acme.com", vec!["jane@acme.com"]),
            (r"\rjane@acme.com", vec!["jane@acme.com"]),
            (r"\xjane@acme.com", vec!["xjane@acme.com"]),
            ("njane@acme.com", vec!["njane@acme.com"]),
        ] {
            assert_eq!(found(text), want, "{text}");
        }
        let e = engine();
        assert_eq!(
            e.obfuscate(r"jane@acme.com\njoe@acme.com"),
            format!(r"{}\n{}", map("jane@acme.com"), map("joe@acme.com"))
        );
        // An escaped backslash before `n` still counts as `\n`: the `n` of `njane` stays.
        assert_eq!(found(r"\\njane@acme.com"), vec!["jane@acme.com"]);
        assert_eq!(
            e.obfuscate(r"\\njane@acme.com"),
            format!(r"\\n{}", map("jane@acme.com"))
        );
        // An escape directly before `@` leaves an empty local part: no address. The
        // hostname rule still replaces the domain.
        assert!(found(r"\n@acme.com").is_empty());
        let all = Engine::new(test_pseudo(), crate::rules::default_rules());
        assert_eq!(
            all.obfuscate(r"\n@acme.com"),
            format!(r"\n@{}", all.obfuscate("acme.com"))
        );
        assert_ne!(all.obfuscate("acme.com"), "acme.com");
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
    fn address_before_a_file_tail_is_detected() {
        for text in ["jane.doe@acme-corp.com.csv", "jane.doe@acme-corp.com-old"] {
            assert_eq!(found(text), ["jane.doe@acme-corp.com"], "{text}");
        }
        assert_eq!(
            found("jane%40acme-corp.com.log.1"),
            ["jane%40acme-corp.com"]
        );
        for text in [
            "jane@printer.local.csv",
            "jane@acme-corp.com_old",
            "jane@acme-corp.com.access",
            "jane@acme.co-located",
        ] {
            assert!(found(text).is_empty(), "{text}: {:?}", found(text));
        }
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
    fn separating_escape_ends_the_local_part() {
        assert_eq!(
            found("?to=a%40x.com%2Cb%40y.com"),
            ["a%40x.com", "b%40y.com"]
        );
        assert_eq!(found("a@x.com%2Cb@y.com"), ["a@x.com", "b@y.com"]);
        assert_eq!(found("a@x.com%2cb@y.com"), ["a@x.com", "b@y.com"]);
        assert_eq!(
            found("jane%40acme-corp.com%2Cbob@acme-corp.com"),
            ["jane%40acme-corp.com", "bob@acme-corp.com"]
        );
        assert_eq!(
            found("jane@acme-corp.com%2Cbob%40acme-corp.com"),
            ["jane@acme-corp.com", "bob%40acme-corp.com"]
        );
        for esc in [
            "%20", "%3B", "%3C", "%3E", "%22", "%2C", "%0A", "%5B", "%5D",
        ] {
            let text = format!("a@x.com{esc}jane%40acme.com");
            assert_eq!(found(&text), ["a@x.com", "jane%40acme.com"], "{text}");
            let text = format!("a%40x.com{esc}jane@acme.com");
            assert_eq!(found(&text), ["a%40x.com", "jane@acme.com"], "{text}");
        }
        // Nothing left after the escape: the second address is not found.
        assert_eq!(found("a@x.com%2C@acme.com"), ["a@x.com"]);
    }

    #[test]
    fn lone_address_keeps_its_escapes() {
        // On its own, an address keeps the range it had before escapes were boundaries.
        for text in [
            "x%20jane@acme.com",
            "jane%2C@acme-corp.com",
            "a%2Bb@acme.com",
            "a%2Eb@acme.com",
            "p%25q@acme.com",
        ] {
            assert_eq!(found(text), [text], "{text}");
        }
        assert_eq!(
            found("?to=John%20Doe%20%3Cjohn@acme-corp.com%3E"),
            ["John%20Doe%20%3Cjohn@acme-corp.com"]
        );
    }

    #[test]
    fn allowed_address_is_kept_in_both_spellings() {
        use crate::config::Allowlist;
        let allow = Allowlist::new(&["jane@acme-corp.com".to_string()]).unwrap();
        let e = Engine::new(test_pseudo(), crate::rules::default_rules()).with_allowlist(allow);
        for text in [
            "jane@acme-corp.com",
            "jane%40acme-corp.com",
            "Jane%40ACME-corp.com",
            "https://a.test/?email=jane%40acme-corp.com",
        ] {
            assert_eq!(e.obfuscate(text), text, "{text}");
        }
        assert_ne!(e.obfuscate("john%40acme-corp.com"), "john%40acme-corp.com");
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
