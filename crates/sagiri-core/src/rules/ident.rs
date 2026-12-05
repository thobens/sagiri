//! Identifier rule: national identifiers, each described by an [`IdFormat`].
//!
//! A format lists the positions of the value, the separators that may stand between its
//! groups, the positions that hold check characters, the checksum over them and the
//! constraints on its fields. One rule, [`IdentifierRule`], runs a list of formats: a new
//! format is a new description in [`BUILTIN`], not a new rule.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::config::ConfigError;
use crate::pseudo::DetStream;
use crate::rule::{Context, Kind, Rule};

/// One position of the canonical form of an identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pos {
    /// An ASCII digit.
    Digit,
    /// An ASCII letter, in either case in the text.
    Letter,
    /// An ASCII letter or digit.
    Alnum,
    /// This ASCII letter or digit, kept in the replacement. A letter matches in either
    /// case.
    Lit(char),
}

/// A separator that may stand between the groups of an identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sep {
    /// A group space: ASCII space, U+00A0 (no-break space) or U+202F (narrow no-break
    /// space). Each counts as a separator of its own, so one value uses one of them
    /// throughout.
    Space,
    /// `-`.
    Hyphen,
    /// `.`.
    Dot,
    /// `/`.
    Slash,
}

impl Sep {
    /// The characters this separator stands for.
    fn chars(self) -> &'static [char] {
        match self {
            Sep::Space => &super::GROUP_SPACES,
            Sep::Hyphen => &['-'],
            Sep::Dot => &['.'],
            Sep::Slash => &['/'],
        }
    }
}

/// How the groups of an identifier may be joined. A value uses one separator character
/// between all its groups, or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Separators {
    /// The separators that may stand between the groups.
    pub between: &'static [Sep],
    /// Whether the groups may also stand without a separator (the contiguous form).
    pub contiguous: bool,
}

/// The checksum over the canonical form of an identifier.
///
/// The check characters stand at the positions of [`IdFormat::check`]; the checksum is
/// computed over the other positions, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Checksum {
    /// No checksum; [`IdFormat::check`] is empty.
    None,
    /// The GS1 (EAN-13) mod 10 check digit: digits weighted 3 and 1 alternately from the
    /// right, the check digit makes the sum a multiple of 10. One check position.
    Gs1Mod10,
}

impl Checksum {
    /// The check characters for `payload`, the canonical form without its check
    /// positions. `None` if the payload does not fit the checksum.
    fn compute(self, payload: &[u8]) -> Option<Vec<u8>> {
        match self {
            Checksum::None => Some(Vec::new()),
            Checksum::Gs1Mod10 => {
                if !payload.iter().all(u8::is_ascii_digit) {
                    return None;
                }
                let sum: u32 = payload
                    .iter()
                    .rev()
                    .enumerate()
                    .map(|(i, &b)| u32::from(b - b'0') * if i % 2 == 0 { 3 } else { 1 })
                    .sum();
                Some(vec![b'0' + ((10 - sum % 10) % 10) as u8])
            }
        }
    }

    /// The number of check characters [`compute`](Self::compute) returns.
    #[cfg(test)]
    fn len(self) -> usize {
        match self {
            Checksum::None => 0,
            Checksum::Gs1Mod10 => 1,
        }
    }
}

/// A condition on a field of the canonical form, a range of its positions. A value that
/// breaks one is not detected, and a replacement never breaks one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Constraint {
    /// The field is not `value` (upper case for letters).
    NotEqual {
        /// The positions of the field.
        at: Range<usize>,
        /// The forbidden value, as many characters as the field has positions.
        value: &'static str,
    },
    /// The field, all digits, read as a decimal number is not in `min..=max`.
    NotIn {
        /// The positions of the field.
        at: Range<usize>,
        /// The smallest forbidden number.
        min: u64,
        /// The largest forbidden number.
        max: u64,
    },
}

impl Constraint {
    /// The positions of the field.
    fn at(&self) -> &Range<usize> {
        match self {
            Constraint::NotEqual { at, .. } | Constraint::NotIn { at, .. } => at,
        }
    }

    /// True if `field`, the characters of the field in canonical form, keeps the
    /// constraint.
    fn holds(&self, field: &[u8]) -> bool {
        match self {
            Constraint::NotEqual { value, .. } => field != value.as_bytes(),
            Constraint::NotIn { min, max, .. } => match decimal(field) {
                Some(n) => !(*min..=*max).contains(&n),
                None => true,
            },
        }
    }
}

/// `field` read as a decimal number, if it is all digits and fits.
fn decimal(field: &[u8]) -> Option<u64> {
    field.iter().try_fold(0u64, |acc, &b| {
        b.is_ascii_digit()
            .then_some(())
            .and_then(|()| acc.checked_mul(10))
            .and_then(|acc| acc.checked_add(u64::from(b - b'0')))
    })
}

/// When the contiguous form of an identifier, without separators, is detected. A
/// separated form is always detected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bare {
    /// Wherever it stands.
    Always,
    /// Only when one of these words ends at most 16 characters before the value. A word
    /// counts as a whole word, in any case.
    AfterKeyword(&'static [&'static str]),
}

/// Characters between the end of a keyword and the start of a contiguous value.
const KEYWORD_DISTANCE: usize = 16;

