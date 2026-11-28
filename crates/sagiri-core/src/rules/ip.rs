//! IPv4 and IPv6 address rules.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::ops::Range;
use std::str::FromStr;
use std::sync::LazyLock;

use regex::Regex;

use crate::pseudo::Pseudonymizer;
use crate::rule::{Context, Kind, Rule};

static V4_CANDIDATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}").expect("regex"));

static V4_AT_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}").expect("regex")
});

static V6_RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9A-Fa-f:.]+").expect("regex"));

/// Byte offsets right after each percent escape (`%` and two hex digits) in `text`.
fn escape_ends(text: &str) -> impl Iterator<Item = usize> + '_ {
    let b = text.as_bytes();
    (0..b.len().saturating_sub(2))
        .filter(move |&i| {
            b[i] == b'%' && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit()
        })
        .map(|i| i + 3)
}

/// True if a percent escape ends at `at`, so that `at` is a boundary.
fn after_escape(text: &str, at: usize) -> bool {
    let b = text.as_bytes();
    at >= 3 && b[at - 3] == b'%' && b[at - 2].is_ascii_hexdigit() && b[at - 1].is_ascii_hexdigit()
}

fn char_before(text: &str, at: usize) -> Option<char> {
    text[..at].chars().next_back()
}

fn char_after(text: &str, at: usize) -> Option<char> {
    text[at..].chars().next()
}

/// True if the text after `end` is a `.` followed by an alphanumeric character.
fn dot_then_alnum(text: &str, end: usize) -> bool {
    let mut it = text[end..].chars();
    it.next() == Some('.') && it.next().is_some_and(char::is_alphanumeric)
}

