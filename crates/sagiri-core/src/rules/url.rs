//! URL rule: replaces the sensitive parts of a URL and keeps everything else byte-identical.

use std::net::Ipv6Addr;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::pseudo::Pseudonymizer;
use crate::rule::{Context, Kind, Rule};
use crate::rules::hostname;

static URL_CANDIDATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[A-Za-z][A-Za-z0-9+.\-]*://[^\s<>"`]+"#).expect("regex"));

/// The scheme and `://` that start a URL candidate.
static SCHEME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z][A-Za-z0-9+.\-]*://").expect("regex"));

/// Detects and replaces URLs with a `scheme://` prefix.
pub struct UrlRule;

/// Length of `url` after trimming trailing punctuation and unmatched closing brackets.
///
/// Each bracket is counted once; trimming a closing bracket lowers its count.
fn trimmed_len(url: &str) -> usize {
    let count = |c: u8| url.bytes().filter(|&b| b == c).count();
    // (closer, closes, opens)
    let mut brackets = [
        (b')', count(b')'), count(b'(')),
        (b']', count(b']'), count(b'[')),
        (b'}', count(b'}'), count(b'{')),
    ];
    let b = url.as_bytes();
    let mut len = b.len();
    while len > 0 {
        let last = b[len - 1];
        if matches!(last, b'.' | b',' | b';' | b':' | b'!' | b'?' | b'\'') {
            len -= 1;
            continue;
        }
        match brackets.iter_mut().find(|(closer, _, _)| *closer == last) {
            Some((_, closes, opens)) if *closes > *opens => {
                *closes -= 1;
                len -= 1;
            }
            _ => break,
        }
    }
    len
}

/// Ends `url` before the first `,`, `;` or `|` in the host and port of its authority, which
/// starts at byte `auth_start`. Userinfo before the last `@` may hold them and is skipped.
/// Returns the remaining URL and whether it was cut.
fn cut_at_field_separator(url: &str, auth_start: usize) -> (&str, bool) {
    let rest = &url[auth_start..];
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let host_start = authority.rfind('@').map_or(0, |i| i + 1);
    match authority[host_start..].find([',', ';', '|']) {
        Some(i) => (&url[..auth_start + host_start + i], true),
        None => (url, false),
    }
}

/// Whether the host and port of `authority` (after the last `@`) are empty.
fn host_is_empty(authority: &str) -> bool {
    authority
        .rsplit_once('@')
        .map_or(authority, |(_, h)| h)
        .is_empty()
}

/// The URL that starts at `start` and runs at most to the end of `span`: its range, if it
/// is reported, and the position of the field separator it was cut at, if it was.
fn detect_one(span: &str, start: usize) -> (Option<Range<usize>>, Option<usize>) {
    let url = &span[start..];
    let Some(sep) = url.find("://") else {
        return (None, None);
    };
    let (url, cut) = cut_at_field_separator(url, sep + 3);
    let len = trimmed_len(url);
    let after_word = span[..start]
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric);
    let reported = !after_word && len > sep + 3 && !(cut && host_is_empty(&url[sep + 3..len]));
    (
        reported.then_some(start..start + len),
        cut.then_some(start + url.len()),
    )
}

/// The query and fragment in `text[rest]`, the rest of a cut URL: from its first `?` or
/// `#` to the end of the rest after trimming. The host or path in front of them is left to
/// the other rules.
fn query_of_rest(text: &str, rest: Range<usize>) -> Option<Range<usize>> {
    let field = &text[rest.clone()];
    let len = trimmed_len(field);
    let q = field[..len].find(['?', '#'])?;
    Some(rest.start + q..rest.start + len)
}

impl Rule for UrlRule {
    fn kind(&self) -> Kind {
        Kind::Url
    }

    fn nests(&self) -> bool {
        true
    }