/// The description of one identifier format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdFormat {
    /// Stable machine name, the name in `[identifiers] enabled`. It is part of the domain
    /// of the replacement (`id/<id>`) and never changes once shipped.
    pub id: &'static str,
    /// The canonical value as a sequence of groups of positions.
    pub groups: &'static [&'static [Pos]],
    /// The separators between the groups.
    pub separators: Separators,
    /// The checksum over the canonical form.
    pub checksum: Checksum,
    /// The positions of the canonical form that hold the check characters, as many as the
    /// checksum computes.
    pub check: &'static [usize],
    /// Conditions on fields of the canonical form. Two constraints are on the same field
    /// or on fields without a common position, and only on positions that are neither
    /// literal nor check positions.
    pub constraints: &'static [Constraint],
    /// When the contiguous form is detected.
    pub bare: Bare,
}

const D: Pos = Pos::Digit;

/// The Swiss AHV number (AHV-Nr., numéro AVS): `756`, then 10 digits, the last of them a
/// GS1 check digit, in groups of 3, 4, 4 and 2 (`756.1234.5678.97`). Groups are joined by
/// `.` or a group space, or stand together. On by default.
pub const CH_AHV: IdFormat = IdFormat {
    id: "ch_ahv",
    groups: &[
        &[Pos::Lit('7'), Pos::Lit('5'), Pos::Lit('6')],
        &[D, D, D, D],
        &[D, D, D, D],
        &[D, D],
    ],
    separators: Separators {
        between: &[Sep::Dot, Sep::Space],
        contiguous: true,
    },
    checksum: Checksum::Gs1Mod10,
    check: &[12],
    constraints: &[],
    bare: Bare::Always,
};

/// The US social security number: 9 digits in groups of 3, 2 and 4 (`219-09-9999`),
/// joined by `-` or a group space. The area (first group) is not `000`, `666` or `9xx`,
/// the group not `00`, the serial not `0000`. There is no check digit, so the contiguous
/// form is detected only after a keyword such as `SSN`. Off by default: any `ddd-dd-dddd`
/// with valid fields matches, which also covers some order and reference numbers.
pub const US_SSN: IdFormat = IdFormat {
    id: "us_ssn",
    groups: &[&[D, D, D], &[D, D], &[D, D, D, D]],
    separators: Separators {
        between: &[Sep::Hyphen, Sep::Space],
        contiguous: true,
    },
    checksum: Checksum::None,
    check: &[],
    constraints: &[
        Constraint::NotEqual {
            at: 0..3,
            value: "000",
        },
        Constraint::NotEqual {
            at: 0..3,
            value: "666",
        },
        Constraint::NotIn {
            at: 0..3,
            min: 900,
            max: 999,
        },
        Constraint::NotEqual {
            at: 3..5,
            value: "00",
        },
        Constraint::NotEqual {
            at: 5..9,
            value: "0000",
        },
    ],
    bare: Bare::AfterKeyword(&[
        "SSN",
        "SSNs",
        "social security",
        "social security number",
        "social security no",
    ]),
};

/// Every built-in format, in the order the rule tries them.
pub const BUILTIN: &[IdFormat] = &[CH_AHV, US_SSN];

/// The ids of the built-in formats that run unless the config names others.
const DEFAULT_IDS: &[&str] = &["ch_ahv"];

/// How a value joins its groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    Contiguous,
    Sep(char),
}

/// A format ready to run: its positions flattened and one regex per separator style.
struct Compiled {
    format: &'static IdFormat,
    positions: Vec<Pos>,
    /// Canonical positions that are drawn: neither literal nor check positions.
    drawn: Vec<usize>,
    styles: Vec<(Style, Regex)>,
    /// The distinct fields of the constraints, in order of first appearance.
    fields: Vec<Range<usize>>,
}

fn pos_pattern(p: Pos) -> String {
    match p {
        Pos::Digit => "[0-9]".to_string(),
        Pos::Letter => "[A-Za-z]".to_string(),
        Pos::Alnum => "[0-9A-Za-z]".to_string(),
        Pos::Lit(c) if c.is_ascii_alphabetic() => {
            format!("[{}{}]", c.to_ascii_uppercase(), c.to_ascii_lowercase())
        }
        Pos::Lit(c) => regex::escape(&c.to_string()),
    }
}

impl Compiled {
    fn new(format: &'static IdFormat) -> Self {
        let positions: Vec<Pos> = format
            .groups
            .iter()
            .flat_map(|g| g.iter().copied())
            .collect();
        let drawn = (0..positions.len())
            .filter(|i| !matches!(positions[*i], Pos::Lit(_)) && !format.check.contains(i))
            .collect();
        let groups: Vec<String> = format
            .groups
            .iter()
            .map(|g| g.iter().map(|&p| pos_pattern(p)).collect())
            .collect();
        let mut styles = Vec::new();
        let build = |sep: &str| Regex::new(&groups.join(sep)).expect("identifier regex");
        if format.groups.len() > 1 {
            for sep in format.separators.between {
                for &c in sep.chars() {
                    styles.push((Style::Sep(c), build(&regex::escape(&c.to_string()))));
                }
            }
        }
        if format.separators.contiguous || format.groups.len() <= 1 {
            styles.push((Style::Contiguous, build("")));
        }
        let mut fields: Vec<Range<usize>> = Vec::new();
        for c in format.constraints {
            if !fields.contains(c.at()) {
                fields.push(c.at().clone());
            }
        }
        Compiled {
            format,
            positions,
            drawn,
            styles,
            fields,
        }
    }