/// Parses dotted decimal, accepting leading zeros (read as decimal).
pub(crate) fn parse_v4_lenient(s: &str) -> Option<Ipv4Addr> {
    let mut octets = [0u8; 4];
    let mut parts = s.split('.');
    for o in &mut octets {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *o = part
            .parse::<u16>()
            .ok()
            .and_then(|v| u8::try_from(v).ok())?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(Ipv4Addr::from(octets))
}

/// Addresses that are never replaced: 0/8, 127/8, 224/4 and 240/4.
fn v4_never_replaced(addr: Ipv4Addr) -> bool {
    let first = addr.octets()[0];
    first == 0 || first == 127 || first >= 224
}

fn v4_in_block(v: u32, net: u32, bits: u32) -> bool {
    v >> (32 - bits) == net >> (32 - bits)
}

const NET_10: u32 = 0x0a00_0000;
const NET_172_16: u32 = 0xac10_0000;
const NET_192_168: u32 = 0xc0a8_0000;
const NET_169_254: u32 = 0xa9fe_0000;
const NET_100_64: u32 = 0x6440_0000;

fn v4_is_public(v: u32) -> bool {
    !v4_never_replaced(Ipv4Addr::from(v))
        && !v4_in_block(v, NET_10, 8)
        && !v4_in_block(v, NET_172_16, 12)
        && !v4_in_block(v, NET_192_168, 16)
        && !v4_in_block(v, NET_169_254, 16)
        && !v4_in_block(v, NET_100_64, 10)
}

/// Maps an IPv4 address to another one of the same category, injectively.
/// Never-replaced addresses are returned unchanged.
///
/// The categories are the private networks `10/8`, `172.16/12` and `192.168/16`, the
/// link-local `169.254/16`, the shared `100.64/10`, and all other public addresses.
/// Never replaced are `0/8`, `127/8`, `224/4` and `240/4`. Two distinct addresses never
/// get the same replacement. This is the mapping of [`Ipv4Rule`]; a URL with an address
/// as host uses it as well.
///
/// ```
/// use sagiri_core::rules::ip::pseudonymize_v4;
/// use std::net::Ipv4Addr;
/// # use sagiri_core::{key::Key, pseudo::Pseudonymizer};
/// # let p = Pseudonymizer::new(&Key::from_bytes(std::array::from_fn(|i| i as u8)));
///
/// let addr = Ipv4Addr::new(192, 0, 2, 10);
/// let fake = pseudonymize_v4(addr, &p);
/// assert_ne!(fake, addr);
/// assert!(!fake.is_private() && !fake.is_loopback());
/// assert_eq!(pseudonymize_v4(addr, &p), fake);
///
/// assert_eq!(pseudonymize_v4(Ipv4Addr::LOCALHOST, &p), Ipv4Addr::LOCALHOST);
/// ```
pub fn pseudonymize_v4(addr: Ipv4Addr, p: &Pseudonymizer) -> Ipv4Addr {
    if v4_never_replaced(addr) {
        return addr;
    }
    let v = u32::from(addr);
    let within = |domain: &str, net: u32, bits: u32| -> u32 {
        let low_bits = 32 - bits;
        let low = u64::from(v & ((1u32 << low_bits) - 1));
        let mapped = p.permute(domain, low_bits, low);
        net | mapped as u32
    };
    let out = if v4_in_block(v, NET_10, 8) {
        within("ipv4/10", NET_10, 8)
    } else if v4_in_block(v, NET_172_16, 12) {
        within("ipv4/172.16", NET_172_16, 12)
    } else if v4_in_block(v, NET_192_168, 16) {
        within("ipv4/192.168", NET_192_168, 16)
    } else if v4_in_block(v, NET_169_254, 16) {
        within("ipv4/169.254", NET_169_254, 16)
    } else if v4_in_block(v, NET_100_64, 10) {
        within("ipv4/100.64", NET_100_64, 10)
    } else {
        p.permute_within("ipv4/public", 32, u64::from(v), |x| v4_is_public(x as u32)) as u32
    };
    Ipv4Addr::from(out)
}

/// Addresses that are never replaced: `::`, `::1` and `ff00::/8`.
fn v6_never_replaced(addr: Ipv6Addr) -> bool {
    addr == Ipv6Addr::UNSPECIFIED || addr == Ipv6Addr::LOCALHOST || addr.octets()[0] == 0xff
}

/// True if [`pseudonymize_v6`] returns `addr` unchanged: a never-replaced address, or an
/// IPv4-mapped address whose embedded address is never replaced.
fn v6_kept(addr: Ipv6Addr) -> bool {
    v6_never_replaced(addr) || addr.to_ipv4_mapped().is_some_and(v4_never_replaced)
}

/// Maps an IPv6 address to another one of the same category.
/// Never-replaced addresses are returned unchanged.
///
/// The categories are link-local `fe80::/10` (the prefix and the zero bits are kept),
/// unique local `fc00::/7`, global unicast `2000::/3` and all others. An IPv4-mapped
/// address goes through [`pseudonymize_v4`]. Never replaced are `::`, `::1` and
/// multicast `ff00::/8`. This is the mapping of [`Ipv6Rule`].
///
/// ```
/// use sagiri_core::rules::ip::pseudonymize_v6;
/// use std::net::Ipv6Addr;
/// # use sagiri_core::{key::Key, pseudo::Pseudonymizer};
/// # let p = Pseudonymizer::new(&Key::from_bytes(std::array::from_fn(|i| i as u8)));
///
/// // A golden vector of the test key.
/// let addr: Ipv6Addr = "2001:db8::1".parse()?;
/// let fake: Ipv6Addr = "3f0c:37ea:8c11:a1a7:9cb1:1d09:d2b3:3305".parse()?;
/// assert_eq!(pseudonymize_v6(addr, &p), fake);
///
/// assert_eq!(pseudonymize_v6(Ipv6Addr::LOCALHOST, &p), Ipv6Addr::LOCALHOST);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn pseudonymize_v6(addr: Ipv6Addr, p: &Pseudonymizer) -> Ipv6Addr {
    if v6_never_replaced(addr) {
        return addr;
    }
    if let Some(v4) = addr.to_ipv4_mapped() {
        return pseudonymize_v4(v4, p).to_ipv6_mapped();
    }
    let orig = addr.octets();
    let mut out = orig;
    if addr.segments()[0] & 0xffc0 == 0xfe80 {
        p.stream("ipv6/link-local", &orig).fill(&mut out[8..]);
    } else if orig[0] & 0xfe == 0xfc {
        p.stream("ipv6/ula", &orig).fill(&mut out[1..]);
    } else if orig[0] & 0xe0 == 0x20 {
        // The stream fills all 16 bytes, then the top 3 bits of the first byte are set
        // back to the original `001` prefix, so the low 125 bits come from the stream.
        // The golden vectors depend on this layout.
        p.stream("ipv6/global", &orig).fill(&mut out);
        out[0] = (orig[0] & 0xe0) | (out[0] & 0x1f);
    } else {
        p.stream("ipv6/other", &orig).fill(&mut out[2..]);
    }
    Ipv6Addr::from(out)
}

