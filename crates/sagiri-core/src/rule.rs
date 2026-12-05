//! Rule trait, finding kinds and the context handed to rules.
//!
//! A [`Rule`] finds one [`Kind`] of value and derives its replacement. The
//! [`Engine`] runs the rules and hands each a [`Context`].

use std::ops::Range;

use crate::engine::{Engine, Finding};
use crate::key::Scheme;
use crate::pseudo::Pseudonymizer;

/// Maximum nesting depth of `Context::nested`. A call made at this depth runs only the
/// rules that do not nest, one level deeper.
pub(crate) const MAX_DEPTH: u8 = 8;

/// The kind of a sensitive value, in rule order.
///
/// The order of the variants is the order of
/// [`default_rules`](crate::rules::default_rules), and `Ord` follows it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Kind {
    /// A literal term from the user's config.
    Term,
    /// A URL with a `scheme://` prefix, or a run of letters and digits in a query value of
    /// the field after a URL that ends at a `,`, `;` or `|` in its host.
    Url,
    /// An email address.
    Email,
    /// An IPv4 address in dotted decimal.
    Ipv4,
    /// An IPv6 address.
    Ipv6,
    /// A hostname with a known suffix.
    Hostname,
    /// A payment card number.
    PaymentCard,
    /// An international bank account number.
    Iban,
    /// A phone number in international form.
    Phone,
    /// A national identifier in one of the formats of the
    /// [identifier rule](crate::rules::ident::IdentifierRule), such as a Swiss AHV number.
    Identifier,
}

impl Kind {
    /// Every kind, in rule order.
    ///
    /// ```
    /// use sagiri_core::rule::Kind;
    ///
    /// assert_eq!(Kind::ALL.len(), 10);
    /// assert_eq!(Kind::ALL[0], Kind::Term);
    /// assert!(Kind::ALL.windows(2).all(|w| w[0] < w[1]));
    /// ```
    pub const ALL: [Kind; 10] = [
        Kind::Term,
        Kind::Url,
        Kind::Email,
        Kind::Ipv4,
        Kind::Ipv6,
        Kind::Hostname,
        Kind::PaymentCard,
        Kind::Iban,
        Kind::Phone,
        Kind::Identifier,
    ];

    /// Stable machine-readable identifier.
    ///
    /// The identifier is the key of the kind in the `[rules]` table of the config file and
    /// does not change between versions.
    ///
    /// ```
    /// use sagiri_core::rule::Kind;
    ///
    /// assert_eq!(Kind::PaymentCard.id(), "payment_card");
    /// assert_eq!(Kind::Ipv6.id(), "ipv6");
    /// ```
    pub fn id(self) -> &'static str {
        match self {
            Kind::Term => "term",
            Kind::Url => "url",
            Kind::Email => "email",
            Kind::Ipv4 => "ipv4",
            Kind::Ipv6 => "ipv6",
            Kind::Hostname => "hostname",
            Kind::PaymentCard => "payment_card",
            Kind::Iban => "iban",
            Kind::Phone => "phone",
            Kind::Identifier => "identifier",
        }
    }

    /// Human-readable label, short enough for a column in a terminal.
    ///
    /// Labels are for display only and may change; use [`id`](Self::id) to identify a
    /// kind.
    ///
    /// ```
    /// use sagiri_core::rule::Kind;
    ///
    /// assert_eq!(Kind::Ipv4.label(), "IPv4");
    /// assert_eq!(Kind::PaymentCard.label(), "Card");
    /// ```
    pub fn label(self) -> &'static str {
        match self {
            Kind::Term => "Term",
            Kind::Url => "URL",
            Kind::Email => "Email",
            Kind::Ipv4 => "IPv4",
            Kind::Ipv6 => "IPv6",
            Kind::Hostname => "Hostname",
            Kind::PaymentCard => "Card",
            Kind::Iban => "IBAN",
            Kind::Phone => "Phone",
            Kind::Identifier => "ID",
        }
    }
}

