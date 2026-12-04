//! Runs rules over a text, resolves overlaps and renders the output.
//!
//! [`Engine::obfuscate`] replaces everything in one call. [`Engine::analyze`] and
//! [`render`] split that into two steps, so that a caller can show the findings and
//! choose which of them to replace.

use std::cmp::Reverse;
use std::fmt;
use std::ops::Range;

use crate::config::Allowlist;
use crate::key::Scheme;
use crate::pseudo::Pseudonymizer;
use crate::rule::{Context, Kind, MAX_DEPTH, Rule};

/// One replaced value found in the input.
///
/// `Debug` shows only the span and the kind, never the original or the replacement.
#[derive(Clone)]
pub struct Finding {
    /// Byte range in the input text.
    pub span: Range<usize>,
    /// The kind of the rule that found the value.
    pub kind: Kind,
    /// The text of [`span`](Self::span) in the input.
    pub original: String,
    /// The value that replaces the original. It differs from the original and never
    /// contains a line break.
    pub replacement: String,
}

/// Output text with the position of every finding in it; see [`render`].
///
/// `Debug` shows only the spans, never the text.
#[derive(Clone)]
pub struct Rendered {
    /// The output text.
    pub text: String,
    /// One span per finding, in the order of the findings.
    pub spans: Vec<RenderedSpan>,
}

/// Where one finding ended up in [`Rendered::text`].
#[derive(Clone, Debug)]
pub struct RenderedSpan {
    /// Byte range in `Rendered::text`.
    pub range: Range<usize>,
    /// Index into the findings slice.
    pub finding: usize,
    /// False if the original was kept.
    pub replaced: bool,
}

// Debug output never includes pasted text.
impl fmt::Debug for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Finding")
            .field("span", &self.span)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Rendered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Rendered")
            .field("spans", &self.spans)
            .finish_non_exhaustive()
    }
}

/// Runs a set of rules with one pseudonymizer.
///
/// For the same key, rules and input, an engine gives the same output on every call and,
/// under the same scheme, in every future version. Every replacement is free of line
/// breaks, so the output has the same lines as the input.
///
/// When matches of several rules overlap, the match that starts first wins; of matches
/// with the same start the longest wins, and of those the one of the earlier rule. Under
/// [`Scheme::V1`] that is all.
///
/// Under [`Scheme::V2`] terms ([`Kind::Term`]) that overlap each other are first merged
/// into one term that spans them all, so that no byte of any of them stays. The rule of
/// the term that starts first replaces the merged text as one term; for
/// [`TermRule`](crate::rules::term::TermRule) the replacement derives from the merged text,
/// as if it were a term of its own. The allowlist keeps a merged term only if it keeps,
/// on its own, every term that extends it: the first, and each that starts inside it and
/// ends after it. It is not checked against the merged text. A term that lies wholly
/// inside such a term does not count and stays with it, as a term inside an allowed term
/// does. A term, merged or not, that starts inside a match of another rule and ends after
/// it then wins over that match. The part of the match before
/// the term becomes one finding of the match's kind: its letters and digits are mimicked
/// as a whole, nothing of the match is searched again. If the whole match is allowed or
/// would not be replaced (a reserved name), the part stays as it is. A term that lies
/// wholly inside a match of another rule is left to that match.
///
/// ```
/// use sagiri_core::key::Scheme;
/// use sagiri_core::rules::term::TermRule;
/// # use sagiri_core::{engine::Engine, key::Key, pseudo::Pseudonymizer, rule::Rule, rules::default_rules};
/// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
///
/// let term = TermRule::new(&["build.acme-corp.com Falcon".to_string()])?;
/// let mut rules: Vec<Box<dyn Rule>> = vec![Box::new(term)];
/// rules.extend(default_rules());
/// let engine = Engine::new(Pseudonymizer::new(&key), rules);
///
/// // The hostname `x.build.acme-corp.com` starts first, but the term wins.
/// let out = engine.obfuscate("x.build.acme-corp.com Falcon");
/// assert!(out.ends_with(&engine.obfuscate("build.acme-corp.com Falcon")));
/// assert!(!out.contains("Falcon") && !out.starts_with("x."));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct Engine {
    pseudo: Pseudonymizer,
    rules: Vec<Box<dyn Rule>>,
    allow: Allowlist,
}

struct Candidate {
    range: Range<usize>,
    rule: usize,
    /// For a term merged from terms that overlap each other: whether the allowlist keeps
    /// it, decided by its parts. `None` checks the allowlist on the text of `range`.
    allowed: Option<bool>,
}