/// Detects and replaces IPv4 addresses.
///
/// Matches dotted decimal; leading zeros are read as decimal, so `192.0.2.010` and
/// `192.0.2.10` are one address with one replacement. Never-replaced addresses are not
/// reported.
///
/// A percent escape directly before an address is a boundary, so the address in
/// `%2F192.0.2.10` is found. When the escape's last digits and the text after it are an
/// address together, that longer match wins and the address after the escape is not
/// reported: `%203.0.113.5` reports `203.0.113.5`, while `%2010.0.0.1` reports `10.0.0.1`.
/// The longer match wins also when it is never replaced, so `%127.0.0.1` reports nothing.
/// Reported ranges never overlap.
pub struct Ipv4Rule;

impl Rule for Ipv4Rule {
    fn kind(&self) -> Kind {
        Kind::Ipv4
    }

    fn detect(&self, text: &str) -> Vec<Range<usize>> {
        // Every address, reported or not: a never-replaced one still wins over the
        // address after an escape inside it (`%127.0.0.1`).
        let whole: Vec<(Range<usize>, Ipv4Addr)> = V4_CANDIDATE
            .find_iter(text)
            .filter_map(|m| v4_at(text, m.start(), m.end(), false).map(|a| (m.range(), a)))
            .collect();
        let mut out: Vec<Range<usize>> = whole
            .iter()
            .filter(|(_, a)| !v4_never_replaced(*a))
            .map(|(r, _)| r.clone())
            .collect();
        // The hex digits of an escape can run into the address (`%2010.0.0.1`), so the
        // address after each escape is a candidate of its own. It is used only where no
        // address was found: the whole run wins when it is an address (`%203.0.113.5`).
        // `whole` is sorted by start and its ranges do not overlap, so a binary search
        // finds the only range that can overlap a candidate starting at `r.start`.
        let overlaps_whole = |r: &Range<usize>| {
            let i = whole.partition_point(|(o, _)| o.end <= r.start);
            whole.get(i).is_some_and(|(o, _)| o.start < r.end)
        };
        let after_escapes: Vec<Range<usize>> = escape_ends(text)
            .filter_map(|at| V4_AT_START.find(&text[at..]).map(|m| at..at + m.end()))
            .filter(|r| v4_at(text, r.start, r.end, true).is_some_and(|a| !v4_never_replaced(a)))
            .filter(|r| !overlaps_whole(r))
            .collect();
        if !after_escapes.is_empty() {
            out.extend(after_escapes);
            out.sort_unstable_by_key(|r| r.start);
        }
        out
    }

    fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
        match parse_v4_lenient(original) {
            Some(a) => pseudonymize_v4(a, ctx.pseudo()).to_string(),
            None => original.to_string(),
        }
    }
}

/// The IPv6 address in the run `text[start..run_end]`, if the run is one, reported or not.
fn v6_at(text: &str, start: usize, run_end: usize) -> Option<(Range<usize>, Ipv6Addr)> {
    let run = &text[start..run_end];
    if run.bytes().filter(|&b| b == b':').count() < 2 {
        return None;
    }
    if !after_escape(text, start) && char_before(text, start).is_some_and(char::is_alphanumeric) {
        return None;
    }
    // Trailing dots are sentence punctuation, not part of the address.
    let trimmed = run.trim_end_matches('.');
    let end = start + trimmed.len();
    if char_after(text, end).is_some_and(char::is_alphanumeric) || dot_then_alnum(text, end) {
        return None;
    }
    Ipv6Addr::from_str(trimmed).ok().map(|a| (start..end, a))
}

/// The IPv4 address `text[start..end]`, if it is one between boundaries, reported or not.
/// `escaped`: a percent escape ends at `start` and is the boundary before the address.
fn v4_at(text: &str, start: usize, end: usize, escaped: bool) -> Option<Ipv4Addr> {
    if !escaped
        && char_before(text, start).is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
    {
        return None;
    }
    if char_after(text, end).is_some_and(|c| c.is_alphanumeric() || c == '_')
        || dot_then_alnum(text, end)
    {
        return None;
    }
    parse_v4_lenient(&text[start..end])
}

