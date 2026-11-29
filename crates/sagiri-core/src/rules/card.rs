//! Payment card rule: Luhn-valid numbers with a recognized brand prefix and length.

use std::ops::Range;

use crate::rule::{Context, Kind, Rule};

const MIN_DIGITS: usize = 13;
const MAX_DIGITS: usize = 19;

fn num(d: &[u8], len: usize) -> u32 {
    d[..len]
        .iter()
        .fold(0, |a, &b| a * 10 + u32::from(b - b'0'))
}

/// Length of the brand prefix if `d` (ASCII digits) has a recognized brand prefix and a
/// length valid for that brand.
fn brand_prefix_len(d: &[u8]) -> Option<usize> {
    let n = d.len();
    if !(MIN_DIGITS..=MAX_DIGITS).contains(&n) {
        return None;
    }
    let p2 = num(d, 2);
    let p3 = num(d, 3);
    let p4 = num(d, 4);
    // Visa
    if d[0] == b'4' && matches!(n, 13 | 16 | 19) {
        return Some(1);
    }
    // Mastercard
    if n == 16 {
        if (51..=55).contains(&p2) {
            return Some(2);
        }
        if (2221..=2720).contains(&p4) {
            return Some(4);
        }
    }
    // American Express
    if n == 15 && (p2 == 34 || p2 == 37) {
        return Some(2);
    }
    // Discover
    if n >= 16 {
        if p4 == 6011 {
            return Some(4);
        }
        if (644..=649).contains(&p3) {
            return Some(3);
        }
        if p2 == 65 {
            return Some(2);
        }
    }
    // Diners Club
    if n >= 14 {
        if (300..=305).contains(&p3) {
            return Some(3);
        }
        if matches!(p2, 36 | 38 | 39) {
            return Some(2);
        }
    }
    // JCB
    if n >= 16 && (3528..=3589).contains(&p4) {
        return Some(4);
    }
    // UnionPay
    if n >= 16 && p2 == 62 {
        return Some(2);
    }
    // Maestro
    if matches!(
        p4,
        5018 | 5020 | 5038 | 5893 | 6304 | 6759 | 6761 | 6762 | 6763
    ) {
        return Some(4);
    }
    None
}