/// A detector and replacer for one kind of value.
///
/// The [`Engine`] calls [`detect_for`](Self::detect_for), which is
/// [`detect`](Self::detect) unless the rule overrides it, on the whole text,
/// resolves overlaps between all rules, and calls [`replace`](Self::replace) for every
/// range it keeps. A rule decides what a value is and what replaces it; the engine
/// decides which match wins.
///
/// A replacement must be a pure function of the key and the original: derive every
/// varying part from [`Context::pseudo`], seeded with the canonical form of the
/// original, so that two spellings of one value get one replacement. Never use another
/// source of randomness.
///
/// # Example
///
/// A rule for `name=value` pairs. It keeps allowed values, lets the other rules replace
/// what they recognise inside the value, and replaces the rest with pseudo-text.
///
/// ```
/// use std::ops::Range;
/// use sagiri_core::config::Allowlist;
/// use sagiri_core::engine::Engine;
/// use sagiri_core::rule::{Context, Kind, Rule};
/// use sagiri_core::rules::ip::Ipv4Rule;
/// # use sagiri_core::{key::Key, pseudo::Pseudonymizer};
/// # let pseudo = Pseudonymizer::new(&Key::from_bytes(std::array::from_fn(|i| i as u8)));
///
/// struct Assignment;
///
/// impl Rule for Assignment {
///     fn kind(&self) -> Kind {
///         Kind::Term
///     }
///
///     fn detect(&self, text: &str) -> Vec<Range<usize>> {
///         let mut out = Vec::new();
///         let mut start = 0;
///         for word in text.split(' ') {
///             if word.contains('=') {
///                 out.push(start..start + word.len());
///             }
///             start += word.len() + 1;
///         }
///         out
///     }
///
///     fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
///         let Some((name, value)) = original.split_once('=') else {
///             return original.to_string();
///         };
///         if ctx.is_allowed(value) {
///             return original.to_string();
///         }
///         // A value that `nested` leaves unchanged gets pseudo-text, also past the
///         // nesting limit. So this rule keeps the default of `Rule::nests`.
///         let nested = ctx.nested(value);
///         let value = if nested != value {
///             nested
///         } else {
///             ctx.pseudo().mimic("assignment", value.as_bytes(), value)
///         };
///         format!("{name}={value}")
///     }
/// }
///
/// let allow = Allowlist::new(&["198.51.100.1".to_string()])?;
/// let engine = Engine::new(pseudo, vec![Box::new(Assignment), Box::new(Ipv4Rule)])
///     .with_allowlist(allow);
///
/// let out = engine.obfuscate("user=jane addr=192.0.2.10 gw=198.51.100.1");
/// let parts: Vec<&str> = out.split(' ').collect();
/// assert!(parts[0].starts_with("user=") && parts[0] != "user=jane");
/// assert!(parts[1].starts_with("addr=") && parts[1] != "addr=192.0.2.10");
/// assert_eq!(parts[2], "gw=198.51.100.1");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub trait Rule: Send + Sync {
    /// The kind of value this rule finds. Reported in every [`Finding`] of the rule.
    ///
    /// [`Finding`]: crate::engine::Finding
    ///
    /// ```
    /// use sagiri_core::rule::{Kind, Rule};
    /// use sagiri_core::rules::default_rules;
    /// use sagiri_core::rules::ip::Ipv4Rule;
    ///
    /// assert_eq!(Ipv4Rule.kind(), Kind::Ipv4);
    /// assert!(default_rules().iter().any(|r| r.kind() == Kind::Phone));
    /// ```
    fn kind(&self) -> Kind;
    /// Byte ranges in `text` that this rule wants to replace. Already validated.
    ///
    /// Report only values the rule is sure about: a false positive mangles the user's
    /// text. Ranges may overlap and come in any order. The engine ignores a range that is
    /// empty, out of bounds, not on character boundaries or contains a line break.
    ///
    /// ```
    /// use sagiri_core::rule::Rule;
    /// use sagiri_core::rules::ip::Ipv4Rule;
    ///
    /// let text = "ping 192.0.2.10 and 127.0.0.1";
    /// let found = Ipv4Rule.detect(text);
    /// // A loopback address is never replaced, so the rule does not report it.
    /// assert_eq!(found, vec![5..15]);
    /// assert_eq!(&text[found[0].clone()], "192.0.2.10");
    /// ```
    fn detect(&self, text: &str) -> Vec<Range<usize>>;
    /// Byte ranges in `text` that this rule wants to replace for a key of `scheme`. The
    /// [`Engine`] calls this method, with the scheme of its key; the default is
    /// [`detect`](Self::detect).
    ///
    /// A rule whose detection changed under a newer scheme overrides it, so that a key of
    /// an older scheme keeps what is detected, and `detect` stays the detection of
    /// [`Scheme::V1`].
    ///
    /// ```
    /// use std::ops::Range;
    /// use sagiri_core::engine::Engine;
    /// use sagiri_core::key::{Key, Scheme};
    /// use sagiri_core::pseudo::Pseudonymizer;
    /// use sagiri_core::rule::{Context, Kind, Rule};
    ///
    /// /// Finds "secret", and since `sagiri/v2` also "Secret".
    /// struct Secret;
    ///
    /// impl Rule for Secret {
    ///     fn kind(&self) -> Kind {
    ///         Kind::Term
    ///     }
    ///     fn detect(&self, text: &str) -> Vec<Range<usize>> {
    ///         self.detect_for(text, Scheme::V1)
    ///     }
    ///     fn detect_for(&self, text: &str, scheme: Scheme) -> Vec<Range<usize>> {
    ///         let lower;
    ///         let text = if scheme >= Scheme::V2 {
    ///             lower = text.to_ascii_lowercase();
    ///             &lower
    ///         } else {
    ///             text
    ///         };
    ///         text.match_indices("secret").map(|(i, m)| i..i + m.len()).collect()
    ///     }
    ///     fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
    ///         ctx.pseudo().mimic("secret", original.as_bytes(), original)
    ///     }
    /// }
    ///
    /// let bytes: [u8; 32] = std::array::from_fn(|i| i as u8);
    /// let v1 = Engine::new(Pseudonymizer::new(&Key::from_bytes(bytes)), vec![Box::new(Secret)]);
    /// let key = Key::from_bytes(bytes).with_scheme(Scheme::V2);
    /// let v2 = Engine::new(Pseudonymizer::new(&key), vec![Box::new(Secret)]);
    /// assert_eq!(v1.analyze("Secret secret").len(), 1);
    /// assert_eq!(v2.analyze("Secret secret").len(), 2);
    /// ```
    fn detect_for(&self, text: &str, scheme: Scheme) -> Vec<Range<usize>> {
        let _ = scheme;
        self.detect(text)
    }
    /// Replacement for one matched string.
    ///
    /// `original` is the text of one range from [`detect_for`](Self::detect_for). The same
    /// `original` and key must always give the same result. A result equal to `original`
    /// keeps the value; a result with a line break is discarded and the value is kept.
    ///
    /// ```
    /// use sagiri_core::rule::Rule;
    /// use sagiri_core::rules::ip::Ipv4Rule;
    /// # use sagiri_core::{engine::Engine, key::Key, pseudo::Pseudonymizer};
    /// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
    /// let engine = Engine::new(Pseudonymizer::new(&key), vec![Box::new(Ipv4Rule)]);
    ///
    /// let fake = Ipv4Rule.replace("192.0.2.10", &engine.context());
    /// assert_ne!(fake, "192.0.2.10");
    /// // What the engine puts in place of the value.
    /// assert_eq!(engine.obfuscate("192.0.2.10"), fake);
    /// // Leading zeros are read as decimal: the same address, the same replacement.
    /// assert_eq!(Ipv4Rule.replace("192.0.2.010", &engine.context()), fake);
    /// ```
    fn replace(&self, original: &str, ctx: &Context<'_>) -> String;
    /// True if this rule must not run past the nesting limit. The default is `false`.
    ///
    /// A `nested` call made at depth 8 runs only the rules that return `false` here, and
    /// a `nested` call made in that run gets its fragment back unchanged. Return `true`
    /// if [`replace`](Self::replace) calls [`Context::nested`] and keeps what comes back,
    /// as the URL rule does with the parts of a URL: run past the limit, such a rule
    /// would keep values in the clear. A rule that never calls `nested`, or that replaces
    /// a fragment `nested` left unchanged, as the example of [`Rule`] does, keeps the
    /// default and still runs at the limit.
    ///
    /// ```
    /// use sagiri_core::rule::Rule;
    /// use sagiri_core::rules::{ip::Ipv4Rule, url::UrlRule};
    ///
    /// // The URL rule replaces the parts of a URL through `nested`.
    /// assert!(UrlRule.nests());
    /// assert!(!Ipv4Rule.nests());
    /// ```
    fn nests(&self) -> bool {
        false
    }
}