    /// True if `canon` has the literals, keeps the constraints and passes the checksum.
    fn valid(&self, canon: &[u8]) -> bool {
        canon.len() == self.positions.len()
            && self.positions.iter().zip(canon).all(|(p, &c)| match p {
                Pos::Lit(l) => l.to_ascii_uppercase() as u32 == u32::from(c),
                _ => true,
            })
            && self.constraints_hold(canon)
            && self.checksum_holds(canon)
    }

    fn constraints_hold(&self, canon: &[u8]) -> bool {
        self.format
            .constraints
            .iter()
            .all(|c| c.holds(&canon[c.at().clone()]))
    }

    /// The canonical form without its check positions.
    fn payload(&self, canon: &[u8]) -> Vec<u8> {
        canon
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.format.check.contains(i))
            .map(|(_, &c)| c)
            .collect()
    }

    fn checksum_holds(&self, canon: &[u8]) -> bool {
        self.format
            .checksum
            .compute(&self.payload(canon))
            .is_some_and(|check| {
                check.len() == self.format.check.len()
                    && self
                        .format
                        .check
                        .iter()
                        .zip(&check)
                        .all(|(&i, &c)| canon[i] == c)
            })
    }

    /// Sets the check positions of `out` from the other positions.
    fn set_check(&self, out: &mut [u8]) {
        if let Some(check) = self.format.checksum.compute(&self.payload(out)) {
            for (&i, c) in self.format.check.iter().zip(check) {
                out[i] = c;
            }
        }
    }

    /// The match of `style` in `text` at `m` if it is a value of this format standing on
    /// its own.
    fn accepts(&self, text: &str, m: Range<usize>, style: Style) -> bool {
        let b = text.as_bytes();
        let (s, e) = (m.start, m.end);
        let joins = |c: u8| c == b'.' || c == b'-';
        let alnum_before = text[..s]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        let alnum_after = text[e..].chars().next().is_some_and(char::is_alphanumeric);
        // Not part of a decimal number or of a longer dotted or hyphenated number.
        let joined_before = s >= 2 && joins(b[s - 1]) && b[s - 2].is_ascii_digit();
        let joined_after =
            b.get(e).is_some_and(|&c| joins(c)) && b.get(e + 1).is_some_and(u8::is_ascii_digit);
        if alnum_before || alnum_after || joined_before || joined_after {
            return false;
        }
        if !self.valid(&canonical(&text[m], style)) {
            return false;
        }
        match (style, self.format.bare) {
            (Style::Contiguous, Bare::AfterKeyword(words)) => keyword_before(text, s, words),
            _ => true,
        }
    }

    /// The ranges of the values of this format in `text`.
    fn detect(&self, text: &str, out: &mut Vec<Range<usize>>) {
        for (style, re) in &self.styles {
            let mut at = 0;
            while at <= text.len() {
                let Some(m) = re.find_at(text, at) else {
                    break;
                };
                if self.accepts(text, m.range(), *style) {
                    out.push(m.range());
                    at = m.end();
                } else {
                    // Try again from the next character: a value may start inside a
                    // match that is not one. Each pattern has a fixed length, so this
                    // stays linear in the length of the text.
                    at = m.start() + text[m.start()..].chars().next().map_or(1, char::len_utf8);
                }
            }
        }
    }

    /// The style of `original` if it is a whole value of this format.
    fn style_of(&self, original: &str) -> Option<Style> {
        self.styles.iter().find_map(|(style, re)| {
            re.find(original)
                .is_some_and(|m| m.range() == (0..original.len()))
                .then_some(*style)
                .filter(|&s| self.valid(&canonical(original, s)))
        })
    }

    /// One draw of every drawn position from `stream`, left to right.
    fn draw(&self, out: &mut [u8], stream: &mut DetStream) {
        for &i in &self.drawn {
            out[i] = match self.positions[i] {
                Pos::Digit => b'0' + stream.below(10) as u8,
                Pos::Letter => b'A' + stream.below(26) as u8,
                Pos::Alnum => alnum(stream.below(36) as u8),
                Pos::Lit(_) => out[i],
            };
        }
    }

    /// The smallest value of `field` that keeps every constraint on it and is not
    /// `exclude`. `None` if there is none.
    fn smallest_allowed(&self, field: &Range<usize>, exclude: Option<&[u8]>) -> Option<Vec<u8>> {
        let classes = &self.positions[field.clone()];
        let total = classes
            .iter()
            .try_fold(1u128, |acc, p| acc.checked_mul(radix(*p)));
        let constraints: Vec<&Constraint> = self
            .format
            .constraints
            .iter()
            .filter(|c| c.at() == field)
            .collect();
        let mut n: u128 = 0;
        // Each step passes one constraint, or `exclude`, for good: values only grow.
        for _ in 0..constraints.len() + 2 {
            if total.is_some_and(|t| n >= t) {
                return None;
            }
            let v = decode(n, classes);
            let broken = constraints.iter().find(|c| !c.holds(&v));
            match broken {
                None if exclude != Some(&v[..]) => return Some(v),
                // Every position of a `NotIn` field is a digit, so `n` is the number.
                Some(Constraint::NotIn { max, .. }) => n = u128::from(*max).max(n) + 1,
                _ => n += 1,
            }
        }
        None
    }

    /// The replacement of `canon` in canonical form.
    fn replace_canonical(&self, canon: &[u8], stream: &mut DetStream) -> Vec<u8> {
        let mut out = canon.to_vec();
        let mut ok = false;
        for _ in 0..MAX_DRAWS {
            self.draw(&mut out, stream);
            if self.constraints_hold(&out) {
                ok = true;
                break;
            }
        }
        if !ok {
            for field in &self.fields {
                let holds = self
                    .format
                    .constraints
                    .iter()
                    .filter(|c| c.at() == field)
                    .all(|c| c.holds(&out[field.clone()]));
                if !holds && let Some(v) = self.smallest_allowed(field, None) {
                    out[field.clone()].copy_from_slice(&v);
                }
            }
        }
        if self.drawn.iter().all(|&i| out[i] == canon[i]) {
            self.make_different(&mut out);
        }
        self.set_check(&mut out);
        out
    }

    /// Changes `out`, equal to the original in every drawn position, so that it differs
    /// and still keeps every constraint. As the card rule does, the first drawn position
    /// that can change moves to the next character of its class.
    fn make_different(&self, out: &mut [u8]) {
        for &i in &self.drawn {
            let was = out[i];
            out[i] = next_in_class(self.positions[i], was);
            if self.constraints_hold(out) {
                return;
            }
            out[i] = was;
        }
        // Every drawn position is in a field that allows only its next character to be
        // broken: take another allowed value of a field.
        for field in &self.fields {
            let current = out[field.clone()].to_vec();
            if let Some(v) = self.smallest_allowed(field, Some(&current)) {
                out[field.clone()].copy_from_slice(&v);
                return;
            }
        }
    }
}