impl Engine {
    /// An engine with `rules`, in this order of precedence, and an empty allowlist.
    ///
    /// ```
    /// use sagiri_core::engine::Engine;
    /// use sagiri_core::key::Key;
    /// use sagiri_core::pseudo::Pseudonymizer;
    /// use sagiri_core::rules::ip::Ipv4Rule;
    ///
    /// let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
    /// let engine = Engine::new(Pseudonymizer::new(&key), vec![Box::new(Ipv4Rule)]);
    ///
    /// // Only IPv4 addresses are replaced.
    /// let out = engine.obfuscate("192.0.2.10 and 2001:db8::1");
    /// assert!(!out.starts_with("192.0.2.10"));
    /// assert!(out.ends_with(" and 2001:db8::1"));
    /// ```
    pub fn new(pseudo: Pseudonymizer, rules: Vec<Box<dyn Rule>>) -> Self {
        Engine {
            pseudo,
            rules,
            allow: Allowlist::empty(),
        }
    }

    /// Keeps every value that the allowlist covers.
    ///
    /// The allowlist replaces the previous one. It applies to whole matches and, through
    /// [`Context::is_allowed`] and [`Context::nested`], to the parts that rules look at.
    ///
    /// ```
    /// use sagiri_core::config::Allowlist;
    /// # use sagiri_core::{engine::Engine, key::Key, pseudo::Pseudonymizer, rules::default_rules};
    /// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
    ///
    /// let allow = Allowlist::new(&["198.51.100.0/24".to_string()])?;
    /// let engine = Engine::new(Pseudonymizer::new(&key), default_rules()).with_allowlist(allow);
    ///
    /// assert_eq!(engine.obfuscate("198.51.100.7"), "198.51.100.7");
    /// assert_ne!(engine.obfuscate("192.0.2.10"), "192.0.2.10");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn with_allowlist(mut self, allow: Allowlist) -> Self {
        self.allow = allow;
        self
    }

    /// A context at the top level, as rules get it from [`analyze`](Self::analyze).
    ///
    /// Lets code outside a rule call shared mappings that take a context, such as
    /// [`hostname::pseudonymize`](crate::rules::hostname::pseudonymize).
    ///
    /// ```
    /// use sagiri_core::key::{Key, Scheme};
    /// use sagiri_core::rules::hostname::pseudonymize;
    /// # use sagiri_core::{engine::Engine, pseudo::Pseudonymizer, rules::default_rules};
    /// let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
    /// let engine = Engine::new(Pseudonymizer::new(&key), default_rules());
    ///
    /// let ctx = engine.context();
    /// assert_eq!(ctx.scheme(), Scheme::V2);
    /// // A golden vector of the test key under `sagiri/v2`.
    /// assert_eq!(pseudonymize("git.acme.com", &ctx), "ize.igum.com");
    /// // The same mapping the engine applies to the name standing alone.
    /// assert_eq!(engine.obfuscate("git.acme.com"), "ize.igum.com");
    /// ```
    pub fn context(&self) -> Context<'_> {
        Context {
            engine: self,
            depth: 0,
        }
    }

    pub(crate) fn pseudo(&self) -> &Pseudonymizer {
        &self.pseudo
    }

    pub(crate) fn is_allowed(&self, value: &str) -> bool {
        self.allow.matches(value)
    }

    /// True if the engine runs a rule of `kind`.
    pub(crate) fn has_rule(&self, kind: Kind) -> bool {
        self.rules.iter().any(|r| r.kind() == kind)
    }

    /// Finds all values to replace, sorted by start, without overlaps.
    ///
    /// Values that the allowlist covers and matches whose replacement would equal the
    /// original are left out. Pass the result to [`render`] to build the output.
    ///
    /// ```
    /// use sagiri_core::rule::Kind;
    /// # use sagiri_core::{engine::Engine, key::Key, pseudo::Pseudonymizer, rules::default_rules};
    /// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
    /// # let engine = Engine::new(Pseudonymizer::new(&key), default_rules());
    ///
    /// let text = "ping 192.0.2.10 from 2001:db8::1";
    /// let findings = engine.analyze(text);
    /// assert_eq!(findings.len(), 2);
    /// assert_eq!(findings[0].kind, Kind::Ipv4);
    /// assert_eq!(&text[findings[0].span.clone()], "192.0.2.10");
    /// assert_eq!(findings[1].kind, Kind::Ipv6);
    /// assert_ne!(findings[1].replacement, findings[1].original);
    /// ```
    pub fn analyze(&self, text: &str) -> Vec<Finding> {
        self.analyze_at(text, 0)
    }

    /// Replaces every finding.
    ///
    /// The same as rendering all of [`analyze`](Self::analyze) with [`render`]. Text
    /// outside the findings is copied unchanged.
    ///
    /// ```
    /// # use sagiri_core::{engine::Engine, key::Key, pseudo::Pseudonymizer, rules::default_rules};
    /// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
    /// # let engine = Engine::new(Pseudonymizer::new(&key), default_rules());
    ///
    /// let out = engine.obfuscate("deploy to 192.0.2.10\nthen 192.0.2.10 again");
    /// let lines: Vec<&str> = out.lines().collect();
    /// assert_eq!(lines.len(), 2);
    /// let fake = lines[0].strip_prefix("deploy to ").unwrap();
    /// assert_ne!(fake, "192.0.2.10");
    /// // The same original gets the same replacement everywhere.
    /// assert_eq!(lines[1], format!("then {fake} again"));
    /// ```
    pub fn obfuscate(&self, text: &str) -> String {
        self.obfuscate_at(text, 0)
    }

    pub(crate) fn obfuscate_at(&self, text: &str, depth: u8) -> String {
        let findings = self.analyze_at(text, depth);
        render(text, &findings, |_| true).text
    }

    pub(crate) fn analyze_at(&self, text: &str, depth: u8) -> Vec<Finding> {
        // Past the nesting limit only the rules that do not nest run, so that the values
        // in the fragment are replaced and the recursion ends.
        let flat = depth > MAX_DEPTH;
        let scheme = self.pseudo.scheme();
        let breaks = line_breaks(text);
        let mut candidates = Vec::new();
        for (rule, r) in self.rules.iter().enumerate() {
            if flat && r.nests() {
                continue;
            }
            for range in r.detect_for(text, scheme) {
                if valid_range(text, &breaks, &range) {
                    candidates.push(Candidate {
                        range,
                        rule,
                        allowed: None,
                    });
                }
            }
        }
        candidates.sort_by_key(order);

        // Under `sagiri/v2` overlapping terms are merged into one, and a term that starts
        // inside a value of another rule and ends after it wins over that value (see
        // `Engine`).
        let terms = if scheme >= Scheme::V2 {
            let merged = self.merge_terms(text, &candidates);
            let ranges = merged.iter().map(|t| t.range.clone()).collect();
            candidates.retain(|c| self.rules[c.rule].kind() != Kind::Term);
            candidates.extend(merged);
            candidates.sort_by_key(order);
            ranges
        } else {
            Vec::new()
        };

        let ctx = Context {
            engine: self,
            depth,
        };
        let mut findings: Vec<Finding> = Vec::new();
        let mut accepted_end = 0usize;
        for c in candidates {
            // Sorted by start, so only the latest accepted range can overlap.
            if c.range.start < accepted_end {
                continue;
            }
            let rule = &self.rules[c.rule];
            let original = &text[c.range.clone()];
            if rule.kind() != Kind::Term
                && let Some(term_start) = crossing_term(&terms, &c.range)
            {
                // The term wins. The part before it is mimicked as a whole, so that it
                // keeps no more than the whole value would have kept.
                accepted_end = term_start;
                if self.replaces(rule.as_ref(), original, &ctx)
                    && let Some(f) = self.mimic_part(text, c.range.start..term_start, rule.kind())
                {
                    findings.push(f);
                }
                continue;
            }
            accepted_end = c.range.end;
            if c.allowed.unwrap_or_else(|| self.allow.matches(original)) {
                continue;
            }
            let replacement = rule.replace(original, &ctx);
            if replacement == original || replacement.contains(['\n', '\r']) {
                continue;
            }
            findings.push(Finding {
                span: c.range,
                kind: rule.kind(),
                original: original.to_string(),
                replacement,
            });
        }
        findings
    }

    /// The terms among `candidates` (sorted by [`order`]), with every group of terms that
    /// overlap each other merged into one candidate that spans them all: sorted by start,
    /// without overlaps. A merged candidate keeps the rule of the term that starts first.
    ///
    /// A term inside another term merges into it unchanged, so without terms that overlap
    /// partially the result is the terms that win under the usual order.
    ///
    /// The parts of a merged term are the terms that extend it: the first, and each term
    /// that starts inside it and ends after it. The allowlist keeps a merged term only if
    /// it keeps every part on its own; it is not checked against the merged text, which
    /// no single term covers.
    ///
    /// A part is not checked once an earlier part of the same term is not allowed, and a
    /// part with the same text as the part checked before it, ignoring ASCII case, reuses
    /// that answer. That saves the allocation and the comparisons of
    /// [`Allowlist::matches`], but not the cost of the part's length: comparing it with the
    /// part before costs that too. A term that overlaps itself (`a a a …` with the term
    /// `a a`) has as many parts as occurrences, so for a text of n bytes and a term of m
    /// bytes this check is O(n * m). The same holds when parts differ in non-ASCII case and
    /// the allowlist keeps each spelling (`é É é …`): then every part is matched against
    /// the allowlist.
    fn merge_terms(&self, text: &str, candidates: &[Candidate]) -> Vec<Candidate> {
        let mut terms: Vec<Candidate> = Vec::new();
        // The text of the last part checked, and whether the allowlist keeps it.
        let mut last: Option<(&str, bool)> = None;
        let mut allows = |range: Range<usize>| -> bool {
            let part = &text[range];
            // The allowlist ignores ASCII case, so a part that differs only in it gets the
            // same answer.
            if let Some((prev, allowed)) = last
                && (prev == part || prev.eq_ignore_ascii_case(part))
            {
                return allowed;
            }
            let allowed = self.allow.matches(part);
            last = Some((part, allowed));
            allowed
        };
        for c in candidates {
            if self.rules[c.rule].kind() != Kind::Term {
                continue;
            }
            match terms.last_mut() {
                Some(t) if c.range.start < t.range.end => {
                    if c.range.end > t.range.end {
                        // A new part. The first part's allowance is decided only now, when
                        // the term gets a second part.
                        let first = match t.allowed {
                            Some(allowed) => allowed,
                            None => allows(t.range.clone()),
                        };
                        t.allowed = Some(first && allows(c.range.clone()));
                        t.range.end = c.range.end;
                    }
                }
                _ => terms.push(Candidate {
                    range: c.range.clone(),
                    rule: c.rule,
                    allowed: None,
                }),
            }
        }
        terms
    }

    /// True if the engine would replace `original` as a value of `rule`.
    fn replaces(&self, rule: &dyn Rule, original: &str, ctx: &Context<'_>) -> bool {
        if self.allow.matches(original) {
            return false;
        }
        let replacement = rule.replace(original, ctx);
        replacement != original && !replacement.contains(['\n', '\r'])
    }

    /// The finding that mimics `part`, the part of a value of kind `kind` before a term
    /// that cuts it, or `None` if the mimic leaves the part unchanged.
    fn mimic_part(&self, text: &str, part: Range<usize>, kind: Kind) -> Option<Finding> {
        let original = &text[part.clone()];
        let seed = original.to_lowercase();
        let replacement = self.pseudo.mimic("term-cut", seed.as_bytes(), original);
        (replacement != original).then(|| Finding {
            span: part,
            kind,
            original: original.to_string(),
            replacement,
        })
    }
}

