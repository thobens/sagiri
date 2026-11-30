//! User-defined terms: literal, case-insensitive, whole-word.

use std::ops::Range;

use regex::{Regex, RegexBuilder};
use regex_syntax::hir::{Class, HirKind, Literal};

use crate::config::ConfigError;
use crate::key::Scheme;
use crate::rule::{Context, Kind, Rule};

/// The most characters a term may have after trimming.
const MAX_TERM_CHARS: usize = 1000;

/// Checks the terms of the config. An invalid term is an error naming `terms[index]`.
pub(crate) fn validate_terms(terms: &[String]) -> Result<(), ConfigError> {
    for (i, t) in terms.iter().enumerate() {
        let bad = |reason| ConfigError::invalid(format!("terms[{i}]"), reason);
        if t.contains(['\n', '\r']) {
            return Err(bad("term contains a line break"));
        }
        if t.trim().chars().count() < 2 {
            return Err(bad("term is shorter than two characters"));
        }
        if t.trim().chars().count() > MAX_TERM_CHARS {
            return Err(bad("term is longer than 1000 characters"));
        }
    }
    Ok(())
}

/// Replaces the user's terms.
///
/// [`Rule::detect`] is the detection of `sagiri/v1`: one search per term that never
/// returns two overlapping occurrences of the same term, and that does not try again
/// inside a match it then skips because it is not a whole word. For a key under
/// `sagiri/v2` ([`Rule::detect_for`]) every whole-word occurrence is reported, also one
/// that overlaps another occurrence of the same term; the engine then replaces their union
/// as one term. Either way detection takes time linear in the length of the text.
///
/// ```
/// use sagiri_core::key::Scheme;
/// use sagiri_core::rule::Rule;
/// use sagiri_core::rules::term::TermRule;
///
/// let rule = TermRule::new(&["ab ab".to_string()])?;
/// assert_eq!(rule.detect("ab ab ab"), vec![0..5]);
/// assert_eq!(rule.detect_for("ab ab ab", Scheme::V2), vec![0..5, 3..8]);
///
/// // The match `a a` at byte 1 follows `b` and is skipped; under `sagiri/v2` the search
/// // tries again inside it and finds the `a a` at byte 3.
/// let rule = TermRule::new(&["a a".to_string()])?;
/// assert!(rule.detect("ba a a").is_empty());
/// assert_eq!(rule.detect_for("ba a a", Scheme::V2), vec![3..6]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct TermRule {
    terms: Vec<Term>,
}

/// One configured term.
struct Term {
    /// The search of `sagiri/v1`.
    regex: Regex,
    /// The search of `sagiri/v2`, for every occurrence.
    needle: Needle,
}

/// A term as the sequence of the sets of characters that each of its characters matches,
/// searched with the Knuth-Morris-Pratt algorithm, so that every occurrence, overlapping
/// or not, is found in time linear in the length of the text.
///
/// The sets come from the same parser the `regex` crate uses, with the same case folding,
/// so a term matches at a position exactly where its regex would. Simple case folding
/// splits the characters into classes: two sets of the term are equal or disjoint, so a
/// character of the text matches at most one of them and the algorithm, which compares
/// the term with itself, stays correct.
struct Needle {
    /// The distinct sets, each as sorted, non-overlapping inclusive ranges.
    sets: Vec<Vec<(char, char)>>,
    /// For each character of the term, the index of its set in `sets`.
    chars: Vec<usize>,
    /// `fail[i]`: the length of the longest proper prefix of `chars[..=i]` that is also
    /// a suffix of it.
    fail: Vec<usize>,
}

impl Needle {
    /// The needle of the trimmed term `term`, or `None` if its pattern is not a sequence
    /// of literal characters and character classes.
    fn new(term: &str) -> Option<Needle> {
        let hir = regex_syntax::ParserBuilder::new()
            .case_insensitive(true)
            .build()
            .parse(&regex::escape(term))
            .ok()?;
        let parts = match hir.kind() {
            HirKind::Concat(parts) => parts.as_slice(),
            _ => std::slice::from_ref(&hir),
        };
        let mut sets: Vec<Vec<(char, char)>> = Vec::new();
        let mut chars = Vec::new();
        let mut add = |set: Vec<(char, char)>| {
            let i = sets.iter().position(|s| *s == set).unwrap_or_else(|| {
                sets.push(set);
                sets.len() - 1
            });
            chars.push(i);
        };
        for part in parts {
            match part.kind() {
                HirKind::Literal(Literal(bytes)) => {
                    // The parser writes a character as a literal only if case folding
                    // gives it no other character: its set is its own class, disjoint from
                    // the set of every other character.
                    for c in std::str::from_utf8(bytes).ok()?.chars() {
                        add(vec![(c, c)]);
                    }
                }
                HirKind::Class(Class::Unicode(class)) => {
                    // A character with case variants: the class of all of them.
                    add(class
                        .ranges()
                        .iter()
                        .map(|r| (r.start(), r.end()))
                        .collect());
                }
                _ => return None,
            }
        }
        if chars.is_empty() {
            return None;
        }
        let mut fail = vec![0; chars.len()];
        let mut k = 0;
        for i in 1..chars.len() {
            while k > 0 && chars[i] != chars[k] {
                k = fail[k - 1];
            }
            if chars[i] == chars[k] {
                k += 1;
            }
            fail[i] = k;
        }
        Some(Needle { sets, chars, fail })
    }