/// Draws before the replacement falls back to the smallest allowed value of each broken
/// field.
const MAX_DRAWS: usize = 32;

fn radix(p: Pos) -> u128 {
    match p {
        Pos::Digit => 10,
        Pos::Letter => 26,
        Pos::Alnum => 36,
        Pos::Lit(_) => 1,
    }
}

fn alnum(n: u8) -> u8 {
    if n < 10 { b'0' + n } else { b'A' + n - 10 }
}

/// The `n`-th value of positions of `classes`, counting in the order of each class
/// (digits, then letters), the first position the most significant.
fn decode(mut n: u128, classes: &[Pos]) -> Vec<u8> {
    let mut out = vec![0u8; classes.len()];
    for (slot, &p) in out.iter_mut().zip(classes).rev() {
        let r = radix(p);
        let d = (n % r) as u8;
        n /= r;
        *slot = match p {
            Pos::Digit => b'0' + d,
            Pos::Letter => b'A' + d,
            Pos::Alnum => alnum(d),
            Pos::Lit(c) => c.to_ascii_uppercase() as u8,
        };
    }
    out
}

/// The character after `c` in the class of `p`, wrapping around.
fn next_in_class(p: Pos, c: u8) -> u8 {
    match p {
        Pos::Digit => b'0' + (c - b'0' + 1) % 10,
        Pos::Letter => b'A' + (c - b'A' + 1) % 26,
        Pos::Alnum => {
            let n = if c.is_ascii_digit() {
                c - b'0'
            } else {
                c - b'A' + 10
            };
            alnum((n + 1) % 36)
        }
        Pos::Lit(_) => c,
    }
}

/// The canonical form: the characters of `s` without the separators of `style`, in
/// upper case.
fn canonical(s: &str, style: Style) -> Vec<u8> {
    s.chars()
        .filter(|&c| style != Style::Sep(c))
        .collect::<String>()
        .to_ascii_uppercase()
        .into_bytes()
}

/// True if one of `words` ends at most [`KEYWORD_DISTANCE`] characters before byte
/// offset `start` of `text`, as a whole word and in any case.
fn keyword_before(text: &str, start: usize, words: &[&str]) -> bool {
    let longest = words.iter().map(|w| w.chars().count()).max().unwrap_or(0);
    let from = text[..start]
        .char_indices()
        .rev()
        .nth(KEYWORD_DISTANCE + longest - 1)
        .map_or(0, |(i, _)| i);
    let b = text.as_bytes();
    text[from..start].char_indices().any(|(i, _)| {
        let p = from + i;
        words.iter().any(|w| {
            let end = p + w.len();
            end <= start
                && b[p..end].eq_ignore_ascii_case(w.as_bytes())
                && !text[..p]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric)
                && !text[end..]
                    .chars()
                    .next()
                    .is_some_and(char::is_alphanumeric)
                && text[end..start].chars().count() <= KEYWORD_DISTANCE
        })
    })
}

static COMPILED: LazyLock<Vec<Compiled>> =
    LazyLock::new(|| BUILTIN.iter().map(Compiled::new).collect());