    fn detect(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        for m in URL_CANDIDATE.find_iter(text) {
            // A URL cut at a field separator leaves the rest of the candidate to the next
            // URL in it. The next URL's `://` lies after the cut authority, so every
            // authority is scanned once and the scan stays linear in the candidate.
            let span = &text[..m.end()];
            let mut start = m.start();
            // Where the rest of the last reported URL starts, if it was cut. The rest runs
            // to the next reported URL or to the end of the candidate, and its query is
            // replaced as a URL's. Each rest is scanned once more, so this stays linear.
            let mut rest: Option<usize> = None;
            loop {
                let (found, cut) = detect_one(span, start);
                if let Some(range) = found {
                    if let Some(from) = rest.take() {
                        out.extend(query_of_rest(text, from..range.start));
                    }
                    out.push(range);
                    rest = cut;
                }
                match cut.and_then(|cut| SCHEME.find_at(span, cut)) {
                    Some(s) if s.end() < span.len() => start = s.start(),
                    _ => break,
                }
            }
            if let Some(from) = rest {
                out.extend(query_of_rest(text, from..span.len()));
            }
        }
        out
    }

    fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
        // A URL starts with its scheme, the query of the rest of a cut URL with `?` or `#`.
        if original.starts_with(['?', '#']) {
            replace_query_and_fragment(original, ctx)
        } else {
            replace_url(original, ctx)
        }
    }
}

/// Applies `mimic` to the pieces of `value` between percent escapes; escapes are copied.
/// Piece number `n` (counting from 0, one per preceding escape) is seeded with the whole
/// value followed by `n` as 4 big-endian bytes. The value is hashed once for all pieces.
fn mimic_keeping_escapes(p: &Pseudonymizer, domain: &str, value: &str) -> String {
    let b = value.as_bytes();
    let prefix = p.seed_prefix(domain, b);
    let mut out = String::with_capacity(value.len());
    let (mut start, mut i) = (0, 0);
    let mut index: u32 = 0;
    let mut flush = |out: &mut String, from: usize, to: usize| {
        if from < to {
            out.push_str(&prefix.mimic(&index.to_be_bytes(), &value[from..to]));
        }
        index += 1;
    };
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && b[i + 1].is_ascii_hexdigit()
            && b[i + 2].is_ascii_hexdigit()
        {
            flush(&mut out, start, i);
            out.push_str(&value[i..i + 3]);
            i += 3;
            start = i;
        } else {
            i += 1;
        }
    }
    flush(&mut out, start, b.len());
    out
}

fn looks_like_ipv4(host: &str) -> bool {
    let mut n = 0;
    for part in host.split('.') {
        n += 1;
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
    }
    n == 4
}

fn replace_userinfo(userinfo: &str, p: &Pseudonymizer) -> String {
    let (user, pass) = match userinfo.split_once(':') {
        Some((u, pw)) => (u, Some(pw)),
        None => (userinfo, None),
    };
    let mut out = mimic_keeping_escapes(p, "url-userinfo", user);
    if let Some(pw) = pass {
        out.push(':');
        out.push_str(&mimic_keeping_escapes(p, "url-userinfo", pw));
    }
    out
}

/// A host longer than any DNS name is not mapped label by label: one `mimic` over the
/// whole host, seeded by the lower-cased host.
fn long_host(host: &str, ctx: &Context<'_>) -> String {
    if ctx.is_allowed(host) {
        return host.to_string();
    }
    let seed = host.to_ascii_lowercase();
    ctx.pseudo().mimic("url-long-host", seed.as_bytes(), host)
}

fn replace_host_port(hostport: &str, ctx: &Context<'_>) -> String {
    if let Some(inner_and_rest) = hostport.strip_prefix('[') {
        return match inner_and_rest.split_once(']') {
            Some((inner, rest)) => format!("[{}]{rest}", ctx.nested(inner)),
            None => hostport.to_string(),
        };
    }
    let (host, port) = match hostport.rfind(':') {
        Some(i) if hostport[i + 1..].bytes().all(|b| b.is_ascii_digit()) => hostport.split_at(i),
        _ => (hostport, ""),
    };
    // An IPv6 address without brackets (`http://2001:db8::17/x`) is not a valid URL host
    // and still shows up in logs. Read as host and port, the rest does not parse; then the
    // whole host is the address. A split that gives an address (`2001:db8::17:80`) stays
    // address and port, as it always was.
    if !port.is_empty() && host.parse::<Ipv6Addr>().is_err() && hostport.parse::<Ipv6Addr>().is_ok()
    {
        return ctx.nested(hostport);
    }
    let new_host = if host.is_empty() {
        String::new()
    } else if host.contains(':') || looks_like_ipv4(host) {
        ctx.nested(host)
    } else if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        // Digits and dots that are not an IPv4 address (`1.2.3`): left as they are.
        host.to_string()
    } else if host.strip_suffix('.').unwrap_or(host).len() > hostname::MAX_NAME_LEN {
        long_host(host, ctx)
    } else {
        hostname::pseudonymize(host, ctx)
    };
    format!("{new_host}{port}")
}