    /// True if `c` matches the character at `i` of the term.
    fn matches(&self, c: char, i: usize) -> bool {
        let set = &self.sets[self.chars[i]];
        let p = set.partition_point(|&(_, end)| end < c);
        set.get(p).is_some_and(|&(start, _)| start <= c)
    }

    /// Calls `found` with the byte range of every occurrence in `text`, by start.
    fn each(&self, text: &str, mut found: impl FnMut(Range<usize>)) {
        let m = self.chars.len();
        // The byte offsets of the last `m` characters, by character index modulo `m`.
        let mut starts = vec![0; m];
        let mut k = 0;
        for (i, (at, c)) in text.char_indices().enumerate() {
            starts[i % m] = at;
            while k > 0 && !self.matches(c, k) {
                k = self.fail[k - 1];
            }
            if self.matches(c, k) {
                k += 1;
            }
            if k == m {
                found(starts[(i + 1 - m) % m]..at + c.len_utf8());
                k = self.fail[m - 1];
            }
        }
    }
}

/// True if `range` of `text` has no letter or digit directly before or after it.
fn whole_word(text: &str, range: &Range<usize>) -> bool {
    let before = text[..range.start].chars().next_back();
    let after = text[range.end..].chars().next();
    !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
}

impl TermRule {
    /// Builds the rule from `Config::terms`.
    ///
    /// Terms are trimmed and matched literally, ignoring case, as whole words: a match
    /// must not have a letter or digit directly before or after it. The canonical form is
    /// the lowercase term, so `Zorblax` and `ZORBLAX` get the same replacement, each in its
    /// own case. A replacement has the same length and layout as the term.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Invalid`] with key `terms[index]` and no path, for a term that
    /// contains a line break, has fewer than two or more than 1000 characters after
    /// trimming, or cannot be compiled into a pattern.
    ///
    /// ```
    /// use sagiri_core::engine::Engine;
    /// use sagiri_core::rules::term::TermRule;
    /// # use sagiri_core::{key::Key, pseudo::Pseudonymizer};
    /// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
    ///
    /// let rule = TermRule::new(&["Zorblax".to_string()])?;
    /// let engine = Engine::new(Pseudonymizer::new(&key), vec![Box::new(rule)]);
    ///
    /// let lower = engine.obfuscate("zorblax");
    /// assert_ne!(lower, "zorblax");
    /// assert_eq!(lower.len(), 7);
    /// assert_eq!(engine.obfuscate("ZORBLAX"), lower.to_uppercase());
    /// // Not a whole word: kept.
    /// assert_eq!(engine.obfuscate("zorblaxes"), "zorblaxes");
    ///
    /// assert!(TermRule::new(&["x".to_string()]).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(terms: &[String]) -> Result<Self, ConfigError> {
        validate_terms(terms)?;
        let terms = terms
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let t = t.trim();
                let regex = RegexBuilder::new(&regex::escape(t))
                    .case_insensitive(true)
                    .build()
                    .ok();
                match (regex, Needle::new(t)) {
                    (Some(regex), Some(needle)) => Ok(Term { regex, needle }),
                    _ => Err(ConfigError::invalid(
                        format!("terms[{i}]"),
                        "term cannot be compiled",
                    )),
                }
            })
            .collect::<Result<_, _>>()?;
        Ok(TermRule { terms })
    }
}

impl Rule for TermRule {
    fn kind(&self) -> Kind {
        Kind::Term
    }

    fn detect(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        for term in &self.terms {
            out.extend(
                term.regex
                    .find_iter(text)
                    .map(|m| m.range())
                    .filter(|r| whole_word(text, r)),
            );
        }
        out
    }

    fn detect_for(&self, text: &str, scheme: Scheme) -> Vec<Range<usize>> {
        if scheme == Scheme::V1 {
            return self.detect(text);
        }
        let mut out = Vec::new();
        for term in &self.terms {
            term.needle.each(text, |r| {
                if whole_word(text, &r) {
                    out.push(r);
                }
            });
        }
        out
    }

    fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
        let seed = original.to_lowercase();
        ctx.pseudo().mimic("term", seed.as_bytes(), original)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::key::Key;
    use crate::pseudo::Pseudonymizer;

    fn engine(terms: &[&str]) -> Engine {
        let mut b = [0u8; 32];
        for (i, x) in b.iter_mut().enumerate() {
            *x = i as u8;
        }
        let terms: Vec<String> = terms.iter().map(|s| s.to_string()).collect();
        Engine::new(
            Pseudonymizer::new(&Key::from_bytes(b)),
            vec![Box::new(TermRule::new(&terms).unwrap())],
        )
    }