/// Detects and replaces national identifiers of a list of [`IdFormat`]s.
///
/// A value matches the groups of a format, joined by one of its separators throughout or,
/// where the format allows it, by none. It stands between characters that are not
/// letters or digits, and is not part of a decimal number or of a longer dotted or
/// hyphenated number (`<digit>.` or `<digit>-` before it, `.<digit>` or `-<digit>` after
/// it). Its literals, constraints and checksum hold. A contiguous value of a format with
/// [`Bare::AfterKeyword`] is detected only after one of the keywords.
///
/// The replacement keeps the literal positions, draws every other position by its class
/// from a stream seeded with the canonical form (the value in upper case without
/// separators) under the domain `id/<format id>`, and recomputes the check characters. A
/// draw that breaks a constraint is replaced by the next; after 32 draws each broken
/// field is set to its smallest allowed value. The replacement never equals the original.
/// Separators and letter case stay as written, so a value gets the same replacement
/// whichever separators it is written with.
///
/// ```
/// use sagiri_core::engine::Engine;
/// use sagiri_core::rule::Kind;
/// use sagiri_core::rules::ident::IdentifierRule;
/// # use sagiri_core::{key::Key, pseudo::Pseudonymizer};
/// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
///
/// // The formats that are on by default: the Swiss AHV number.
/// let rule = IdentifierRule::default();
/// let engine = Engine::new(Pseudonymizer::new(&key), vec![Box::new(rule)]);
/// let found = engine.analyze("AHV 756.1234.5678.97, SSN 078-05-1120");
/// assert_eq!(found.len(), 1);
/// assert_eq!(found[0].kind, Kind::Identifier);
/// assert!(found[0].replacement.starts_with("756."));
/// // The same number without separators gets the same digits.
/// let contiguous = engine.obfuscate("7561234567897");
/// assert_eq!(contiguous, found[0].replacement.replace('.', ""));
/// ```
pub struct IdentifierRule {
    formats: Vec<&'static Compiled>,
}

impl IdentifierRule {
    /// A rule with the built-in formats named by `ids`, in the order of [`BUILTIN`]. An
    /// empty list gives a rule that finds nothing; an id named twice counts once.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Invalid`] with key `identifiers.enabled[index]` and no path, for an
    /// id that names no built-in format. The message does not repeat the id.
    ///
    /// ```
    /// use sagiri_core::config::ConfigError;
    /// use sagiri_core::engine::Engine;
    /// use sagiri_core::rules::ident::IdentifierRule;
    /// # use sagiri_core::{key::Key, pseudo::Pseudonymizer};
    /// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
    ///
    /// let rule = IdentifierRule::new(&["us_ssn".to_string()])?;
    /// let engine = Engine::new(Pseudonymizer::new(&key), vec![Box::new(rule)]);
    /// assert_ne!(engine.obfuscate("078-05-1120"), "078-05-1120");
    /// // Without a separator, an SSN counts only after a keyword.
    /// assert_eq!(engine.obfuscate("078051120"), "078051120");
    /// assert_ne!(engine.obfuscate("SSN: 078051120"), "SSN: 078051120");
    /// // The AHV number is not among the formats named.
    /// assert_eq!(engine.obfuscate("756.1234.5678.97"), "756.1234.5678.97");
    ///
    /// let err = IdentifierRule::new(&["us_ssn".to_string(), "xx_unknown".to_string()])
    ///     .map(|_| ())
    ///     .unwrap_err();
    /// let key = "identifiers.enabled[1]";
    /// assert!(matches!(err, ConfigError::Invalid { key: ref k, .. } if k == key));
    /// assert!(!err.to_string().contains("xx_unknown"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(ids: &[String]) -> Result<Self, ConfigError> {
        for (i, id) in ids.iter().enumerate() {
            if !BUILTIN.iter().any(|f| f.id == id) {
                return Err(ConfigError::invalid(
                    format!("identifiers.enabled[{i}]"),
                    "unknown identifier format",
                ));
            }
        }
        Ok(IdentifierRule {
            formats: COMPILED
                .iter()
                .filter(|c| ids.iter().any(|id| id == c.format.id))
                .collect(),
        })
    }
}

impl Default for IdentifierRule {
    /// The built-in formats that are on by default: `ch_ahv`. `us_ssn` is off, since
    /// without a checksum it also matches some order and reference numbers.
    fn default() -> Self {
        IdentifierRule {
            formats: COMPILED
                .iter()
                .filter(|c| DEFAULT_IDS.contains(&c.format.id))
                .collect(),
        }
    }
}

impl Rule for IdentifierRule {
    fn kind(&self) -> Kind {
        Kind::Identifier
    }

    fn detect(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        for c in &self.formats {
            c.detect(text, &mut out);
        }
        // Two formats that match the same range report it once.
        out.sort_by_key(|r| (r.start, r.end));
        out.dedup();
        out
    }

    fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
        // The first format in the order of the rule (that of `BUILTIN`) whose groups,
        // literals, constraints and checksum accept `original` decides the domain,
        // whichever format detected the value and whether a keyword stood before it.
        // Where two formats accept the same value, that order chooses its replacement,
        // so the order of `BUILTIN` is part of the compatibility contract.
        let Some((c, style)) = self
            .formats
            .iter()
            .find_map(|c| c.style_of(original).map(|s| (c, s)))
        else {
            return original.to_string();
        };
        let canon = canonical(original, style);
        let domain = format!("id/{}", c.format.id);
        let mut stream = ctx.pseudo().stream(&domain, &canon);
        let out = c.replace_canonical(&canon, &mut stream);
        restore(original, style, &out)
    }
}