fn replace_query(query: &str, ctx: &Context<'_>) -> String {
    let pairs: Vec<String> = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) if !value.is_empty() => {
                let mut new = ctx.nested(value);
                // An allowed value is kept; anything else no rule changed is mimicked.
                if new == value && !ctx.is_allowed(value) {
                    new = mimic_keeping_escapes(ctx.pseudo(), "url-query", value);
                }
                format!("{key}={new}")
            }
            Some(_) => pair.to_string(),
            // A part without `=` changes only where another rule finds a value in it.
            None => ctx.nested(pair),
        })
        .collect();
    pairs.join("&")
}

/// Replaces `tail`, which starts with `?` or `#`, as `replace_url` replaces the query and
/// the fragment of a URL.
fn replace_query_and_fragment(tail: &str, ctx: &Context<'_>) -> String {
    let (before_fragment, fragment) = match tail.split_once('#') {
        Some((a, f)) => (a, Some(f)),
        None => (tail, None),
    };
    let mut out = String::with_capacity(tail.len());
    if let Some(q) = before_fragment.strip_prefix('?') {
        out.push('?');
        out.push_str(&replace_query(q, ctx));
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(&ctx.nested(f));
    }
    out
}

fn replace_url(url: &str, ctx: &Context<'_>) -> String {
    let Some(sep) = url.find("://") else {
        return url.to_string();
    };
    let (scheme, rest) = url.split_at(sep + 3);
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(auth_end);
    let (before_fragment, fragment) = match tail.split_once('#') {
        Some((a, f)) => (a, Some(f)),
        None => (tail, None),
    };
    let (path, query) = match before_fragment.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (before_fragment, None),
    };

    let mut out = String::with_capacity(url.len());
    out.push_str(scheme);
    let hostport = match authority.rsplit_once('@') {
        Some((userinfo, hostport)) => {
            out.push_str(&replace_userinfo(userinfo, ctx.pseudo()));
            out.push('@');
            hostport
        }
        None => authority,
    };
    out.push_str(&replace_host_port(hostport, ctx));
    if !path.is_empty() {
        out.push_str(&ctx.nested(path));
    }
    if let Some(q) = query {
        out.push('?');
        out.push_str(&replace_query(q, ctx));
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(&ctx.nested(f));
    }
    if out == url { url.to_string() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::key::{Key, Scheme};
    use crate::rules::default_rules;

    fn engine() -> Engine {
        let mut b = [0u8; 32];
        for (i, x) in b.iter_mut().enumerate() {
            *x = i as u8;
        }
        Engine::new(Pseudonymizer::new(&Key::from_bytes(b)), default_rules())
    }

    fn found(text: &str) -> Vec<&str> {
        UrlRule.detect(text).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn host_without_known_suffix_under_v2() {
        let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
        let e = Engine::new(Pseudonymizer::new(&key), default_rules());
        let input = "http://payments.acme-prod:8080/health";
        let out = e.obfuscate(input);
        assert!(
            !out.contains("payments") && !out.contains("acme-prod"),
            "{out}"
        );
        let host = out
            .strip_prefix("http://")
            .and_then(|r| r.strip_suffix(":8080/health"))
            .unwrap_or_else(|| panic!("{out}"));
        let labels: Vec<&str> = host.split('.').collect();
        assert_eq!(labels.len(), 2, "{out}");
        assert!(labels[0].len() == 8 && labels[0].bytes().all(|b| b.is_ascii_lowercase()));
        let (a, b) = labels[1].split_once('-').unwrap_or_else(|| panic!("{out}"));
        assert!(
            a.len() == 4 && a.bytes().all(|b| b.is_ascii_lowercase()),
            "{out}"
        );
        assert!(
            b.len() == 4 && b.bytes().all(|b| b.is_ascii_lowercase()),
            "{out}"
        );
        assert!(e.obfuscate("http://www.acme.co.uk/").ends_with(".co.uk/"));
        assert!(e.obfuscate("http://db01.corp/").ends_with(".corp/"));
    }

    #[test]
    fn trailing_punctuation() {
        let cases = [
            ("See https://git.acme.com/x.", "https://git.acme.com/x"),
            ("(https://git.acme.com/x)", "https://git.acme.com/x"),
            ("<https://git.acme.com/x>", "https://git.acme.com/x"),
            ("[t](https://git.acme.com/x)", "https://git.acme.com/x"),
            ("\"https://git.acme.com/x\"", "https://git.acme.com/x"),
            ("https://git.acme.com/x?!,;:'", "https://git.acme.com/x"),
            (
                "https://acme.com/wiki/Foo_(bar)",
                "https://acme.com/wiki/Foo_(bar)",
            ),
            ("https://acme.com/a[0]", "https://acme.com/a[0]"),
        ];
        for (text, want) in cases {
            assert_eq!(found(text), vec![want], "{text}");
        }
    }

    #[test]
    fn authority_ends_at_field_separator() {
        for sep in [',', ';', '|'] {
            let text = format!("https://www.acme-corp.com{sep}4111111111111111");
            assert_eq!(UrlRule.detect(&text), vec![0..25], "{text}");
            assert_eq!(found(&text), vec!["https://www.acme-corp.com"], "{text}");
        }
        assert_eq!(
            found("https://www.acme-corp.com:8443,x"),
            vec!["https://www.acme-corp.com:8443"]
        );
        assert_eq!(
            found("https://www.acme-corp.com.;x"),
            vec!["https://www.acme-corp.com"]
        );
        for text in [
            "https://,x",
            "https://|x",
            "https://bob@;x",
            "https://bob@.,x",
        ] {
            assert!(found(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn separator_in_password_is_kept_in_the_url() {
        let text = "https://deploy:a,b;c@build.acme-corp.com/x";
        assert_eq!(found(text), vec![text]);
        assert_eq!(UrlRule.detect(text), vec![0..text.len()]);
    }

    #[test]
    fn separator_in_password_and_host() {
        let text = "https://deploy:a,b@build.acme-corp.com,4111111111111111";
        assert_eq!(found(text), vec!["https://deploy:a,b@build.acme-corp.com"]);
    }

    #[test]
    fn url_after_a_field_separator_is_found() {
        let text = "https://www.acme-corp.com;https://git.acme-corp.com/x?token=abc";
        assert_eq!(
            found(text),
            vec![
                "https://www.acme-corp.com",
                "https://git.acme-corp.com/x?token=abc"
            ]
        );
        assert_eq!(
            found("a://b,c://d|e://f;g"),
            vec!["a://b", "c://d", "e://f"]
        );
        // A cut candidate after a letter is skipped, the next URL in it is still found.
        assert_eq!(
            found("éhttps://acme-corp.com,https://git.acme-corp.com"),
            vec!["https://git.acme-corp.com"]
        );
        let out = engine().obfuscate(text);
        let token = out.split_once("?token=").unwrap().1;
        assert_eq!(token.len(), 3);
        assert_ne!(token, "abc");
    }

    /// The four lines of ticket 0073 that kept their token after ticket 0044.
    const QUERY_AFTER_CUT: [&str; 4] = [
        "https://www.acme-corp.com;git.acme-corp.com/reset?token=s3cretvalue",
        "https://www.acme-corp.com,reset?token=s3cretvalue",
        "https://www.acme-corp.com;/reset?token=s3cretvalue",
        "https://www.acme-corp.com;1https://git.acme-corp.com/?token=s3cretvalue",
    ];

    #[test]
    fn query_after_cut_url_is_replaced() {
        let e = engine();
        let www = e.obfuscate("https://www.acme-corp.com");
        assert_ne!(www, "https://www.acme-corp.com");
        for text in QUERY_AFTER_CUT {
            assert_eq!(
                found(text),
                vec!["https://www.acme-corp.com", "?token=s3cretvalue"],
                "{text}"
            );
            let out = e.obfuscate(text);
            assert!(!out.contains("s3cretvalue"), "{text}");
            assert!(!out.contains("acme-corp.com"), "{text}");
            assert_eq!(&out[..www.len()], www, "{text}");
            // The token gets the replacement it gets in a URL.
            let token = out.rsplit_once("?token=").unwrap().1;
            let in_url = e.obfuscate("https://git.acme-corp.com/?token=s3cretvalue");
            assert_eq!(token, in_url.rsplit_once("?token=").unwrap().1, "{text}");
        }
    }

    #[test]
    fn host_before_the_query_of_a_cut_url_is_left_to_the_hostname_rule() {
        let e = engine();
        let git = e.obfuscate("git.acme-corp.com");
        let out = e.obfuscate(QUERY_AFTER_CUT[0]);
        let field = out.split_once(';').unwrap().1;
        assert!(field.starts_with(&format!("{git}/reset?token=")), "{out}");
        let out = e.obfuscate(QUERY_AFTER_CUT[3]);
        let field = out.split_once(';').unwrap().1;
        assert!(
            field.starts_with(&format!("1https://{git}/?token=")),
            "{out}"
        );
    }

    #[test]
    fn query_and_fragment_after_cut_url() {
        let text = "https://www.acme-corp.com,x?a=1&b=2#frag.";
        assert_eq!(
            found(text),
            vec!["https://www.acme-corp.com", "?a=1&b=2#frag"]
        );
        assert_eq!(
            found("https://www.acme-corp.com,x#frag"),
            vec!["https://www.acme-corp.com", "#frag"]
        );
        // The fragment changes only where another rule finds a value in it.
        let e = engine();
        let out = e.obfuscate("https://www.acme-corp.com,x#frag");
        assert!(out.ends_with(",x#frag"), "{out}");
        let ip = e.obfuscate("192.0.2.40");
        let out = e.obfuscate("https://www.acme-corp.com,x#192.0.2.40");
        assert!(out.ends_with(&format!(",x#{ip}")), "{out}");
        // Empty values and keys stay, as in a URL.
        let out = e.obfuscate("https://www.acme-corp.com,x?a=&flag");
        assert!(out.ends_with(",x?a=&flag"), "{out}");
    }

    #[test]
    fn query_after_cut_url_ends_at_the_next_url() {
        let text = "https://www.acme-corp.com;x?t=abc;https://git.acme-corp.com/?u=def";
        assert_eq!(
            found(text),
            vec![
                "https://www.acme-corp.com",
                "?t=abc",
                "https://git.acme-corp.com/?u=def"
            ]
        );
        // A rest runs on across a skipped URL that is cut itself.
        let text = "https://www.acme-corp.com;1https://git.acme-corp.com,x?t=abc";
        assert_eq!(found(text), vec!["https://www.acme-corp.com", "?t=abc"]);
        // The rest of a URL that is not reported is not covered.
        for text in ["1https://www.acme-corp.com;x?t=abc", "https://;x?t=abc"] {
            assert!(found(text).is_empty(), "{text}");
        }
        // An allowed value is kept, as in a URL.
        let allow = crate::config::Allowlist::new(&["abc".to_string()]).unwrap();
        let out = engine()
            .with_allowlist(allow)
            .obfuscate("https://www.acme-corp.com;x?t=abc");
        assert!(out.ends_with(";x?t=abc"), "{out}");
    }

    #[test]
    fn field_without_query_after_cut_url_is_unchanged() {
        for text in [
            "https://www.acme-corp.com;git.acme-corp.com/reset",
            "https://www.acme-corp.com,reset",
            "https://www.acme-corp.com;x?",
        ] {
            assert_eq!(found(text), vec!["https://www.acme-corp.com"], "{text}");
        }
    }

    #[test]
    fn separator_after_the_authority_is_kept() {
        for text in [
            "https://acme-corp.com/a,b;c|d",
            "https://acme-corp.com?a=1,2;3",
            "https://acme-corp.com#a,b",
        ] {
            assert_eq!(found(text), vec![text]);
        }
    }

    #[test]
    fn not_detected() {
        for text in [
            "éhttps://acme.com/",
            "1http://a.b",
            "mailto:a@b.com",
            "http://",
            "http://.",
        ] {
            assert!(found(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn host_equals_bare_host() {
        let e = engine();
        let host = e.obfuscate("git.acme.com");
        assert_ne!(host, "git.acme.com");
        assert_eq!(
            e.obfuscate("https://git.acme.com/team/repo"),
            format!("https://{host}/team/repo")
        );
    }

    #[test]
    fn ip_hosts() {
        let e = engine();
        let v4 = e.obfuscate("10.0.0.5");
        let v6 = e.obfuscate("2001:db8::1");
        assert_ne!(v4, "10.0.0.5");
        assert_eq!(
            e.obfuscate("http://10.0.0.5:8080/health"),
            format!("http://{v4}:8080/health")
        );
        assert_eq!(
            e.obfuscate("http://[2001:db8::1]:8080/x"),
            format!("http://[{v6}]:8080/x")
        );
        assert_eq!(
            e.obfuscate("http://[2001:db8::1]/x"),
            format!("http://[{v6}]/x")
        );
        assert_eq!(
            e.obfuscate("http://127.0.0.1:80/x"),
            "http://127.0.0.1:80/x"
        );
    }

    #[test]
    fn unbracketed_ipv6_host_is_replaced() {
        let e = engine();
        let v6 = e.obfuscate("2001:db8:42::17");
        assert_ne!(v6, "2001:db8:42::17");
        assert_eq!(
            e.obfuscate("http://2001:db8:42::17/x"),
            format!("http://{v6}/x")
        );
        // A host whose split into address and port gives an address stays address and
        // port, as under `sagiri/v1` before: the whole host is tried only when the split
        // fails.
        assert_eq!(
            e.obfuscate("http://2001:db8:42::17:80/x"),
            format!("http://{v6}:80/x")
        );
        assert_eq!(
            e.obfuscate("http://2001:db8:42::17:80/x"),
            "http://3622:6b0f:f9a2:f6a8:25f4:e5b1:51f0:3044:80/x"
        );
        // An address the IPv6 rule keeps stays as it is.
        assert_eq!(e.obfuscate("http://::1/x"), "http://::1/x");
    }

    #[test]
    fn postgres_url() {
        let e = engine();
        let text = "postgres://admin:s3cret@db01.corp.internal:5432/app?sslmode=require";
        let out = e.obfuscate(text);
        let rest = out.strip_prefix("postgres://").unwrap();
        let (userinfo, rest) = rest.split_once('@').unwrap();
        let (user, pass) = userinfo.split_once(':').unwrap();
        assert!(user.len() == 5 && user != "admin");
        assert!(pass.len() == 6 && pass != "s3cret");
        let (hostport, rest) = rest.split_once('/').unwrap();
        let (host, port) = hostport.split_once(':').unwrap();
        assert_ne!(host, "db01.corp.internal");
        assert!(host.ends_with(".internal"));
        assert_eq!(port, "5432");
        let (path, query) = rest.split_once('?').unwrap();
        assert_eq!(path, "app");
        let value = query.strip_prefix("sslmode=").unwrap();
        assert!(value.len() == 7 && value != "require");
    }

    #[test]
    fn single_label_host() {
        let out = engine().obfuscate("http://db-prod-01:5432/");
        let host = out
            .strip_prefix("http://")
            .and_then(|s| s.strip_suffix(":5432/"))
            .unwrap();
        assert_eq!(host.len(), 10);
        assert_ne!(host, "db-prod-01");
        assert_eq!(host.matches('-').count(), 2);
    }

    #[test]
    fn nested_values() {
        let e = engine();
        let (a, b) = (e.obfuscate("10.0.0.5"), e.obfuscate("10.0.0.6"));
        let host = e.obfuscate("acme.com");
        assert_eq!(
            e.obfuscate("http://acme.com/nodes/10.0.0.5/status?peer=10.0.0.6"),
            format!("http://{host}/nodes/{a}/status?peer={b}")
        );
    }

    #[test]
    fn reserved_hosts() {
        let e = engine();
        assert!(e.analyze("http://localhost:3000/api").is_empty());
        assert!(e.analyze("https://example.com/").is_empty());
        let out = e.obfuscate("http://localhost:3000/api?token=abc123");
        let token = out
            .strip_prefix("http://localhost:3000/api?token=")
            .unwrap();
        assert_eq!(token.len(), 6);
        assert_ne!(token, "abc123");
    }

    #[test]
    fn byte_fidelity() {
        let e = engine();
        let text = "HTTPS://Git.Acme.COM:443/A%20b?x=1%2F2#Frag";
        let out = e.obfuscate(text);
        assert!(out.starts_with("HTTPS://"));
        // The query value `1%2F2` has digits around an escape: the digits change.
        let rest = out.split_once(":443/A%20b?x=").unwrap().1;
        let (v, frag) = rest.split_once('#').unwrap();
        assert_eq!(frag, "Frag");
        assert!(v.len() == 5 && &v[1..4] == "%2F" && v != "1%2F2");
        let host = out
            .strip_prefix("HTTPS://")
            .unwrap()
            .split(':')
            .next()
            .unwrap();
        let bare = e.obfuscate("git.acme.com");
        let (bare_label, bare_rest) = bare.split_once('.').unwrap();
        let (label, rest) = host.split_once('.').unwrap();
        assert_eq!(
            label,
            format!("{}{}", bare_label[..1].to_uppercase(), &bare_label[1..])
        );
        assert_eq!(rest.to_lowercase(), bare_rest);
        assert!(host.ends_with(".COM"));
    }

    #[test]
    fn escapes_in_query_value_are_kept() {
        let out = engine().obfuscate("http://acme.com/?q=ab%2Fcd%41ef");
        let q = out.split_once("?q=").unwrap().1;
        assert_eq!(q.len(), 12);
        assert_eq!(&q[2..5], "%2F");
        assert_eq!(&q[7..10], "%41");
        assert_ne!(&q[..2], "ab");
        assert_ne!(&q[5..7], "cd");
        assert_ne!(&q[10..], "ef");
        // Pieces have their own seeds: three different-looking pieces.
        assert!(q[..2] != q[5..7] && q[..2] != q[10..] && q[5..7] != q[10..]);
        let same = engine().obfuscate("http://acme.com/?q=ab%2Fab%41ab");
        let q = same.split_once("?q=").unwrap().1;
        assert!(
            q[..2] != q[5..7] && q[5..7] != q[10..] && q[..2] != q[10..],
            "{q}"
        );
    }

    #[test]
    fn escape_only_values_are_left_unchanged() {
        // Known limitation, pinned so that a later ticket changes it on purpose.
        let e = engine();
        assert!(e.analyze("http://localhost/?q=%41%42").is_empty());
        assert!(
            e.analyze("http://localhost/?city=%E6%9D%B1%E4%BA%AC")
                .is_empty()
        );
        let found = e.analyze("ftp://bob:%41%42%43@localhost/");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].original, "ftp://bob:%41%42%43@localhost/");
        let out = e.obfuscate("ftp://bob:%41%42%43@localhost/");
        assert!(out.ends_with(":%41%42%43@localhost/"));
    }

    #[test]
    fn escape_boundary_covers_ip_rules() {
        let e = engine();
        let a = e.obfuscate("10.0.0.5");
        let b = e.obfuscate("10.0.0.6");
        let out = e.obfuscate("http://localhost/?p=10.0.0.5%2C10.0.0.6");
        assert_eq!(out, format!("http://localhost/?p={a}%2C{b}"));
        let c = e.obfuscate("2001:db8:42::17");
        let out = e.obfuscate("http://localhost/?p=x%3D2001:db8:42::17");
        assert_eq!(out, format!("http://localhost/?p=x%3D{c}"));
    }

    #[test]
    fn userinfo_escape_is_kept() {
        let out = engine().obfuscate("ftp://bob:p%40ss@localhost/");
        let pass = out.split(':').nth(2).unwrap().split('@').next().unwrap();
        assert_eq!(pass.len(), 6);
        assert_eq!(&pass[1..4], "%40");
        assert_ne!(pass, "p%40ss");
    }

    #[test]
    fn encoded_url_in_query_value_and_path() {
        let e = engine();
        let acme = e.obfuscate("acme.com");
        let git = e.obfuscate("git.acme.com");
        assert_eq!(
            e.obfuscate("https://acme.com/?redirect=https%3A%2F%2Fgit.acme.com%2F"),
            format!("https://{acme}/?redirect=https%3A%2F%2F{git}%2F")
        );
        assert_eq!(
            e.obfuscate("https://acme.com/go/https%3A%2F%2Fgit.acme.com%2Fx"),
            format!("https://{acme}/go/https%3A%2F%2F{git}%2Fx")
        );
    }

    #[test]
    fn digits_and_dots_host_that_is_not_ipv4_is_kept() {
        let e = engine();
        assert!(e.analyze("http://1.2.3/x").is_empty());
        assert!(e.analyze("http://1.2.3.4.5/x").is_empty());
    }

    #[test]
    fn ip_prefixed_dns_name_maps_label_wise() {
        // `10.0.0.5.nip.io` is a hostname; the digit labels are mimicked, not IP-mapped.
        assert_eq!(engine().obfuscate("10.0.0.5.nip.io"), "97.9.9.8.dun.io");
    }

    #[test]
    fn same_query_value_same_replacement() {
        let e = engine();
        let a = e.obfuscate("http://acme.com/a?token=abc123");
        let b = e.obfuscate("https://other-host.net/b?x=1&token=abc123");
        let ta = a.split_once("token=").unwrap().1;
        let tb = b.split_once("token=").unwrap().1;
        assert_eq!(ta, tb);
        assert_ne!(ta, "abc123");
    }

    #[test]
    fn keys_empty_values_and_valueless_pairs_kept() {
        let e = engine();
        let out = e.obfuscate("http://localhost/?a=&flag&b=xyz");
        assert!(out.starts_with("http://localhost/?a=&flag&b="));
        assert_ne!(out, "http://localhost/?a=&flag&b=xyz");
    }

    #[test]
    fn valueless_part_is_nested() {
        let e = engine();
        let address = "jane.doe@acme-corp.com";
        let out = e.obfuscate(&format!(
            "https://build.acme-corp.com/unsubscribe?{address}"
        ));
        assert!(!out.contains(address), "{out}");
        let (_, part) = out.split_once('?').unwrap();
        assert_eq!(part, e.obfuscate(address));
    }

    #[test]
    fn valueless_part_with_other_kinds_is_nested() {
        let terms = ["Falcon".to_string()];
        let mut rules: Vec<Box<dyn Rule>> =
            vec![Box::new(crate::rules::term::TermRule::new(&terms).unwrap())];
        rules.extend(default_rules());
        let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
        let e = Engine::new(Pseudonymizer::new(&key), rules);
        for (url, bare) in [
            ("http://localhost:8080/?10.20.30.40", "10.20.30.40"),
            ("http://localhost/x?+41791234567", "+41791234567"),
            ("http://localhost/x?Falcon", "Falcon"),
        ] {
            let out = e.obfuscate(url);
            let (head, part) = out.split_once('?').unwrap();
            assert_eq!(head, url.split_once('?').unwrap().0, "{out}");
            assert_ne!(part, bare, "{out}");
            assert_eq!(part, e.obfuscate(bare), "{out}");
        }
    }

    #[test]
    fn valueless_flag_is_kept() {
        let e = engine();
        let text = "https://a.test/x?debug&verbose";
        assert_eq!(e.obfuscate(text), text);
    }

    #[test]
    fn nothing_to_replace_means_no_finding() {
        let e = engine();
        for t in [
            "http://localhost/",
            "file:///etc/hosts",
            "https://www.example.org/a?b=",
        ] {
            assert!(e.analyze(t).is_empty(), "{t}");
        }
    }

    #[test]
    fn userinfo_without_password() {
        let out = engine().obfuscate("ftp://bob@localhost/");
        let user = out
            .strip_prefix("ftp://")
            .unwrap()
            .split('@')
            .next()
            .unwrap();
        assert_eq!(user.len(), 3);
        assert_ne!(user, "bob");
    }

    #[test]
    fn long_host_and_allow_entries() {
        let host = format!("{}com", "ab.".repeat(99));
        assert!(host.len() > 253);
        let text = format!("https://{host}/x");
        let with = |entry: &str| {
            let allow = crate::config::Allowlist::new(&[entry.to_string()]).unwrap();
            engine().with_allowlist(allow)
        };
        // An exact entry keeps the host, in any case.
        assert_eq!(with(&host.to_uppercase()).obfuscate(&text), text);
        // A wildcard covers only names of at most 253 bytes.
        let out = with("*.com").obfuscate(&text);
        assert_ne!(out, text);
        assert_eq!(out, engine().obfuscate(&text));
    }

    #[test]
    fn line_count_is_preserved() {
        let text = "a https://git.acme.com/x\nb https://acme.com/?q=1\n";
        assert_eq!(engine().obfuscate(text).lines().count(), 2);
    }
}
