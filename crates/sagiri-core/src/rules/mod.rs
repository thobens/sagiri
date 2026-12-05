//! The default rule set. Rules are listed in `Kind` order.
//!
//! Each submodule holds one rule. Some also export the mapping behind the rule, so that
//! other code can replace a value of that kind the same way the rule does.

use crate::rule::Rule;

pub mod card;
pub mod email;
pub mod hostname;
pub mod iban;
pub mod ident;
pub mod ip;
pub mod phone;
pub mod term;
pub mod url;

/// The spaces that may stand between the groups of a number: ASCII space, U+00A0
/// (no-break space) and U+202F (narrow no-break space).
const GROUP_SPACES: [char; 3] = [' ', '\u{a0}', '\u{202f}'];

/// True if `c` is a group space.
pub(crate) fn is_group_space(c: char) -> bool {
    GROUP_SPACES.contains(&c)
}

/// Byte length of a group space at byte offset `at` of `text`, or 0 if there is none
/// (also if `at` is not on a character boundary). The length keeps a caller that walks
/// bytes on character boundaries.
pub(crate) fn group_space_len(text: &str, at: usize) -> usize {
    text.get(at..)
        .and_then(|rest| rest.chars().next())
        .filter(|&c| is_group_space(c))
        .map_or(0, char::len_utf8)
}

/// Shared by the tests of the rules that take a group space between the groups of a
/// number.
#[cfg(test)]
pub(crate) mod test_support {
    /// The group spaces other than the ASCII space.
    pub(crate) fn no_break_spaces() -> impl Iterator<Item = char> {
        super::GROUP_SPACES.into_iter().filter(|&c| c != ' ')
    }

    const PREFIX: &str = "copied:\u{a0}";
    const SUFFIX: &str = "\u{a0}end";

    /// `number` with every ASCII space replaced by `space`, inside a sentence that has
    /// no-break spaces around it. Returns the text and the byte range of the number in it.
    pub(crate) fn spaced_with(number: &str, space: char) -> (String, std::ops::Range<usize>) {
        let n = number.replace(' ', &space.to_string());
        let text = format!("{PREFIX}{n}{SUFFIX}");
        (text, PREFIX.len()..PREFIX.len() + n.len())
    }

    /// For each no-break space between the groups of `number` (written with ASCII
    /// spaces), `rule` reports one range that covers the whole number, on character
    /// boundaries, and `engine` makes one finding of it.
    pub(crate) fn assert_no_break_space_is_a_separator(
        rule: &dyn crate::rule::Rule,
        engine: &crate::engine::Engine,
        number: &str,
    ) {
        for space in no_break_spaces() {
            let (text, range) = spaced_with(number, space);
            let at = format!("U+{:04X}", u32::from(space));
            assert_eq!(rule.detect(&text), vec![range.clone()], "{at}");
            assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
            let f = engine.analyze(&text);
            assert_eq!(f.len(), 1, "{at}");
            assert_eq!(f[0].span, range, "{at}");
        }
    }

    /// For each no-break space, `number` written with it maps to the replacement of
    /// `number` written with ASCII spaces, and keeps its own separators.
    pub(crate) fn assert_no_break_space_maps_like_a_space(
        engine: &crate::engine::Engine,
        number: &str,
    ) {
        let plain = engine.obfuscate(number);
        assert_ne!(plain, number);
        for space in no_break_spaces() {
            let n = number.replace(' ', &space.to_string());
            let out = engine.obfuscate(&n);
            let at = format!("U+{:04X}", u32::from(space));
            assert_eq!(out.matches(space).count(), n.matches(space).count(), "{at}");
            assert!(!out.contains(' '), "{at}");
            assert_eq!(out.replace(space, " "), plain, "{at}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{no_break_spaces, spaced_with};
    use super::*;
    use crate::engine::Engine;
    use crate::key::Key;
    use crate::pseudo::Pseudonymizer;
    use crate::rule::Kind;

    #[test]
    fn no_break_space_numbers_found_by_the_default_rules() {
        let engine = Engine::new(
            Pseudonymizer::new(&Key::from_bytes(std::array::from_fn(|i| i as u8))),
            default_rules(),
        );
        for (number, kind) in [
            ("+41 79 123 45 67", Kind::Phone),
            ("4111 1111 1111 1111", Kind::PaymentCard),
            ("DE89 3704 0044 0532 0130 00", Kind::Iban),
        ] {
            let plain = engine.obfuscate(number);
            for space in no_break_spaces() {
                let (text, range) = spaced_with(number, space);
                let f = engine.analyze(&text);
                assert_eq!(f.len(), 1, "{kind:?} U+{:04X}", u32::from(space));
                assert_eq!(f[0].kind, kind);
                assert_eq!(f[0].span, range);
                // Same replacement as with ASCII spaces, separators as written.
                let (expected, _) = spaced_with(&plain, space);
                assert_eq!(engine.obfuscate(&text), expected);
            }
        }
    }
}

/// All built-in rules, in `Kind` order: url, email, ipv4, ipv6, hostname,
/// `payment_card`, iban, phone, identifier (with the formats that are on by default, see
/// [`ident::IdentifierRule::default`]). The term rule is not included: it needs the user's terms
/// and is built with [`term::TermRule::new`].
///
/// ```
/// use sagiri_core::engine::Engine;
/// use sagiri_core::rule::Kind;
/// use sagiri_core::rules::{default_rules, term::TermRule};
/// # use sagiri_core::{key::Key, pseudo::Pseudonymizer};
/// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
///
/// let kinds: Vec<Kind> = default_rules().iter().map(|r| r.kind()).collect();
/// assert_eq!(kinds, Kind::ALL[1..]);
///
/// // With the user's terms, the term rule goes first, at its place in `Kind` order.
/// let mut rules = default_rules();
/// rules.insert(0, Box::new(TermRule::new(&["Zorblax".to_string()])?));
/// let engine = Engine::new(Pseudonymizer::new(&key), rules);
/// assert!(!engine.obfuscate("Zorblax on 192.0.2.10").contains("Zorblax"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn default_rules() -> Vec<Box<dyn Rule>> {
    vec![
        Box::new(url::UrlRule),
        Box::new(email::EmailRule),
        Box::new(ip::Ipv4Rule),
        Box::new(ip::Ipv6Rule),
        Box::new(hostname::HostnameRule),
        Box::new(card::PaymentCardRule),
        Box::new(iban::IbanRule),
        Box::new(phone::PhoneRule),
        Box::new(ident::IdentifierRule::default()),
    ]
}