/// Detects and replaces IPv6 addresses.
///
/// Every textual form of an address that [`Ipv6Addr`] parses is accepted; the canonical
/// form is the parsed address, and the replacement is written in its compressed form.
///
/// A percent escape directly before an address is a boundary, as for [`Ipv4Rule`]. When the
/// whole run of hex digits, colons and dots after the `%` is an address, that address wins:
/// `%2001:db8::1` reports `2001:db8::1`, while `%3D2001:db8::1` reports `2001:db8::1` after
/// the escape `%3D`. That address wins also when it is never replaced, so `%ff02::1`
/// reports nothing.
pub struct Ipv6Rule;

impl Rule for Ipv6Rule {
    fn kind(&self) -> Kind {
        Kind::Ipv6
    }

    fn detect(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        for m in V6_RUN.find_iter(text) {
            // A run right after `%` starts with the hex digits of an escape, and the
            // escape is a boundary. The whole run wins when it is an address, reported or
            // not (`%ff02::1`); the address after the escape is tried only when it is not.
            let escaped = m.start() + 2 <= m.end() && after_escape(text, m.start() + 2);
            let mut starts = [m.start()]
                .into_iter()
                .chain(escaped.then_some(m.start() + 2));
            if let Some((r, a)) = starts.find_map(|start| v6_at(text, start, m.end()))
                && !v6_kept(a)
            {
                out.push(r);
            }
        }
        out
    }

    fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
        match Ipv6Addr::from_str(original) {
            Ok(a) => pseudonymize_v6(a, ctx.pseudo()).to_string(),
            Err(_) => original.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, render};
    use crate::key::Key;

    fn test_pseudo() -> Pseudonymizer {
        let mut b = [0u8; 32];
        for (i, x) in b.iter_mut().enumerate() {
            *x = i as u8;
        }
        Pseudonymizer::new(&Key::from_bytes(b))
    }

    fn engine() -> Engine {
        Engine::new(test_pseudo(), vec![Box::new(Ipv4Rule), Box::new(Ipv6Rule)])
    }

    fn found(text: &str) -> Vec<String> {
        engine()
            .analyze(text)
            .into_iter()
            .map(|f| f.original)
            .collect()
    }

    fn detect_all(text: &str) -> Vec<String> {
        let mut v: Vec<Range<usize>> = Ipv4Rule.detect(text);
        v.extend(Ipv6Rule.detect(text));
        v.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
        v.into_iter().map(|r| text[r].to_string()).collect()
    }

    #[test]
    fn detection_table() {
        let cases = [
            ("10.0.0.1", "10.0.0.1"),
            ("(10.0.0.1)", "10.0.0.1"),
            ("10.0.0.1:8080", "10.0.0.1"),
            ("10.0.0.0/8", "10.0.0.0"),
            ("ip=10.0.0.1,", "10.0.0.1"),
            ("010.001.000.001", "010.001.000.001"),
            ("[2001:db8::1]:443", "2001:db8::1"),
            ("fe80::1%eth0", "fe80::1"),
            ("2001:db8::/32", "2001:db8::"),
            ("::ffff:192.168.1.10", "::ffff:192.168.1.10"),
            ("at 10.0.0.1.", "10.0.0.1"),
            ("at 2001:db8::1.", "2001:db8::1"),
        ];
        for (text, want) in cases {
            assert_eq!(found(text), vec![want.to_string()], "{text}");
        }
    }