/// The order in which candidates are resolved: by start, then the longest, then the
/// earlier rule.
fn order(c: &Candidate) -> (usize, Reverse<usize>, usize) {
    (c.range.start, Reverse(c.range.len()), c.rule)
}

/// The start of the term in `terms` (sorted, without overlaps) that starts inside
/// `range` and ends after it, if there is one.
///
/// A binary search per candidate, so resolution takes O(n log n) in the number of
/// candidates, the same order as the sort before it, not strictly linear.
fn crossing_term(terms: &[Range<usize>], range: &Range<usize>) -> Option<usize> {
    let i = terms.partition_point(|t| t.start < range.end);
    let t = terms[..i].last()?;
    (t.start > range.start && t.end > range.end).then_some(t.start)
}

/// The byte offsets of every `\n` and `\r` in `text`, in order.
fn line_breaks(text: &str) -> Vec<usize> {
    text.bytes()
        .enumerate()
        .filter(|&(_, b)| b == b'\n' || b == b'\r')
        .map(|(i, _)| i)
        .collect()
}

/// True if `r` is a non-empty range of `text` on character boundaries without a line
/// break. `breaks` holds the line breaks of `text` (see [`line_breaks`]), so the check
/// costs O(log n), not the length of the range: the ranges of a term that overlaps itself
/// add up to far more than the length of the text.
fn valid_range(text: &str, breaks: &[usize], r: &Range<usize>) -> bool {
    r.start < r.end
        && r.end <= text.len()
        && text.is_char_boundary(r.start)
        && text.is_char_boundary(r.end)
        && breaks
            .get(breaks.partition_point(|&b| b < r.start))
            .is_none_or(|&b| b >= r.end)
}