    #[test]
    fn case_variants_share_letters() {
        let e = engine(&["Acme Corp"]);
        let a = e.obfuscate("Acme Corp");
        let b = e.obfuscate("acme corp");
        let c = e.obfuscate("ACME CORP");
        assert_ne!(a, "Acme Corp");
        assert_eq!(a.to_lowercase(), b);
        assert_eq!(a.to_uppercase(), c);
        let words: Vec<&str> = a.split(' ').collect();
        assert!(words.iter().all(|w| w.len() == 4));
        assert!(
            words
                .iter()
                .all(|w| w.chars().next().unwrap().is_uppercase())
        );
    }

    #[test]
    fn whole_word_only() {
        let e = engine(&["Acme Corp"]);
        assert_eq!(e.obfuscate("AcmeCorp"), "AcmeCorp");
        assert_eq!(e.obfuscate("Acme Corporation"), "Acme Corporation");
        assert_eq!(e.obfuscate("xAcme Corp"), "xAcme Corp");
        assert_ne!(e.obfuscate("at (Acme Corp)."), "at (Acme Corp).");
    }

    #[test]
    fn longest_overlapping_term_wins() {
        let e = engine(&["Acme", "Acme Corp"]);
        assert_eq!(e.analyze("Acme Corp").len(), 1);
        assert_eq!(e.analyze("Acme Corp")[0].original, "Acme Corp");
        assert_eq!(e.analyze("Acme Corporation").len(), 1);
    }

    #[test]
    fn terms_are_validated() {
        let bad = |t: &str| TermRule::new(&["fine".to_string(), t.to_string()]).map(|_| ());
        for t in ["", " a ", "x", "a\nb"] {
            let e = bad(t).unwrap_err();
            assert!(e.to_string().contains("terms[1]"), "{t:?}: {e}");
        }
    }

    #[test]
    fn overlong_term_is_error() {
        let long = "a".repeat(1001);
        for (terms, index) in [
            (vec![long.clone()], "terms[0]"),
            (vec!["fine".to_string(), long.clone()], "terms[1]"),
        ] {
            let e = TermRule::new(&terms).map(|_| ()).unwrap_err();
            assert!(matches!(e, ConfigError::Invalid { .. }), "{e}");
            let msg = e.to_string();
            assert!(msg.contains(index), "{msg}");
            assert!(msg.contains("term is longer than 1000 characters"), "{msg}");
            assert!(!msg.contains("aaaa"), "{msg}");
        }
    }

    #[test]
    fn term_at_the_limit_is_accepted() {
        for c in ["a", "ä", "1"] {
            let term = c.repeat(1000);
            let rule = TermRule::new(std::slice::from_ref(&term)).unwrap();
            let text = format!("see {term} here");
            assert_eq!(rule.detect(&text), vec![4..4 + term.len()], "{c:?}");
        }
    }

    #[test]
    fn overlong_term_is_measured_after_trimming() {
        let term = format!("  {}  ", "a".repeat(1000));
        assert!(TermRule::new(&[term]).is_ok());
    }

    /// The search of `sagiri/v2` needs the sets that case folding gives to be equal or
    /// disjoint: every character's set is the set of each of its members.
    #[test]
    fn case_folding_splits_the_characters_into_classes() {
        use regex_syntax::hir::{ClassUnicode, ClassUnicodeRange};
        let fold = |c: char| {
            let mut class = ClassUnicode::new([ClassUnicodeRange::new(c, c)]);
            class.case_fold_simple();
            class
        };
        for c in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
            let class = fold(c);
            if class.ranges() == [ClassUnicodeRange::new(c, c)] {
                continue;
            }
            for d in class.iter().flat_map(|r| r.start()..=r.end()) {
                assert_eq!(fold(d), class, "{:x} and {:x}", c as u32, d as u32);
            }
        }
    }

    #[test]
    fn needle_follows_case_folding() {
        // The Kelvin sign folds to `k`, the long s to `s`: three bytes and two bytes.
        let rule = TermRule::new(&["kiss kiss".to_string()]).unwrap();
        let text = "\u{212a}is\u{17f} KISS kiss";
        let first = 0.."\u{212a}is\u{17f} KISS".len();
        let second = "\u{212a}is\u{17f} ".len()..text.len();
        assert_eq!(
            rule.detect_for(text, Scheme::V2),
            vec![first.clone(), second]
        );
        assert_eq!(rule.detect(text), vec![first]);
    }

    #[test]
    fn huge_term_does_not_panic() {
        assert!(TermRule::new(&["a".repeat(200_000)]).is_err());
    }

    #[test]
    fn length_reason_matches_the_limit() {
        let e = TermRule::new(&["a".repeat(MAX_TERM_CHARS + 1)])
            .map(|_| ())
            .unwrap_err();
        let reason = format!("term is longer than {MAX_TERM_CHARS} characters");
        assert!(e.to_string().contains(&reason), "{e}");
        assert!(TermRule::new(&["a".repeat(MAX_TERM_CHARS)]).is_ok());
    }
}