/// `out`, a value in canonical form, with the separators and the letter case of
/// `original`. A letter where `original` has a digit is in lower case if every letter of
/// `original` is.
fn restore(original: &str, style: Style, out: &[u8]) -> String {
    let has_lower = original.bytes().any(|b| b.is_ascii_lowercase());
    let has_upper = original.bytes().any(|b| b.is_ascii_uppercase());
    let lower_default = has_lower && !has_upper;
    let mut it = out.iter().map(|&b| char::from(b));
    original
        .chars()
        .map(|c| {
            if style == Style::Sep(c) {
                return c;
            }
            let Some(o) = it.next() else {
                return c;
            };
            let lower = c.is_ascii_lowercase() || (c.is_ascii_digit() && lower_default);
            if lower { o.to_ascii_lowercase() } else { o }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::key::Key;
    use crate::pseudo::Pseudonymizer;
    use crate::rules::test_support;
    use proptest::prelude::*;

    fn pseudo() -> Pseudonymizer {
        Pseudonymizer::new(&Key::from_bytes(std::array::from_fn(|i| i as u8)))
    }

    fn engine_with(ids: &[&str]) -> Engine {
        let ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
        Engine::new(pseudo(), vec![Box::new(IdentifierRule::new(&ids).unwrap())])
    }

    fn ahv() -> Engine {
        Engine::new(pseudo(), vec![Box::new(IdentifierRule::default())])
    }

    fn ssn() -> Engine {
        engine_with(&["us_ssn"])
    }

    fn compiled(id: &str) -> &'static Compiled {
        COMPILED.iter().find(|c| c.format.id == id).unwrap()
    }

    fn digits(s: &str) -> String {
        s.chars().filter(char::is_ascii_digit).collect()
    }

    fn ean13_valid(d: &str) -> bool {
        let b = d.as_bytes();
        b.len() == 13 && Checksum::Gs1Mod10.compute(&b[..12]).as_deref() == Some(&b[12..])
    }

    fn ssn_fields_valid(d: &str) -> bool {
        let area: u32 = d[0..3].parse().unwrap();
        area != 0 && area != 666 && area < 900 && &d[3..5] != "00" && &d[5..9] != "0000"
    }

    fn shape(s: &str) -> String {
        s.chars()
            .map(|c| if c.is_ascii_digit() { '9' } else { c })
            .collect()
    }

    #[test]
    fn builtin_formats_are_well_formed() {
        for f in BUILTIN {
            let c = Compiled::new(f);
            assert_eq!(f.check.len(), f.checksum.len(), "{}", f.id);
            assert!(f.check.iter().all(|&i| i < c.positions.len()), "{}", f.id);
            for k in f.constraints {
                let at = k.at();
                assert!(at.end <= c.positions.len() && at.start < at.end, "{}", f.id);
                assert!(at.clone().all(|i| c.drawn.contains(&i)), "{}", f.id);
                if let Constraint::NotIn { .. } = k {
                    assert!(c.positions[at.clone()].iter().all(|p| *p == Pos::Digit));
                }
                if let Constraint::NotEqual { value, .. } = k {
                    assert_eq!(value.len(), at.len(), "{}", f.id);
                }
                for other in &c.fields {
                    assert!(
                        other == at || other.end <= at.start || at.end <= other.start,
                        "{}",
                        f.id
                    );
                }
            }
            for p in &c.positions {
                if let Pos::Lit(l) = p {
                    assert!(l.is_ascii_alphanumeric(), "{}", f.id);
                }
            }
        }
        let ids: Vec<&str> = BUILTIN.iter().map(|f| f.id).collect();
        assert!(DEFAULT_IDS.iter().all(|d| ids.contains(d)));
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
    }

    #[test]
    fn ahv_detected_and_replaced() {
        let e = ahv();
        for s in [
            "756.1234.5678.97",
            "756 1234 5678 97",
            "756\u{a0}1234\u{a0}5678\u{a0}97",
            "756\u{202f}1234\u{202f}5678\u{202f}97",
            "7561234567897",
        ] {
            let text = format!("AHV-Nr. {s}.");
            let f = e.analyze(&text);
            assert_eq!(f.len(), 1, "{s:?}");
            assert_eq!(f[0].kind, Kind::Identifier);
            assert_eq!(f[0].original, s);
            let r = &f[0].replacement;
            assert!(r.starts_with("756"), "{r}");
            assert_eq!(r.chars().count(), s.chars().count());
            assert_eq!(shape(r), shape(s), "{s:?}");
            assert!(ean13_valid(&digits(r)), "{r}");
            assert_ne!(digits(r), digits(s));
        }
    }

    #[test]
    fn ahv_spellings_get_the_same_digits() {
        let e = ahv();
        let dotted = digits(&e.obfuscate("756.1234.5678.97"));
        assert_eq!(digits(&e.obfuscate("756 1234 5678 97")), dotted);
        assert_eq!(digits(&e.obfuscate("7561234567897")), dotted);
        assert_eq!(
            digits(&e.obfuscate("756\u{a0}1234\u{a0}5678\u{a0}97")),
            dotted
        );
    }

    #[test]
    fn ahv_not_detected() {
        let e = ahv();
        for s in [
            "756.1234.5678.98",
            "757.1234.5678.97",
            "756.1234.5678.97.1",
            "1.756.1234.5678.97",
            "A756.1234.5678.97",
            "756.1234-5678.97",
            "756.1234.5678.97A",
            "756 1234\u{a0}5678 97",
            "17561234567897",
            "75612345678971",
            "756.1234.5678.97-1",
            "1-756.1234.5678.97",
        ] {
            assert!(e.analyze(s).is_empty(), "{s:?}");
        }
    }

    #[test]
    fn no_break_space_is_a_separator() {
        test_support::assert_no_break_space_is_a_separator(
            &IdentifierRule::default(),
            &ahv(),
            "756 1234 5678 97",
        );
        test_support::assert_no_break_space_maps_like_a_space(&ahv(), "756 1234 5678 97");
    }

    #[test]
    fn ssn_off_by_default() {
        let e = ahv();
        for s in ["078-05-1120", "SSN: 219099999", "219 09 9999"] {
            assert!(e.analyze(s).is_empty(), "{s}");
        }
    }

    #[test]
    fn ssn_detected_when_enabled() {
        let e = ssn();
        for (text, value) in [
            ("078-05-1120", "078-05-1120"),
            ("219 09 9999", "219 09 9999"),
            ("SSN: 219099999", "219099999"),
            ("ssns 219099999", "219099999"),
            ("Social Security No. 219099999", "219099999"),
            ("social security number (on file) 219099999", "219099999"),
        ] {
            let f = e.analyze(text);
            assert_eq!(f.len(), 1, "{text}");
            assert_eq!(f[0].original, value, "{text}");
            let r = &f[0].replacement;
            assert_eq!(shape(r), shape(value), "{text}");
            assert!(ssn_fields_valid(&digits(r)), "{r}");
            assert_ne!(digits(r), digits(value));
        }
    }

    #[test]
    fn ssn_not_detected() {
        let e = ssn();
        for s in [
            "000-12-3456",
            "666-12-3456",
            "912-34-5678",
            "123-00-4567",
            "123-45-0000",
            "219099999",
            "2024-01-1234",
            "12-219-09-9999",
            "219-09 9999",
            "SSN 1219099999",
            "SSNx 219099999",
            "the SSN is somewhere far before 219099999",
            "219-09-9999-1",
            "219-09-9999.5",
        ] {
            assert!(e.analyze(s).is_empty(), "{s}");
        }
    }

    #[test]
    fn keyword_distance_is_16_characters() {
        let e = ssn();
        let at = |gap: usize| format!("SSN{}219099999", " ".repeat(gap));
        assert_eq!(e.analyze(&at(16)).len(), 1);
        assert!(e.analyze(&at(17)).is_empty());
        // Counted in characters, not bytes.
        let wide = format!("SSN{}219099999", "\u{a0}".repeat(16));
        assert_eq!(e.analyze(&wide).len(), 1);
    }

    #[test]
    fn ssn_spellings_get_the_same_digits() {
        let e = ssn();
        let a = digits(&e.obfuscate("219-09-9999"));
        assert_eq!(digits(&e.obfuscate("219 09 9999")), a);
        assert_eq!(digits(&e.obfuscate("SSN 219099999")), a);
    }

    #[test]
    fn two_formats_report_a_range_once() {
        // Two formats of the same shape with different ids both match every value.
        static FIRST: IdFormat = IdFormat {
            id: "test_first",
            ..NARROW
        };
        static SECOND: IdFormat = IdFormat {
            id: "test_second",
            ..NARROW
        };
        let first = Compiled::new(&FIRST);
        let second = Compiled::new(&SECOND);
        let text = "a 5000-50 b";
        let (mut a, mut b) = (Vec::new(), Vec::new());
        first.detect(text, &mut a);
        second.detect(text, &mut b);
        assert_eq!(a, vec![2..9]);
        assert_eq!(b, a);
        let rule = IdentifierRule {
            formats: vec![Box::leak(Box::new(first)), Box::leak(Box::new(second))],
        };
        assert_eq!(rule.detect(text), vec![2..9]);
        let e = Engine::new(pseudo(), vec![Box::new(rule)]);
        let found = e.analyze(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].original, "5000-50");
    }

    #[test]
    fn formats_are_taken_once_in_builtin_order() {
        let rule = IdentifierRule::new(&["ch_ahv".to_string(), "ch_ahv".to_string()]).unwrap();
        assert_eq!(rule.formats.len(), 1);
        let rule = IdentifierRule::new(&["us_ssn".to_string(), "ch_ahv".to_string()]).unwrap();
        assert_eq!(rule.formats.len(), 2);
        assert_eq!(rule.formats[0].format.id, "ch_ahv");
        assert_eq!(
            rule.detect("756.1234.5678.97 and 219-09-9999"),
            vec![0..16, 21..32]
        );
    }

    #[test]
    fn unknown_id_names_its_position_only() {
        let err = IdentifierRule::new(&["ch_ahv".to_string(), "xx_unknown".to_string()])
            .map(|_| ())
            .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("identifiers.enabled[1]"), "{msg}");
        assert!(!msg.contains("xx_unknown"), "{msg}");
        assert!(
            IdentifierRule::new(&[])
                .unwrap()
                .detect("756.1234.5678.97")
                .is_empty()
        );
    }

    /// Only `5000` is allowed in the first field, `50` and `99` in the second.
    const NARROW: IdFormat = IdFormat {
        id: "test_narrow",
        groups: &[&[D, D, D, D], &[D, D]],
        separators: Separators {
            between: &[Sep::Hyphen],
            contiguous: false,
        },
        checksum: Checksum::None,
        check: &[],
        constraints: &[
            Constraint::NotIn {
                at: 0..4,
                min: 0,
                max: 4999,
            },
            Constraint::NotIn {
                at: 0..4,
                min: 5001,
                max: 9999,
            },
            Constraint::NotIn {
                at: 4..6,
                min: 0,
                max: 49,
            },
            Constraint::NotIn {
                at: 4..6,
                min: 51,
                max: 98,
            },
        ],
        bare: Bare::Always,
    };

    #[test]
    fn constraint_fallback_is_valid() {
        static FORMAT: IdFormat = NARROW;
        let c = Compiled::new(&FORMAT);
        assert_eq!(
            c.smallest_allowed(&(0..4), None).as_deref(),
            Some(&b"5000"[..])
        );
        assert_eq!(
            c.smallest_allowed(&(4..6), None).as_deref(),
            Some(&b"50"[..])
        );
        assert_eq!(c.smallest_allowed(&(0..4), Some(b"5000")), None);
        assert_eq!(
            c.smallest_allowed(&(4..6), Some(b"50")).as_deref(),
            Some(&b"99"[..])
        );
        let p = pseudo();
        for original in [&b"500050"[..], b"500099"] {
            let mut stream = p.stream("id/test_narrow", original);
            let out = c.replace_canonical(original, &mut stream);
            assert!(c.valid(&out), "{out:?}");
            assert_ne!(out, original);
        }
        // Through the rule as a whole.
        let rule = IdentifierRule {
            formats: vec![Box::leak(Box::new(c))],
        };
        let e = Engine::new(pseudo(), vec![Box::new(rule)]);
        for s in ["5000-50", "5000-99"] {
            let out = e.obfuscate(s);
            assert_ne!(out, s);
            assert!(out == "5000-50" || out == "5000-99", "{out}");
        }
        assert!(e.analyze("5001-50").is_empty());
    }

    #[test]
    fn fallback_after_32_draws_sets_the_smallest_allowed_value() {
        // A stream whose draws all break the constraints: the field gets its smallest
        // allowed value, the other fields keep the last draw.
        static FORMAT: IdFormat = NARROW;
        let c = Compiled::new(&FORMAT);
        let p = pseudo();
        let original = b"500050";
        let mut stream = p.stream("id/test_narrow", original);
        let mut out = original.to_vec();
        for _ in 0..MAX_DRAWS {
            c.draw(&mut out, &mut stream);
        }
        assert!(!c.constraints_hold(&out), "a draw happened to be valid");
        let mut stream = p.stream("id/test_narrow", original);
        let got = c.replace_canonical(original, &mut stream);
        assert_eq!(&got[..4], b"5000");
        assert!(c.valid(&got));
    }

    #[test]
    fn identity_bumps_the_first_drawn_position() {
        let c = compiled("us_ssn");
        let mut out = b"078051120".to_vec();
        c.make_different(&mut out);
        assert_eq!(out, b"178051120");
        // `0` to `1` would break nothing here, but `899` to `999` breaks the area.
        let mut out = b"899051120".to_vec();
        c.make_different(&mut out);
        assert_eq!(out, b"809051120");
        let ahv = compiled("ch_ahv");
        let mut out = b"7561234567897".to_vec();
        ahv.make_different(&mut out);
        assert_eq!(&out[..4], b"7562");
    }

    #[test]
    fn letters_keep_their_case() {
        assert_eq!(restore("ab1-2c", Style::Sep('-'), b"XY9Z7"), "xy9-z7");
        assert_eq!(restore("ab12", Style::Contiguous, b"XYZ9"), "xyz9");
        assert_eq!(restore("aB12", Style::Contiguous, b"XYZ9"), "xYZ9");
    }

    fn ahv_from(seed: &[u8]) -> String {
        let mut d: Vec<u8> = b"756".to_vec();
        d.extend(seed.iter().map(|&x| b'0' + x));
        let check = Checksum::Gs1Mod10.compute(&d).unwrap();
        d.extend(check);
        String::from_utf8(d).unwrap()
    }

    fn group(d: &str, sizes: &[usize], sep: &str) -> String {
        let mut out = Vec::new();
        let mut at = 0;
        for &n in sizes {
            out.push(&d[at..at + n]);
            at += n;
        }
        out.join(sep)
    }

    proptest! {
        #[test]
        fn random_ahv_replacement_is_valid(
            seed in proptest::collection::vec(0u8..10, 9),
            sep in 0usize..5,
        ) {
            let d = ahv_from(&seed);
            let s = match sep {
                0 => d.clone(),
                1 => group(&d, &[3, 4, 4, 2], "."),
                2 => group(&d, &[3, 4, 4, 2], " "),
                3 => group(&d, &[3, 4, 4, 2], "\u{a0}"),
                _ => group(&d, &[3, 4, 4, 2], "\u{202f}"),
            };
            let f = ahv().analyze(&s);
            prop_assert_eq!(f.len(), 1);
            let r = &f[0].replacement;
            prop_assert_eq!(shape(r), shape(&s));
            prop_assert!(digits(r).starts_with("756"));
            prop_assert!(ean13_valid(&digits(r)));
            prop_assert_ne!(digits(r), d);
            // The replacement is a value of the format itself.
            prop_assert_eq!(IdentifierRule::default().detect(r), vec![0..r.len()]);
        }

        #[test]
        fn random_ssn_replacement_is_valid(
            area in 1u32..900,
            grp in 1u32..100,
            serial in 1u32..10000,
            sep in 0usize..3,
        ) {
            prop_assume!(area != 666);
            let d = format!("{area:03}{grp:02}{serial:04}");
            let s = match sep {
                0 => format!("SSN {d}"),
                1 => group(&d, &[3, 2, 4], "-"),
                _ => group(&d, &[3, 2, 4], " "),
            };
            let e = ssn();
            let f = e.analyze(&s);
            prop_assert_eq!(f.len(), 1);
            let r = &f[0].replacement;
            prop_assert_eq!(shape(r), shape(&f[0].original));
            prop_assert!(ssn_fields_valid(&digits(r)));
            prop_assert_ne!(digits(r), d);
        }
    }
}