    #[test]
    fn rejection_table() {
        for text in [
            "256.1.1.1",
            "1.2.3.4.5",
            "v1.2.3.4",
            "libfoo-1.2.3.4.tar.gz",
            "12:34:56",
            "aa:bb:cc:dd:ee:ff",
            "1.2.3",
            "x10.0.0.1",
            "_10.0.0.1",
            "10.0.0.1_",
            "x2001:db8::1",
            "a.2001:db8::1",
            "2001:db8::1:",
            "2001:db8::1.com",
            "2001:db8::1.net",
            "2001:db8::1.org",
            "host.10.0.0.1",
            "x.10.0.0.1",
            "2001:db8::1g",
        ] {
            assert!(detect_all(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn escape_is_a_boundary() {
        assert_eq!(found("%2F10.20.30.40"), ["10.20.30.40"]);
        assert_eq!(found("x%3D2001:db8:42::17"), ["2001:db8:42::17"]);
        assert_eq!(found("a%2010.0.0.1"), ["10.0.0.1"]);
        assert_eq!(found("p=10.0.0.5%2C10.0.0.6"), ["10.0.0.5", "10.0.0.6"]);
        // The whole run wins when it is an address itself.
        assert_eq!(found("%203.0.113.5"), ["203.0.113.5"]);
        assert_eq!(detect_all("%203.0.113.5"), ["203.0.113.5"]);
        assert_eq!(found("%2001:db8::1"), ["2001:db8::1"]);
        assert_eq!(found("100%2001:db8::1"), ["2001:db8::1"]);
        assert_eq!(found("%20ab::1"), ["20ab::1"]);
        assert_eq!(found("%2F2001:db8::1."), ["2001:db8::1"]);
        // The escape is a boundary before the address; the end is checked as before.
        for text in [
            "%2F10.20.30.40x",
            "%2F1.2.3.4.5",
            "%2F2001:db8::1g",
            "%2G10.0.0.1",
        ] {
            assert!(detect_all(text).is_empty(), "{text}");
        }
        let e = engine();
        let bare = e.obfuscate("10.20.30.40");
        assert_ne!(bare, "10.20.30.40");
        assert_eq!(e.obfuscate("%2F10.20.30.40"), format!("%2F{bare}"));
        let bare6 = e.obfuscate("2001:db8:42::17");
        assert_eq!(e.obfuscate("x%3D2001:db8:42::17"), format!("x%3D{bare6}"));
    }

    #[test]
    fn never_replaced_run_before_escape_is_kept() {
        let e = engine();
        for text in [
            "%127.0.0.1",
            "%255.255.255.255",
            "%ff02::1",
            "x%127.0.0.1",
            "%224.0.0.251",
            "%ff02::1:2",
        ] {
            assert!(
                detect_all(text).is_empty(),
                "{text}: {:?}",
                detect_all(text)
            );
            assert_eq!(e.obfuscate(text), text);
        }
        assert_eq!(found("%2010.0.0.1"), ["10.0.0.1"]);
    }

    #[test]
    fn never_replaced_not_detected_or_changed() {
        for text in [
            "0.0.0.0",
            "127.0.0.1",
            "255.255.255.0",
            "255.255.255.255",
            "224.0.0.251",
            "::",
            "::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:0.0.0.0",
            "::ffff:224.0.0.251",
        ] {
            assert!(detect_all(text).is_empty(), "{text}");
            assert_eq!(engine().obfuscate(text), text);
        }
    }

    fn category(a: Ipv4Addr) -> u8 {
        let v = u32::from(a);
        if v4_in_block(v, NET_10, 8) {
            1
        } else if v4_in_block(v, NET_172_16, 12) {
            2
        } else if v4_in_block(v, NET_192_168, 16) {
            3
        } else if v4_in_block(v, NET_169_254, 16) {
            4
        } else if v4_in_block(v, NET_100_64, 10) {
            5
        } else if v4_is_public(v) {
            6
        } else {
            0
        }
    }

    #[test]
    fn category_table() {
        let p = test_pseudo();
        for (s, cat) in [
            ("10.1.2.3", 1),
            ("172.16.5.6", 2),
            ("172.31.255.255", 2),
            ("192.168.1.1", 3),
            ("169.254.9.9", 4),
            ("100.64.0.1", 5),
            ("100.127.255.254", 5),
            ("172.55.0.1", 6),
            ("198.51.100.8", 6),
            ("203.0.113.7", 6),
        ] {
            let a: Ipv4Addr = s.parse().unwrap();
            assert_eq!(category(a), cat, "{s}");
            let m = pseudonymize_v4(a, &p);
            assert_eq!(category(m), cat, "{s} -> {m}");
        }
    }

    #[test]
    fn ipv4_192_168_is_bijective() {
        let p = test_pseudo();
        let mut seen = vec![false; 65536];
        for low in 0..65536u32 {
            let m = u32::from(pseudonymize_v4(Ipv4Addr::from(NET_192_168 | low), &p));
            assert_eq!(m >> 16, NET_192_168 >> 16);
            let idx = (m & 0xffff) as usize;
            assert!(!seen[idx], "collision");
            seen[idx] = true;
        }
    }

    #[test]
    fn ten_and_public_samples_do_not_collide() {
        use std::collections::HashSet;
        let p = test_pseudo();

        // Stride 167 is odd, so inputs are distinct modulo 2^24.
        let mut seen = HashSet::new();
        for i in 0..100_000u32 {
            let a = NET_10 | (i.wrapping_mul(167) & 0x00ff_ffff);
            let m = pseudonymize_v4(Ipv4Addr::from(a), &p);
            assert_eq!(category(m), 1);
            seen.insert(u32::from(m));
        }
        assert_eq!(seen.len(), 100_000);

        let mut seen = HashSet::new();
        let mut inputs = HashSet::new();
        let mut x = 0x0100_0001u32;
        while inputs.len() < 100_000 {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if !v4_is_public(x) || !inputs.insert(x) {
                continue;
            }
            let m = pseudonymize_v4(Ipv4Addr::from(x), &p);
            assert!(v4_is_public(u32::from(m)));
            seen.insert(u32::from(m));
        }
        assert_eq!(seen.len(), 100_000);
    }

    #[test]
    fn equivalent_spellings_map_equal() {
        let e = engine();
        assert_eq!(e.obfuscate("010.001.000.001"), e.obfuscate("10.1.0.1"));
        assert_ne!(e.obfuscate("10.1.0.1"), "10.1.0.1");
        assert_eq!(
            e.obfuscate("2001:DB8::1"),
            e.obfuscate("2001:db8:0:0:0:0:0:1")
        );
        assert_ne!(e.obfuscate("2001:db8::1"), "2001:db8::1");
    }

    #[test]
    fn mapped_uses_v4_mapping() {
        let p = test_pseudo();
        let v4 = pseudonymize_v4("192.168.1.10".parse().unwrap(), &p);
        let m = pseudonymize_v6("::ffff:192.168.1.10".parse().unwrap(), &p);
        assert_eq!(m.to_string(), format!("::ffff:{v4}"));
        let f = engine().analyze("::ffff:192.168.1.10");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].kind, Kind::Ipv6);
    }

    #[test]
    fn v6_categories_preserved() {
        let p = test_pseudo();
        let a: Ipv6Addr = "fe80::1234:5678".parse().unwrap();
        let m = pseudonymize_v6(a, &p);
        assert_eq!(m.octets()[..8], a.octets()[..8]);
        assert_ne!(m, a);
        let a: Ipv6Addr = "fd12:3456::1".parse().unwrap();
        let m = pseudonymize_v6(a, &p);
        assert_eq!(m.octets()[0], 0xfd);
        assert_ne!(m, a);
        let a: Ipv6Addr = "2001:db8::1".parse().unwrap();
        let m = pseudonymize_v6(a, &p);
        assert_eq!(m.octets()[0] & 0xe0, 0x20);
        assert_ne!(m, a);
        let a: Ipv6Addr = "64:ff9b::1".parse().unwrap();
        let m = pseudonymize_v6(a, &p);
        assert_eq!(m.octets()[..2], a.octets()[..2]);
        assert_ne!(m, a);
    }

    #[test]
    fn surrounding_text_is_kept() {
        let text = "a (10.0.0.1:80) b\n[2001:db8::1]:443 /8 10.0.0.0/8 fe80::1%eth0\n";
        let e = engine();
        let findings = e.analyze(text);
        assert_eq!(findings.len(), 4);
        let r = render(text, &findings, |_| true);
        assert_eq!(r.text, e.obfuscate(text));
        assert_eq!(r.spans.len(), findings.len());
        // Every gap between findings has the same bytes in input and output.
        let (mut pos_in, mut pos_out) = (0, 0);
        for s in &r.spans {
            let f = &findings[s.finding];
            assert!(s.replaced);
            assert_eq!(r.text[s.range.clone()], f.replacement);
            assert_eq!(r.text[pos_out..s.range.start], text[pos_in..f.span.start]);
            pos_in = f.span.end;
            pos_out = s.range.end;
        }
        assert_eq!(r.text[pos_out..], text[pos_in..]);
    }
}