/// Luhn sum over `d`; with `skip_last` the last digit is left out of the sum.
fn luhn_sum(d: &[u8], skip_last: bool) -> u32 {
    let mut sum = 0;
    for (i, &b) in d.iter().rev().enumerate().skip(usize::from(skip_last)) {
        let mut v = u32::from(b - b'0');
        if i % 2 == 1 {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        sum += v;
    }
    sum
}

fn luhn_valid(d: &[u8]) -> bool {
    luhn_sum(d, false).is_multiple_of(10)
}

fn luhn_check_digit(d_without_last: &[u8]) -> u8 {
    // Append a placeholder so positions line up, then skip it.
    let mut v = d_without_last.to_vec();
    v.push(b'0');
    b'0' + ((10 - luhn_sum(&v, true) % 10) % 10) as u8
}

/// Byte length of a group separator at `at`: a group space or a hyphen. 0 if none.
fn separator_len(text: &str, at: usize) -> usize {
    if text.as_bytes().get(at) == Some(&b'-') {
        1
    } else {
        super::group_space_len(text, at)
    }
}

/// The maximal run of digit groups starting at `start`: either one digit run (the
/// contiguous form), or a first group of exactly 4 digits followed by groups of 3-6
/// digits, joined by single spaces (ASCII, no-break or narrow no-break) or single
/// hyphens, one separator throughout. Returns the end offset and the digit count.
fn run_from(text: &str, start: usize) -> (usize, usize) {
    let b = text.as_bytes();
    let digit_run = |from: usize| {
        let mut p = from;
        while p < b.len() && b[p].is_ascii_digit() {
            p += 1;
        }
        p
    };
    let mut end = digit_run(start);
    let mut digits = end - start;
    if digits != 4 {
        return (end, digits);
    }
    let mut sep: Option<&[u8]> = None;
    loop {
        let sl = separator_len(text, end);
        if sl == 0 {
            break;
        }
        let this = &b[end..end + sl];
        if sep.is_some_and(|s| s != this) || !b.get(end + sl).is_some_and(u8::is_ascii_digit) {
            break;
        }
        let ge = digit_run(end + sl);
        if !(3..=6).contains(&(ge - end - sl)) {
            break;
        }
        sep = Some(this);
        digits += ge - end - sl;
        end = ge;
    }
    (end, digits)
}

/// True if `at` is a hyphen directly followed by a digit (a hyphen joins, a space separates).
fn hyphen_digit_at(b: &[u8], at: usize) -> bool {
    b.get(at) == Some(&b'-') && b.get(at + 1).is_some_and(u8::is_ascii_digit)
}

/// Detects and replaces payment card numbers.
pub struct PaymentCardRule;

impl Rule for PaymentCardRule {
    fn kind(&self) -> Kind {
        Kind::PaymentCard
    }

    fn detect(&self, text: &str) -> Vec<Range<usize>> {
        let b = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            let at_start = b[i].is_ascii_digit()
                && text[..i]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric());
            if !at_start {
                i += 1;
                continue;
            }
            let (end, digits) = run_from(text, i);
            // A contiguous run (no separator inside) next to `,` is a complete field, as in
            // an unquoted CSV line: 13 to 19 digits that pass the Luhn check and carry a
            // brand prefix are not a realistic decimal fraction. A grouped run keeps the
            // comma guard.
            let contiguous = end - i == digits;
            let decimal_sep = |c: u8| c == b'.' || (c == b',' && !contiguous);
            // Not the fraction of a decimal number: `<digit>.` or `<digit>,` before.
            let decimal_before = i >= 2 && decimal_sep(b[i - 1]) && b[i - 2].is_ascii_digit();
            // Not the tail of a longer hyphenated number: `<digit>-` before.
            let joined_before = i >= 2 && b[i - 1] == b'-' && b[i - 2].is_ascii_digit();
            let next_alnum = text[end..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric);
            let decimal_after = b.get(end).is_some_and(|&c| decimal_sep(c))
                && b.get(end + 1).is_some_and(u8::is_ascii_digit);
            // A number directly followed by `-<digit>` is part of something longer.
            let joined_after = hyphen_digit_at(b, end);
            let blocked = decimal_before || joined_before || next_alnum || decimal_after;
            if !blocked && !joined_after && (MIN_DIGITS..=MAX_DIGITS).contains(&digits) {
                let d: Vec<u8> = text[i..end].bytes().filter(u8::is_ascii_digit).collect();
                if luhn_valid(&d) && brand_prefix_len(&d).is_some() {
                    out.push(i..end);
                }
            }
            // Either way the whole run is consumed: no shorter prefix, no later group.
            i = end;
        }
        out
    }

    fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
        let digits: Vec<u8> = original.bytes().filter(u8::is_ascii_digit).collect();
        let Some(prefix) = brand_prefix_len(&digits) else {
            return original.to_string();
        };
        let n = digits.len();
        let mut out = digits.clone();
        let mut stream = ctx.pseudo().stream("card", &digits);
        for slot in &mut out[prefix..n - 1] {
            *slot = b'0' + stream.below(10) as u8;
        }
        if out[..n - 1] == digits[..n - 1] {
            // Astronomically unlikely, but never return the original digits.
            out[prefix] = b'0' + (out[prefix] - b'0' + 1) % 10;
        }
        out[n - 1] = luhn_check_digit(&out[..n - 1]);
        let mut it = out.into_iter();
        original
            .chars()
            .map(|c| {
                if c.is_ascii_digit() {
                    it.next().map_or(c, char::from)
                } else {
                    c
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::key::Key;
    use crate::pseudo::Pseudonymizer;
    use proptest::prelude::*;

    fn engine() -> Engine {
        let mut b = [0u8; 32];
        for (i, x) in b.iter_mut().enumerate() {
            *x = i as u8;
        }
        Engine::new(
            Pseudonymizer::new(&Key::from_bytes(b)),
            vec![Box::new(PaymentCardRule)],
        )
    }

    fn digits(s: &str) -> Vec<u8> {
        s.bytes().filter(u8::is_ascii_digit).collect()
    }

    #[test]
    fn detects_and_replaces_valid_cards() {
        let e = engine();
        for s in [
            "4111 1111 1111 1111",
            "4111-1111-1111-1111",
            "4111111111111111",
            "5555555555554444",
            "378282246310005",
            "3782 822463 10005",
            "6011111111111117",
            "30569309025904",
            "3530111333300000",
        ] {
            let text = format!("card {s} end");
            let f = e.analyze(&text);
            assert_eq!(f.len(), 1, "{s}");
            assert_eq!(f[0].original, s);
            let r = &f[0].replacement;
            assert_eq!(r.len(), s.len(), "{s}");
            assert!(luhn_valid(&digits(r)), "{s} -> {r}");
            let pl = brand_prefix_len(&digits(s)).unwrap();
            assert_eq!(digits(r)[..pl], digits(s)[..pl], "{s}");
            for (a, b) in s.chars().zip(r.chars()) {
                assert_eq!(a.is_ascii_digit(), b.is_ascii_digit());
                if !a.is_ascii_digit() {
                    assert_eq!(a, b);
                }
            }
            assert_ne!(digits(r), digits(s));
        }
    }

    const NUMBER: &str = "4111 1111 1111 1111";
    const RULE: PaymentCardRule = PaymentCardRule;
    const PREFIX: &str = "copied:\u{a0}";
    const SUFFIX: &str = "\u{a0}end";

    /// `number` with every ASCII space replaced by `space`, inside a sentence. Returns the
    /// text and the byte range of the number in it.
    fn spaced_with(number: &str, space: char) -> (String, std::ops::Range<usize>) {
        let n = number.replace(' ', &space.to_string());
        let text = format!("{PREFIX}{n}{SUFFIX}");
        (text, PREFIX.len()..PREFIX.len() + n.len())
    }

    #[test]
    fn no_break_space_is_a_separator() {
        for space in ['\u{a0}', '\u{202f}'] {
            let (text, range) = spaced_with(NUMBER, space);
            let got = RULE.detect(&text);
            assert_eq!(got, vec![range.clone()], "U+{:04X}", u32::from(space));
            assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
            let f = engine().analyze(&text);
            assert_eq!(f.len(), 1, "U+{:04X}", u32::from(space));
            assert_eq!(f[0].span, range);
        }
    }

    #[test]
    fn no_break_space_maps_like_a_space() {
        let e = engine();
        let plain = e.obfuscate(NUMBER);
        assert_ne!(plain, NUMBER);
        for space in ['\u{a0}', '\u{202f}'] {
            let n = NUMBER.replace(' ', &space.to_string());
            let out = e.obfuscate(&n);
            // The separators of the original stay.
            assert_eq!(out.matches(space).count(), n.matches(space).count());
            assert!(!out.contains(' '));
            assert_eq!(out.replace(space, " "), plain, "U+{:04X}", u32::from(space));
        }
    }

    #[test]
    fn mixed_spaces_are_not_reported() {
        let e = engine();
        for s in [
            "4111 1111\u{a0}1111 1111",
            "4111\u{a0}1111\u{a0}1111 1111",
            "4111\u{a0}1111\u{202f}1111\u{a0}1111",
            "4111\u{202f}1111-1111\u{202f}1111",
        ] {
            assert!(e.analyze(s).is_empty(), "{s:?}");
            assert!(PaymentCardRule.detect(s).is_empty(), "{s:?}");
        }
    }

    #[test]
    fn same_digits_regardless_of_separators() {
        let e = engine();
        let a = digits(&e.obfuscate("4111 1111 1111 1111"));
        let b = digits(&e.obfuscate("4111-1111-1111-1111"));
        let c = digits(&e.obfuscate("4111111111111111"));
        assert_eq!(a, b);
        assert_eq!(a, c);
    }

    #[test]
    fn rejects_non_cards() {
        let e = engine();
        for s in [
            "4111 1111 1111 1112",
            "1234567890123456",
            "4111  1111 1111 1111",
            "12.4111111111111111",
            "4111111111111111.5",
            "A4111111111111111",
            "41111111111111111111",
            "1699999999999",
            "4111 1111-1111 1111",
            "4 49 91 44 8 88 43 75 49",
            "4111 1111 1111 1111 1111",
            "1234 4111 1111 1111 1111",
            "4111111111111111-5",
            "5-4111111111111111",
            "4111-1111-1111-1111-5",
            "4111-1111-1111-1111-12",
            "4111 1111 1111 1111-5",
            "4111 1111 1111 1111-1111",
        ] {
            assert!(e.analyze(s).is_empty(), "{s}");
        }
    }

    #[test]
    fn card_followed_by_more_text() {
        let e = engine();
        let f = e.analyze("4111 1111 1111 1111 12/25.");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].original, "4111 1111 1111 1111");
        let f = e.analyze("4111111111111111.");
        assert_eq!(f.len(), 1);
    }

    #[test]
    fn contiguous_card_next_to_space_and_digit_is_detected() {
        let e = engine();
        for (text, want) in [
            ("4111111111111111 12/25", "4111111111111111"),
            ("5 4111111111111111", "4111111111111111"),
        ] {
            let f = e.analyze(text);
            assert_eq!(f.len(), 1, "{text}");
            assert_eq!(f[0].original, want);
        }
    }

    #[test]
    fn card_between_commas_is_detected() {
        let e = engine();
        for text in [
            "1001,4111111111111111,12/26",
            "4111111111111111,123",
            "7,4111111111111111",
            "amount 12.50,4111111111111111",
            "12,4111111111111111",
        ] {
            let f = e.analyze(text);
            assert_eq!(f.len(), 1, "{text}");
            assert_eq!(f[0].original, "4111111111111111", "{text}");
        }
    }

    #[test]
    fn fraction_after_a_dot_is_still_rejected() {
        assert!(engine().analyze("12.4111111111111111").is_empty());
    }

    #[test]
    fn grouped_number_after_a_comma_is_still_rejected() {
        assert!(engine().analyze("12,4111 1111 1111 1111").is_empty());
    }

    #[test]
    fn grouped_number_before_a_comma_and_digit_is_still_rejected() {
        assert!(engine().analyze("4111 1111 1111 1111,5").is_empty());
    }

    #[test]
    fn brand_table() {
        let ok = |s: &str| brand_prefix_len(s.as_bytes()).is_some();
        assert!(ok("2221000000000009"));
        assert!(!ok("2721000000000000"));
        assert!(!ok("222100000000000"));
        assert!(ok("6440000000000000"));
        assert!(ok("36000000000000"));
        assert!(!ok("37000000000000"));
        assert!(ok("6200000000000000000"));
        assert!(ok("5018000000000"));
        assert!(!ok("4111111111111111111111"));
    }

    /// (prefix, length) pairs covering every brand and the prefix ranges.
    const BRANDS: [(&str, usize); 37] = [
        ("4", 16),
        ("4", 13),
        ("4", 19),
        ("51", 16),
        ("52", 16),
        ("53", 16),
        ("54", 16),
        ("55", 16),
        ("2221", 16),
        ("2500", 16),
        ("2720", 16),
        ("34", 15),
        ("37", 15),
        ("6011", 16),
        ("644", 16),
        ("649", 17),
        ("65", 19),
        ("300", 14),
        ("305", 15),
        ("36", 16),
        ("38", 14),
        ("39", 19),
        ("3528", 16),
        ("3555", 17),
        ("3589", 19),
        ("62", 16),
        ("62", 17),
        ("62", 19),
        ("6761", 14),
        ("6762", 15),
        ("6763", 19),
        ("5018", 13),
        ("5020", 16),
        ("5038", 17),
        ("5893", 18),
        ("6304", 19),
        ("6759", 13),
    ];

    proptest! {
        #[test]
        fn replacement_is_valid_and_differs(
            idx in 0usize..37,
            seed in proptest::collection::vec(0u8..10, 19),
            sep in 0u8..3,
        ) {
            let (prefix, len) = BRANDS[idx];
            let mut d: Vec<u8> = prefix.bytes().collect();
            let mut k = 0;
            while d.len() < len - 1 {
                d.push(b'0' + seed[k]);
                k += 1;
            }
            let c = luhn_check_digit(&d);
            d.push(c);
            prop_assert!(luhn_valid(&d));
            let pl = brand_prefix_len(&d);
            prop_assert!(pl.is_some());
            let pl = pl.unwrap();
            let s = String::from_utf8(d.clone()).unwrap();
            let f = engine().analyze(&s);
            prop_assert_eq!(f.len(), 1);
            let r = digits(&f[0].replacement);
            prop_assert_eq!(r.len(), d.len());
            prop_assert!(luhn_valid(&r));
            prop_assert!(brand_prefix_len(&r).is_some());
            prop_assert_eq!(&r[..pl], &d[..pl]);
            prop_assert_ne!(&r, &d);
            // The same number in groups of four gets the same digits. A trailing group
            // of 1-2 digits is too short to join the run, so those lengths are skipped.
            if sep > 0 && len >= 16 && (len % 4 == 0 || len % 4 >= 3) {
                let j = if sep == 1 { ' ' } else { '-' };
                let mut g = String::new();
                for (n, ch) in s.chars().enumerate() {
                    if n > 0 && n % 4 == 0 {
                        g.push(j);
                    }
                    g.push(ch);
                }
                let fg = engine().analyze(&g);
                prop_assert_eq!(fg.len(), 1);
                prop_assert_eq!(digits(&fg[0].replacement), r);
            }
        }
    }
}