/// Builds the output text. Findings for which `include` is false keep their original.
///
/// `findings` must come from [`Engine::analyze`] on this same `text`, unmodified. The
/// spans of the result tell where each finding is in the output and whether it was
/// replaced.
///
/// # Panics
///
/// Findings that are unsorted, overlapping or out of range for `text` make this function
/// panic.
///
/// ```
/// use sagiri_core::engine::render;
/// use sagiri_core::rule::Kind;
/// # use sagiri_core::{engine::Engine, key::Key, pseudo::Pseudonymizer, rules::default_rules};
/// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
/// # let engine = Engine::new(Pseudonymizer::new(&key), default_rules());
///
/// let text = "card 4111 1111 1111 1111 from 192.0.2.10";
/// let findings = engine.analyze(text);
/// assert_eq!(findings.len(), 2);
///
/// // Replace the address, keep the card number.
/// let out = render(text, &findings, |f| f.kind == Kind::Ipv4);
/// assert!(out.text.starts_with("card 4111 1111 1111 1111 from "));
///
/// let [card, ip] = &out.spans[..] else { panic!("two spans") };
/// assert!(!card.replaced);
/// assert_eq!(&out.text[card.range.clone()], findings[card.finding].original);
/// assert!(ip.replaced);
/// assert_eq!(&out.text[ip.range.clone()], findings[ip.finding].replacement);
/// ```
pub fn render(text: &str, findings: &[Finding], include: impl Fn(&Finding) -> bool) -> Rendered {
    let mut out = String::with_capacity(text.len());
    let mut spans = Vec::with_capacity(findings.len());
    let mut pos = 0usize;
    for (i, f) in findings.iter().enumerate() {
        out.push_str(&text[pos..f.span.start]);
        let replaced = include(f);
        let start = out.len();
        out.push_str(if replaced {
            &f.replacement
        } else {
            &f.original
        });
        spans.push(RenderedSpan {
            range: start..out.len(),
            finding: i,
            replaced,
        });
        pos = f.span.end;
    }
    out.push_str(&text[pos..]);
    Rendered { text: out, spans }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::Key;
    use proptest::prelude::*;

    /// Matches every occurrence of a literal; replaces with a fixed string.
    struct Lit {
        kind: Kind,
        needle: &'static str,
        with: &'static str,
    }

    impl Rule for Lit {
        fn kind(&self) -> Kind {
            self.kind
        }
        fn detect(&self, text: &str) -> Vec<Range<usize>> {
            text.match_indices(self.needle)
                .map(|(i, m)| i..i + m.len())
                .collect()
        }
        fn replace(&self, _: &str, _: &Context<'_>) -> String {
            self.with.to_string()
        }
    }

    /// Returns fixed ranges, whatever the text.
    struct Fixed(Kind, Vec<Range<usize>>, &'static str);

    impl Rule for Fixed {
        fn kind(&self) -> Kind {
            self.0
        }
        fn detect(&self, _: &str) -> Vec<Range<usize>> {
            self.1.clone()
        }
        fn replace(&self, _: &str, _: &Context<'_>) -> String {
            self.2.to_string()
        }
    }

    fn lit(kind: Kind, needle: &'static str, with: &'static str) -> Box<dyn Rule> {
        Box::new(Lit { kind, needle, with })
    }

    fn engine(rules: Vec<Box<dyn Rule>>) -> Engine {
        let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
        Engine::new(Pseudonymizer::new(&key), rules)
    }

    fn engine_v2(rules: Vec<Box<dyn Rule>>) -> Engine {
        let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
        Engine::new(Pseudonymizer::new(&key), rules)
    }

    /// Matches every maximal run of ASCII lowercase letters and dots; replaces it with
    /// its upper case.
    struct Run;

    impl Rule for Run {
        fn kind(&self) -> Kind {
            Kind::Hostname
        }
        fn detect(&self, text: &str) -> Vec<Range<usize>> {
            let mut out = Vec::new();
            let mut start = None;
            for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
                match (c.is_ascii_lowercase() || c == '.', start) {
                    (true, None) => start = Some(i),
                    (false, Some(s)) => {
                        out.push(s..i);
                        start = None;
                    }
                    _ => {}
                }
            }
            out
        }
        fn replace(&self, original: &str, _: &Context<'_>) -> String {
            original.to_uppercase()
        }
    }

    #[test]
    fn crossing_term_wins_under_v2() {
        let rules = || vec![lit(Kind::Term, "cdef", "L"), lit(Kind::Url, "abcd", "E")];
        // Under v1 the match that starts first still wins.
        assert_eq!(engine(rules()).obfuscate("abcdef"), "Eef");
        let e = engine_v2(rules());
        let rest = e.pseudo().mimic("term-cut", b"ab", "ab");
        assert_ne!(rest, "ab");
        assert_eq!(e.obfuscate("abcdef"), format!("{rest}L"));
        let f = e.analyze("abcdef");
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].span.clone(), f[0].kind), (0..2, Kind::Url));
        assert_eq!((f[1].span.clone(), f[1].kind), (2..6, Kind::Term));
    }

    #[test]
    fn part_before_the_term_is_not_searched_again() {
        let e = engine_v2(vec![lit(Kind::Term, "c d", "T"), Box::new(Run)]);
        // `ab.c` crosses the term. The rule would find `ab.` in the part before it, but
        // the part is mimicked as a whole.
        let part = e.pseudo().mimic("term-cut", b"ab.", "ab.");
        assert_eq!(e.obfuscate("ab.c d e"), format!("{part}T E"));
        let f = e.analyze("ab.c d e");
        assert_eq!((f[0].span.clone(), f[0].kind), (0..3, Kind::Hostname));
        // Without the term in the way nothing changes.
        assert_eq!(e.obfuscate("ab.c e"), "AB.C E");
    }

    #[test]
    fn values_inside_the_cut_part_are_not_found() {
        // `ab` lies in the part of `xab` before the term: it is mimicked with the part.
        let e = engine_v2(vec![
            lit(Kind::Term, "bc", "T"),
            lit(Kind::Url, "xab", "U"),
            lit(Kind::Email, "a", "M"),
        ]);
        let part = e.pseudo().mimic("term-cut", b"xa", "xa");
        assert_eq!(e.obfuscate("xabc"), format!("{part}T"));
    }

    #[test]
    fn cut_value_that_would_stay_keeps_its_part() {
        // A match whose replacement equals the original is not mimicked when cut.
        let e = engine_v2(vec![
            lit(Kind::Term, "cdef", "L"),
            lit(Kind::Url, "abcd", "abcd"),
        ]);
        assert_eq!(e.obfuscate("abcdef"), "abL");
        // An allowed match neither.
        let allow = Allowlist::new(&["xabcd.com".to_string()]).unwrap();
        let e = engine_v2(vec![
            lit(Kind::Term, "cd.com z", "T"),
            lit(Kind::Hostname, "xabcd.com", "H"),
        ])
        .with_allowlist(allow);
        assert_eq!(e.obfuscate("xabcd.com z"), "xabT");
    }

    #[test]
    fn contained_term_is_left_to_the_outer_match() {
        let e = engine_v2(vec![
            lit(Kind::Term, "bar", "I"),
            lit(Kind::Url, "foobarbaz", "O"),
        ]);
        assert_eq!(e.obfuscate("xfoobarbazx"), "xOx");
    }

    #[test]
    fn several_values_cut_by_one_term() {
        // Two matches of different rules cross the same term; their parts overlap.
        let e = engine_v2(vec![
            lit(Kind::Term, "de", "T"),
            lit(Kind::Url, "abcd", "U"),
            lit(Kind::Email, "bcd", "M"),
        ]);
        let f = e.analyze("abcde");
        let spans: Vec<_> = f.iter().map(|f| (f.span.clone(), f.kind)).collect();
        assert_eq!(spans, [(0..3, Kind::Url), (3..5, Kind::Term)]);
        assert_eq!(
            f[0].replacement,
            e.pseudo().mimic("term-cut", b"abc", "abc")
        );
    }

    #[test]
    fn no_rules_returns_input() {
        let e = engine(vec![]);
        assert_eq!(e.obfuscate(""), "");
        assert_eq!(e.obfuscate("hello\nworld"), "hello\nworld");
    }

    #[test]
    fn rules_matching_nothing_return_input() {
        let e = engine(vec![lit(Kind::Term, "zzz", "X")]);
        assert_eq!(e.obfuscate(""), "");
        assert_eq!(e.obfuscate("abc"), "abc");
    }

    #[test]
    fn overlap_identical_ranges_earlier_rule_wins() {
        let e = engine(vec![
            lit(Kind::Term, "foo", "A"),
            lit(Kind::Url, "foo", "B"),
        ]);
        let f = e.analyze("foo");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].replacement, "A");
        assert_eq!(f[0].kind, Kind::Term);
    }

    #[test]
    fn overlap_inner_range_outer_wins() {
        // The inner rule comes first in rule order, yet the longer match wins.
        let e = engine(vec![
            lit(Kind::Term, "bar", "I"),
            lit(Kind::Url, "foobarbaz", "O"),
        ]);
        assert_eq!(e.obfuscate("xfoobarbazx"), "xOx");
        // Same start, longer wins too.
        let e = engine(vec![
            lit(Kind::Term, "foo", "I"),
            lit(Kind::Url, "foobar", "O"),
        ]);
        assert_eq!(e.obfuscate("foobar"), "O");
    }

    #[test]
    fn overlap_partial_earlier_start_wins() {
        let e = engine(vec![
            lit(Kind::Term, "cdef", "L"),
            lit(Kind::Url, "abcd", "E"),
        ]);
        assert_eq!(e.obfuscate("abcdef"), "Eef");
    }

    #[test]
    fn adjacent_ranges_both_kept() {
        let e = engine(vec![lit(Kind::Term, "ab", "1"), lit(Kind::Url, "cd", "2")]);
        let f = e.analyze("abcd");
        assert_eq!(f.len(), 2);
        assert_eq!(e.obfuscate("abcd"), "12");
    }

    #[test]
    fn invalid_ranges_are_ignored() {
        let text = "a\u{e9}b\nc";
        // \u{e9} occupies bytes 1..3; the newline is byte 4.
        #[allow(clippy::reversed_empty_ranges)]
        let bad = vec![2..2, 3..2, 0..99, 2..3, 1..2, 0..text.len(), 4..6, 5..99];
        let e = engine(vec![Box::new(Fixed(Kind::Term, bad, "X"))]);
        assert!(e.analyze(text).is_empty());
        assert_eq!(e.obfuscate(text), text);
    }

    #[test]
    fn debug_does_not_expose_text() {
        let e = engine(vec![lit(Kind::Term, "secret", "other")]);
        let findings = e.analyze("a secret b");
        let r = render("a secret b", &findings, |_| true);
        let shown = format!("{findings:?} {r:?}");
        assert!(!shown.contains("secret") && !shown.contains("other"));
    }

    #[test]
    fn noop_replacement_is_not_a_finding() {
        let e = engine(vec![lit(Kind::Term, "foo", "foo")]);
        assert!(e.analyze("foo foo").is_empty());
    }

    #[test]
    fn replacement_with_newline_is_not_applied() {
        for bad in ["a\nb", "a\rb"] {
            let e = engine(vec![lit(Kind::Term, "foo", bad)]);
            assert!(e.analyze("foo").is_empty());
            assert_eq!(e.obfuscate("x foo"), "x foo");
        }
    }

    #[test]
    fn rendered_spans_match_findings() {
        let e = engine(vec![lit(Kind::Term, "foo", "quux!")]);
        let text = "a foo b foo\u{e9} foo";
        let findings = e.analyze(text);
        assert_eq!(findings.len(), 3);
        for pred in [
            (|_: &Finding| true) as fn(&Finding) -> bool,
            |f| f.span.start != 2,
            |_| false,
        ] {
            let r = render(text, &findings, pred);
            assert_eq!(r.spans.len(), findings.len());
            for (i, s) in r.spans.iter().enumerate() {
                assert_eq!(s.finding, i);
                let f = &findings[s.finding];
                assert_eq!(s.replaced, pred(f));
                let want = if s.replaced {
                    &f.replacement
                } else {
                    &f.original
                };
                assert_eq!(&r.text[s.range.clone()], want);
            }
        }
    }

    #[test]
    fn render_include_none_returns_input() {
        let e = engine(vec![lit(Kind::Term, "foo", "quux!")]);
        let text = "foo\nbar foo";
        let findings = e.analyze(text);
        assert_eq!(render(text, &findings, |_| false).text, text);
    }

    /// Matches `[foo]` and replaces the part between the brackets via `nested`.
    struct Outer;

    impl Rule for Outer {
        fn kind(&self) -> Kind {
            Kind::Url
        }
        fn detect(&self, text: &str) -> Vec<Range<usize>> {
            text.match_indices("[foo]")
                .map(|(i, m)| i..i + m.len())
                .collect()
        }
        fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
            format!("<{}>", ctx.nested(&original[1..original.len() - 1]))
        }
        fn nests(&self) -> bool {
            true
        }
    }

    #[test]
    fn nested_uses_inner_rule() {
        let e = engine(vec![Box::new(Outer), lit(Kind::Term, "foo", "BAR")]);
        assert_eq!(e.obfuscate("x [foo] y"), "x <BAR> y");
    }

    struct Whole;

    impl Rule for Whole {
        fn kind(&self) -> Kind {
            Kind::Term
        }
        fn detect(&self, text: &str) -> Vec<Range<usize>> {
            text.match_indices("foo")
                .map(|(i, m)| i..i + m.len())
                .collect()
        }
        fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
            format!("{}!", ctx.nested(original))
        }
        fn nests(&self) -> bool {
            true
        }
    }

    #[test]
    fn nested_on_whole_match_terminates() {
        let e = engine(vec![Box::new(Whole)]);
        // The contexts at depths 0 to 8 each append one "!". The `nested` call made
        // from depth 8 runs only the rules that do not nest. None is left, which ends
        // the recursion.
        assert_eq!(e.obfuscate("foo"), format!("foo{}", "!".repeat(9)));
    }

    /// Like `Whole`, but keeps the default of `Rule::nests`.
    struct WholeUndeclared;

    impl Rule for WholeUndeclared {
        fn kind(&self) -> Kind {
            Kind::Term
        }
        fn detect(&self, text: &str) -> Vec<Range<usize>> {
            text.match_indices("foo")
                .map(|(i, m)| i..i + m.len())
                .collect()
        }
        fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
            format!("{}!", ctx.nested(original))
        }
    }

    #[test]
    fn undeclared_nesting_terminates_past_the_limit() {
        let e = engine(vec![Box::new(WholeUndeclared)]);
        // The contexts at depths 0 to 8 each append one "!". The rule does not report
        // nesting, so it runs once more at depth 9 and appends a tenth. Its `nested`
        // call from there gets the fragment back unchanged.
        assert_eq!(e.obfuscate("foo"), format!("foo{}", "!".repeat(10)));
    }

    #[test]
    fn values_at_the_nesting_limit_are_replaced() {
        let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
        let e = Engine::new(Pseudonymizer::new(&key), crate::rules::default_rules());
        let url = "http://deploy:hunter2@build.acme-corp.com/p/10.20.30.40\
                   ?token=abc123#jane.doe@acme-corp.com";
        let text = format!("{}{url}", "http://a.test/".repeat(9));
        let out = e.obfuscate(&text);
        for original in [
            "build.acme-corp.com",
            "10.20.30.40",
            "jane.doe@acme-corp.com",
        ] {
            assert!(!out.contains(original), "{original} is in the output");
        }
    }

    proptest! {
        #[test]
        fn term_priority_changes_only_crossed_values(text in "[abx.]{0,30}") {
            let rules = || -> Vec<Box<dyn Rule>> {
                vec![
                    lit(Kind::Term, "ab", "T"),
                    lit(Kind::Url, "xa", "U"),
                    lit(Kind::Hostname, "b.x", "H"),
                ]
            };
            let v1 = engine(rules());
            let v2 = engine_v2(rules());
            let terms: Vec<usize> = text.match_indices("ab").map(|(i, _)| i).collect();
            // `xa` is the only value a term can start inside of and end after.
            let crossed = terms.iter().any(|&t| t > 0 && text[t - 1..].starts_with("xa"));
            if !crossed {
                prop_assert_eq!(v1.obfuscate(&text), v2.obfuscate(&text));
            }
            // Under v2 every term is replaced, whatever starts before it.
            let findings = v2.analyze(&text);
            for t in terms {
                prop_assert!(
                    findings.iter().any(|f| f.kind == Kind::Term && f.span == (t..t + 2)),
                    "term at {}", t
                );
            }
            let r = render(&text, &findings, |_| true);
            prop_assert_eq!(r.text, v2.obfuscate(&text));
        }

        #[test]
        fn overlapping_terms_are_merged_under_v2(text in "[abcx.]{0,30}") {
            let rules = || -> Vec<Box<dyn Rule>> {
                vec![
                    lit(Kind::Term, "ab", "T"),
                    lit(Kind::Term, "bc", "U"),
                    lit(Kind::Term, "cb", "V"),
                    lit(Kind::Term, "abcx", "W"),
                    lit(Kind::Url, "xa", "X"),
                ]
            };
            let v1 = engine(rules());
            let v2 = engine_v2(rules());
            let mut terms: Vec<Range<usize>> = Vec::new();
            for needle in ["ab", "bc", "cb", "abcx"] {
                terms.extend(text.match_indices(needle).map(|(i, m)| i..i + m.len()));
            }
            let partial = terms.iter().any(|a| {
                terms.iter().any(|b| a.start < b.start && b.start < a.end && a.end < b.end)
            });
            let crossed = terms.iter().any(|t| t.start > 0 && text[t.start - 1..].starts_with("xa"));
            if !partial && !crossed {
                prop_assert_eq!(v1.obfuscate(&text), v2.obfuscate(&text));
            }
            // Under v2 every byte of every term lies in one term finding.
            let findings = v2.analyze(&text);
            for t in &terms {
                prop_assert!(
                    findings.iter().any(|f| f.kind == Kind::Term
                        && f.span.start <= t.start && t.end <= f.span.end),
                    "term at {:?}", t
                );
            }
            // A term finding covers only bytes of terms, and its ends are those of terms.
            for f in findings.iter().filter(|f| f.kind == Kind::Term) {
                prop_assert!(terms.iter().any(|t| t.start == f.span.start));
                prop_assert!(terms.iter().any(|t| t.end == f.span.end));
                for i in f.span.clone() {
                    prop_assert!(terms.iter().any(|t| t.contains(&i)));
                }
            }
            let r = render(&text, &findings, |_| true);
            prop_assert_eq!(r.text, v2.obfuscate(&text));
        }

        #[test]
        fn output_without_findings_equals_input_without_matches(
            text in "(\\PC|\n|\r|a|b\u{e9}){0,60}"
        ) {
            let e = engine(vec![lit(Kind::Term, "a", "ZZ"), lit(Kind::Url, "b\u{e9}", "Y")]);
            let findings = e.analyze(&text);
            let r = render(&text, &findings, |_| true);
            prop_assert_eq!(&r.text, &e.obfuscate(&text));

            // The needles cannot overlap, so removing them in turn is independent
            // of the engine.
            let kept_in = text.replace("b\u{e9}", "").replace('a', "");

            let mut kept_out = String::new();
            let mut pos = 0;
            for s in &r.spans {
                kept_out.push_str(&r.text[pos..s.range.start]);
                pos = s.range.end;
            }
            kept_out.push_str(&r.text[pos..]);

            prop_assert_eq!(kept_in, kept_out);
            prop_assert_eq!(text.lines().count(), r.text.lines().count());
            prop_assert_eq!(text.matches('\n').count(), r.text.matches('\n').count());
            prop_assert_eq!(text.matches('\r').count(), r.text.matches('\r').count());
        }
    }
}