/// Access to the engine for rules while replacing.
///
/// Handed to [`Rule::replace`]. See the example of [`Rule`] for
/// [`pseudo`](Self::pseudo), [`nested`](Self::nested) and
/// [`is_allowed`](Self::is_allowed), and the example of [`scheme`](Self::scheme).
pub struct Context<'a> {
    pub(crate) engine: &'a Engine,
    pub(crate) depth: u8,
}

impl Context<'_> {
    /// The pseudonymizer of the engine, the only source of derived values for a rule.
    pub fn pseudo(&self) -> &Pseudonymizer {
        self.engine.pseudo()
    }

    /// The scheme of the key in use.
    ///
    /// A rule whose behaviour changed under a newer scheme asks for it, so that a key of
    /// an older scheme keeps its replacements. The label of the scheme is already part of
    /// every derivation of [`pseudo`](Self::pseudo); a rule needs this only to choose
    /// between behaviours.
    ///
    /// ```
    /// use std::ops::Range;
    /// use sagiri_core::engine::Engine;
    /// use sagiri_core::key::{Key, Scheme};
    /// use sagiri_core::pseudo::Pseudonymizer;
    /// use sagiri_core::rule::{Context, Kind, Rule};
    ///
    /// /// Replaces "secret": in upper case since `sagiri/v2`.
    /// struct Secret;
    ///
    /// impl Rule for Secret {
    ///     fn kind(&self) -> Kind {
    ///         Kind::Term
    ///     }
    ///     fn detect(&self, text: &str) -> Vec<Range<usize>> {
    ///         text.match_indices("secret").map(|(i, m)| i..i + m.len()).collect()
    ///     }
    ///     fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
    ///         let out = ctx.pseudo().mimic("secret", original.as_bytes(), original);
    ///         if ctx.scheme() >= Scheme::V2 { out.to_uppercase() } else { out }
    ///     }
    /// }
    ///
    /// let bytes: [u8; 32] = std::array::from_fn(|i| i as u8);
    /// let v1 = Engine::new(Pseudonymizer::new(&Key::from_bytes(bytes)), vec![Box::new(Secret)]);
    /// let key = Key::from_bytes(bytes).with_scheme(Scheme::V2);
    /// let v2 = Engine::new(Pseudonymizer::new(&key), vec![Box::new(Secret)]);
    /// assert_eq!(v1.obfuscate("secret"), v1.obfuscate("secret").to_lowercase());
    /// assert_eq!(v2.obfuscate("secret"), v2.obfuscate("secret").to_uppercase());
    /// ```
    pub fn scheme(&self) -> Scheme {
        self.engine.pseudo().scheme()
    }

    /// Runs the whole engine over a fragment of the matched string. At depth 8 only the
    /// rules that do not [nest](Rule::nests) run over the fragment.
    ///
    /// This is how composite values delegate: the host of a URL gets the same
    /// replacement as the same host standing alone. The allowlist applies inside the
    /// fragment as well.
    pub fn nested(&self, fragment: &str) -> String {
        // Past the limit only a rule that does not report nesting can call this. Running
        // the engine again would not end, so the fragment comes back unchanged.
        if self.depth > MAX_DEPTH {
            return fragment.to_string();
        }
        // At the limit the engine runs one level deeper without the nesting rules.
        self.engine.obfuscate_at(fragment, self.depth + 1)
    }

    /// The findings that [`nested`](Self::nested) replaces in `fragment`; rendering them
    /// over `fragment` gives what `nested` returns.
    pub(crate) fn nested_findings(&self, fragment: &str) -> Vec<Finding> {
        if self.depth > MAX_DEPTH {
            return Vec::new();
        }
        self.engine.analyze_at(fragment, self.depth + 1)
    }

    /// True if the user's allowlist covers `value`.
    ///
    /// The engine already keeps a whole match that the allowlist covers. A rule asks for
    /// the parts of a match, the domain of an email address for example. See
    /// [`Allowlist::matches`](crate::config::Allowlist::matches) for what counts as
    /// covered.
    pub fn is_allowed(&self, value: &str) -> bool {
        self.engine.is_allowed(value)
    }

    /// True if the engine runs a rule of `kind`: a rule that is switched off in the
    /// config is not among them.
    pub(crate) fn has_rule(&self, kind: Kind) -> bool {
        self.engine.has_rule(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn kind_all_is_distinct_and_ids_unique() {
        let kinds: HashSet<Kind> = Kind::ALL.iter().copied().collect();
        assert_eq!(kinds.len(), 10);
        let ids: HashSet<&str> = Kind::ALL.iter().map(|k| k.id()).collect();
        assert_eq!(ids.len(), 10);
        let labels: HashSet<&str> = Kind::ALL.iter().map(|k| k.label()).collect();
        assert_eq!(labels.len(), 10);
        assert!(Kind::ALL.windows(2).all(|w| w[0] < w[1]));
    }
}
