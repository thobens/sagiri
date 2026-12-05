//! The config file: allowlist, terms, rule toggles, identifier formats and session
//! settings.
//!
//! Error messages name the file, the key or array index and the position. They never
//! contain a value from the file.
//!
//! A [`Config`] is plain data. [`Allowlist::new`] and
//! [`TermRule::new`](crate::rules::term::TermRule::new) turn its entries into what an
//! [`Engine`](crate::engine::Engine) uses, [`RuleToggles::enabled`] selects the rules, and
//! [`IdentifierRule::new`](crate::rules::ident::IdentifierRule::new) takes the identifier
//! formats of [`Identifiers::enabled`] and [`Identifiers::custom`].

use std::ffi::OsString;
use std::fmt;
use std::net::{IpAddr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::Deserialize;

use crate::paths::{self, PathError};
use crate::rule::Kind;
use crate::rules::hostname::MAX_NAME_LEN;
use crate::rules::ip::parse_v4_lenient;

/// Errors loading or validating the config.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// A config file named by flag or environment variable does not exist.
    #[error("config file {} does not exist", .0.display())]
    NotFound(PathBuf),
    /// The file exists but cannot be read.
    #[error("cannot read config file {}: {kind}", .path.display())]
    Read {
        /// The config file.
        path: PathBuf,
        /// What went wrong.
        kind: std::io::ErrorKind,
    },
    /// Syntax error or wrong structure in the TOML.
    #[error("{}: line {line}, column {column}: {detail}", .path.display())]
    Toml {
        /// The config file.
        path: PathBuf,
        /// Line of the error, counting from 1.
        line: usize,
        /// Column of the error in characters, counting from 1.
        column: usize,
        /// What is wrong, naming the key. Never contains a value from the file. An unknown
        /// key is repeated only if it has at most 32 characters, all ASCII letters, digits,
        /// `_` or `-`.
        detail: String,
    },
    /// An entry in `allow` or `terms` is not usable.
    #[error("{}{key}: {reason}", PathPrefix(.path))]
    Invalid {
        /// The config file; `None` if the entries did not come from a file.
        path: Option<PathBuf>,
        /// For example `allow[2]`.
        key: String,
        /// What is wrong, as a fixed text.
        reason: &'static str,
    },
}

struct PathPrefix<'a>(&'a Option<PathBuf>);

impl fmt::Display for PathPrefix<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(p) => write!(f, "{}: ", p.display()),
            None => Ok(()),
        }
    }
}

impl ConfigError {
    pub(crate) fn invalid(key: String, reason: &'static str) -> Self {
        ConfigError::Invalid {
            path: None,
            key,
            reason,
        }
    }

    fn with_path(self, file: &Path) -> Self {
        match self {
            ConfigError::Invalid {
                path: None,
                key,
                reason,
            } => ConfigError::Invalid {
                path: Some(file.to_path_buf()),
                key,
                reason,
            },
            other => other,
        }
    }
}

/// The parsed config file. Every field has a default.
///
/// [`Config::default`] is the configuration without a file: no allowlist, no terms,
/// every rule on.
///
/// `Debug` shows the number of `allow` entries, of `terms`, of the enabled identifier
/// formats and of the custom identifier formats, never the entries themselves, and
/// `rules` and `session` as they are.
#[derive(Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    /// Values that are never replaced.
    pub allow: Vec<String>,
    /// Literal terms that are always replaced.
    pub terms: Vec<String>,
    /// Which rules are switched on.
    pub rules: RuleToggles,
    /// Which identifier formats run.
    pub identifiers: Identifiers,
    /// Settings read by `sagiri-session` only.
    pub session: SessionConfig,
}

// Never prints allow entries or terms.
impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("allow", &self.allow.len())
            .field("terms", &self.terms.len())
            .field("rules", &self.rules)
            .field(
                "identifiers",
                &self.identifiers.enabled.as_ref().map(Vec::len),
            )
            .field("custom_identifiers", &self.identifiers.custom.len())
            .field("session", &self.session)
            .finish()
    }
}

/// The `[identifiers]` table: which identifier formats run.
///
/// `Debug` shows the number of entries of `custom`, never their content.
#[derive(Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Identifiers {
    /// The ids of the built-in formats to run
    /// ([`BUILTIN`](crate::rules::ident::BUILTIN)). `None` runs the formats that are on by
    /// default; an empty list runs none.
    pub enabled: Option<Vec<String>>,
    /// Formats of the user's own (`[[identifiers.custom]]`). They run whenever
    /// `[rules] identifier` is on, whatever `enabled` says.
    pub custom: Vec<CustomFormat>,
}

// Never prints a custom format: its pattern can carry an internal prefix.
impl fmt::Debug for Identifiers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Identifiers")
            .field("enabled", &self.enabled)
            .field("custom", &self.custom.len())
            .finish()
    }
}

/// One entry of `[[identifiers.custom]]`: an identifier format of the user's own, as
/// written in the file. [`IdFormat::parse`](crate::rules::ident::IdFormat::parse) checks
/// it and describes the syntax.
///
/// `Debug` shows none of its content.
#[derive(Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomFormat {
    /// Name of the format, `[a-z0-9_]{1,32}`, part of the domain of the replacement.
    pub id: String,
    /// The positions and groups of a value, such as `EMP-######`.
    pub pattern: String,
    /// The separators a value may use between its groups (`""` for none); `None` for the
    /// boundary character of the pattern.
    #[serde(default)]
    pub separators: Option<Vec<String>>,
    /// `none`, `gs1_mod10` or `luhn`; `None` for `none`.
    #[serde(default)]
    pub checksum: Option<String>,
    /// How many leading positions that are not literal the replacement keeps.
    #[serde(default)]
    pub keep: usize,
    /// Without a checksum, the contiguous form is detected only after one of these words.
    #[serde(default)]
    pub keywords: Vec<String>,
}

// Never prints the entry: its id and pattern can name an internal prefix.
impl fmt::Debug for CustomFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CustomFormat").finish_non_exhaustive()
    }
}

/// Settings of session mode. Other binaries ignore them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SessionConfig {
    /// The hotkey as written in the file; its syntax is checked elsewhere.
    pub hotkey: Option<String>,
    /// How the PRIMARY selection is treated.
    pub primary: PrimaryMode,
    /// Whether desktop notifications are shown.
    pub notify: bool,
    /// Whether a tray icon shows the state of the session.
    pub tray: bool,
}

impl Default for SessionConfig {
    fn default() -> Self {
        SessionConfig {
            hotkey: None,
            primary: PrimaryMode::Off,
            notify: true,
            tray: true,
        }
    }
}

/// How session mode treats the PRIMARY selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrimaryMode {
    /// PRIMARY is left alone.
    #[default]
    Off,
    /// Text that the session writes to the clipboard is written to PRIMARY too.
    Mirror,
    /// Experimental: text selected on PRIMARY is replaced there, without a copy.
    Watch,
}

/// One switch per rule. Rules are on unless switched off.
///
/// The field names are the [`Kind::id`] values and the keys of the `[rules]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RuleToggles {
    /// The rule for [`Kind::Term`].
    pub term: bool,
    /// The rule for [`Kind::Url`].
    pub url: bool,
    /// The rule for [`Kind::Email`].
    pub email: bool,
    /// The rule for [`Kind::Ipv4`].
    pub ipv4: bool,
    /// The rule for [`Kind::Ipv6`].
    pub ipv6: bool,
    /// The rule for [`Kind::Hostname`].
    pub hostname: bool,
    /// The rule for [`Kind::PaymentCard`].
    pub payment_card: bool,
    /// The rule for [`Kind::Iban`].
    pub iban: bool,
    /// The rule for [`Kind::Phone`].
    pub phone: bool,
    /// The rule for [`Kind::Identifier`]: every identifier format.
    pub identifier: bool,
}

impl Default for RuleToggles {
    fn default() -> Self {
        RuleToggles {
            term: true,
            url: true,
            email: true,
            ipv4: true,
            ipv6: true,
            hostname: true,
            payment_card: true,
            iban: true,
            phone: true,
            identifier: true,
        }
    }
}

impl RuleToggles {
    /// True if the rule for `kind` is switched on.
    ///
    /// ```
    /// use sagiri_core::config::RuleToggles;
    /// use sagiri_core::rule::Kind;
    /// use sagiri_core::rules::default_rules;
    ///
    /// let toggles = RuleToggles { phone: false, ..RuleToggles::default() };
    /// assert!(toggles.enabled(Kind::Ipv4));
    /// assert!(!toggles.enabled(Kind::Phone));
    ///
    /// let rules: Vec<_> = default_rules()
    ///     .into_iter()
    ///     .filter(|r| toggles.enabled(r.kind()))
    ///     .collect();
    /// assert_eq!(rules.len(), default_rules().len() - 1);
    /// ```
    pub fn enabled(&self, kind: Kind) -> bool {
        match kind {
            Kind::Term => self.term,
            Kind::Url => self.url,
            Kind::Email => self.email,
            Kind::Ipv4 => self.ipv4,
            Kind::Ipv6 => self.ipv6,
            Kind::Hostname => self.hostname,
            Kind::PaymentCard => self.payment_card,
            Kind::Iban => self.iban,
            Kind::Phone => self.phone,
            Kind::Identifier => self.identifier,
        }
    }
}

impl Config {
    /// Reads and validates the file at `path`.
    ///
    /// The file is TOML. Unknown keys are errors, missing keys take their defaults. The
    /// entries of `allow` and `terms` are checked here, so that a config that loads also
    /// builds an [`Allowlist`] and a [`TermRule`](crate::rules::term::TermRule).
    ///
    /// # Errors
    ///
    /// - [`ConfigError::NotFound`] if there is no file at `path`.
    /// - [`ConfigError::Read`] if the file cannot be read.
    /// - [`ConfigError::Toml`] for a syntax error, an unknown key or a value of the wrong
    ///   type.
    /// - [`ConfigError::Invalid`] for an entry of `allow` or `terms` that cannot be used,
    ///   an id in `[identifiers] enabled` that names no built-in format, or an entry of
    ///   `[[identifiers.custom]]` that
    ///   [`IdFormat::parse`](crate::rules::ident::IdFormat::parse) rejects.
    ///
    /// ```
    /// use sagiri_core::config::{Config, ConfigError};
    ///
    /// let dir = tempfile::tempdir()?;
    /// let path = dir.path().join("config.toml");
    /// std::fs::write(&path, "allow = [\"*.example.net\"]\n[rules]\nphone = false\n")?;
    ///
    /// let config = Config::load(&path)?;
    /// assert_eq!(config.allow, ["*.example.net"]);
    /// assert!(!config.rules.phone);
    /// assert!(config.rules.ipv4);
    ///
    /// std::fs::write(&path, "terms = [\"x\"]\n")?;
    /// let err = Config::load(&path).unwrap_err();
    /// assert!(matches!(err, ConfigError::Invalid { ref key, .. } if key == "terms[0]"));
    ///
    /// std::fs::write(&path, "[identifiers]\nenabled = [\"us_ssn\", \"xx_unknown\"]\n")?;
    /// let err = Config::load(&path).unwrap_err();
    /// assert!(matches!(err, ConfigError::Invalid { ref key, .. } if key == "identifiers.enabled[1]"));
    /// assert!(!err.to_string().contains("xx_unknown"));
    ///
    /// std::fs::write(&path, "[[identifiers.custom]]\nid = \"acme\"\npattern = \"EMP-###\"\n")?;
    /// let err = Config::load(&path).unwrap_err();
    /// let key = "identifiers.custom[0].pattern";
    /// assert!(matches!(err, ConfigError::Invalid { key: ref k, .. } if k == key));
    /// assert!(!err.to_string().contains("EMP"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn load(path: &Path) -> Result<Config, ConfigError> {
        let src = std::fs::read_to_string(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => ConfigError::NotFound(path.to_path_buf()),
            kind => ConfigError::Read {
                path: path.to_path_buf(),
                kind,
            },
        })?;
        let config = parse(&src, path)?;
        // Validate entries now so that errors name the file.
        Allowlist::new(&config.allow).map_err(|e| e.with_path(path))?;
        crate::rules::term::validate_terms(&config.terms).map_err(|e| e.with_path(path))?;
        crate::rules::ident::IdentifierRule::new(
            config.identifiers.enabled.as_deref(),
            &config.identifiers.custom,
        )
        .map_err(|e| e.with_path(path))?;
        Ok(config)
    }
}

/// Where the config file is: the flag, else `SAGIRI_CONFIG`, else the XDG path.
///
/// `None` means that there is no file and the defaults apply. A file named by flag or
/// environment variable must exist; a missing file at the XDG path is not an error.
///
/// `env` looks up environment variables; pass `&|k| std::env::var_os(k)` for the process
/// environment. An empty `SAGIRI_CONFIG` counts as unset. The XDG path is
/// `config.toml` in [`config_dir_with`](paths::config_dir_with); without a usable `HOME`
/// there is no XDG path, and the result is `None`.
///
/// # Errors
///
/// [`ConfigError::NotFound`] if the file named by the flag or by `SAGIRI_CONFIG` does not
/// exist.
///
/// ```
/// use sagiri_core::config::{ConfigError, resolve_path};
/// use std::ffi::OsString;
///
/// let home = tempfile::tempdir()?;
/// let env = |k: &str| (k == "HOME").then(|| OsString::from(home.path()));
///
/// // No file at the XDG path: the defaults apply.
/// assert_eq!(resolve_path(None, &env)?, None);
///
/// let file = home.path().join(".config/sagiri/config.toml");
/// std::fs::create_dir_all(file.parent().unwrap())?;
/// std::fs::write(&file, "")?;
/// assert_eq!(resolve_path(None, &env)?, Some(file));
///
/// // A file named by flag must exist.
/// let missing = home.path().join("missing.toml");
/// assert!(matches!(resolve_path(Some(&missing), &env), Err(ConfigError::NotFound(_))));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn resolve_path(
    flag: Option<&Path>,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Result<Option<PathBuf>, ConfigError> {
    let explicit = match flag {
        Some(p) => Some(p.to_path_buf()),
        None => env("SAGIRI_CONFIG")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from),
    };
    if let Some(p) = explicit {
        return if p.exists() {
            Ok(Some(p))
        } else {
            Err(ConfigError::NotFound(p))
        };
    }
    // Without HOME and a usable XDG_CONFIG_HOME there is no default location: no file.
    let dir = match paths::config_dir_with(env) {
        Ok(dir) => dir,
        Err(PathError::NoHome) => return Ok(None),
        // Never returned by `config_dir_with`; listed only to keep the match exhaustive.
        Err(PathError::NoRuntimeDir) => return Ok(None),
    };
    let p = dir.join("config.toml");
    Ok(p.exists().then_some(p))
}

fn position(src: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(src.len());
    let before = src.get(..offset).unwrap_or("");
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, column)
}

fn parse(src: &str, path: &Path) -> Result<Config, ConfigError> {
    let err = |offset: Option<usize>, detail: String| {
        let (line, column) = position(src, offset.unwrap_or(0));
        ConfigError::Toml {
            path: path.to_path_buf(),
            line,
            column,
            detail,
        }
    };
    let table = toml::de::DeTable::parse(src)
        .map_err(|e| err(e.span().map(|s| s.start), e.message().to_string()))?;
    // serde also accepts an array for a struct and fills the fields in order, so
    // `rules` and `session` must be checked to be tables before deserializing. A later
    // key whose value is a table belongs in this list as well.
    for key in ["rules", "identifiers", "session"] {
        if let Some(v) = table.get_ref().get(key)
            && !matches!(v.get_ref(), toml::de::DeValue::Table(_))
        {
            return Err(err(
                Some(v.span().start),
                format!("`{key}`: expected a table"),
            ));
        }
    }
    toml::from_str::<Config>(src).map_err(|e| {
        let start = e.span().map(|s| s.start);
        // The messages of serde quote the unknown key or the offending value, so they
        // are replaced by ones built here.
        let detail = if e.message().starts_with("unknown field") {
            unknown_key(table.get_ref(), e.message(), start)
        } else if let Some(missing) = missing_custom_key(table.get_ref(), e.message(), start) {
            missing
        } else if let Some((key, expected)) = start.and_then(|o| locate(table.get_ref(), o)) {
            format!("`{key}`: {expected}")
        } else {
            "invalid value".to_string()
        };
        err(start, detail)
    })
}

/// Keys of the top level of the file.
const TOP_KEYS: [&str; 5] = ["allow", "terms", "rules", "identifiers", "session"];

/// Keys of the `[identifiers]` table.
const IDENTIFIERS_KEYS: [&str; 2] = ["enabled", "custom"];

/// Keys of an entry of `[[identifiers.custom]]`.
const CUSTOM_KEYS: [&str; 6] = [
    "id",
    "pattern",
    "separators",
    "checksum",
    "keep",
    "keywords",
];

/// Keys of the `[session]` table.
const SESSION_KEYS: [&str; 4] = ["hotkey", "primary", "notify", "tray"];

/// Longest unknown key that an error message repeats.
const MAX_SHOWN_KEY_LEN: usize = 32;

/// The keys as serde lists them: "expected one of `a`, `b`, `c`", "expected `a` or `b`"
/// for a table with two keys, or "expected `a`" for a table with one key.
fn key_list(keys: &[&str]) -> String {
    let quoted: Vec<String> = keys.iter().map(|k| format!("`{k}`")).collect();
    match &quoted[..] {
        [one] => format!("expected {one}"),
        [a, b] => format!("expected {a} or {b}"),
        _ => format!("expected one of {}", quoted.join(", ")),
    }
}

/// The message for an unknown key whose name starts at `offset`. `serde_message` is the
/// message of serde, which quotes the key.
///
/// The table is the one whose fixed key list ends `serde_message`; only that choice is
/// taken from the message, never text. The key is repeated only if it is short and made
/// of ASCII letters, digits, `_` and `-`, so that a misplaced value or a control
/// character is never printed.
fn unknown_key<'a>(
    table: &'a toml::de::DeTable<'a>,
    serde_message: &str,
    offset: Option<usize>,
) -> String {
    use toml::de::DeValue;
    let rule_ids: Vec<&str> = Kind::ALL.iter().map(|k| k.id()).collect();
    let sections: [(Option<&str>, &[&str]); 5] = [
        (None, &TOP_KEYS),
        (Some("rules"), &rule_ids),
        (Some("identifiers"), &IDENTIFIERS_KEYS),
        (Some("identifiers.custom"), &CUSTOM_KEYS),
        (Some("session"), &SESSION_KEYS),
    ];
    let Some((name, list)) = sections.iter().find_map(|(name, keys)| {
        let list = key_list(keys);
        serde_message.ends_with(&list).then_some((*name, list))
    }) else {
        return "unknown key".to_string();
    };
    let sub_table = |t: &'a toml::de::DeTable<'a>, n: &str| match t.get(n).map(|v| v.get_ref()) {
        Some(DeValue::Table(t)) => Some(t),
        _ => None,
    };
    // The tables the unknown key can be in: every entry for `[[identifiers.custom]]`.
    let tables: Vec<&toml::de::DeTable<'_>> = match name {
        None => vec![table],
        Some("identifiers.custom") => sub_table(table, "identifiers")
            .and_then(|t| match t.get("custom").map(|v| v.get_ref()) {
                Some(DeValue::Array(items)) => Some(
                    items
                        .iter()
                        .filter_map(|x| match x.get_ref() {
                            DeValue::Table(t) => Some(t),
                            _ => None,
                        })
                        .collect(),
                ),
                _ => None,
            })
            .unwrap_or_default(),
        Some(n) => sub_table(table, n).into_iter().collect(),
    };
    let key = offset.and_then(|o| {
        tables.iter().find_map(|t| {
            t.iter()
                .find(|(k, _)| k.span().contains(&o))
                .map(|(k, _)| AsRef::<str>::as_ref(k.get_ref()).to_string())
        })
    });
    match key {
        Some(key) if is_plain_key(&key) => {
            format!("unknown key `{key}`, {list}")
        }
        _ => format!("unknown key, {list}"),
    }
}

/// True if `key` can be repeated in an error message.
fn is_plain_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_SHOWN_KEY_LEN
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The key or array element whose value contains `offset`, and what is expected there.
fn locate(table: &toml::de::DeTable<'_>, offset: usize) -> Option<(String, &'static str)> {
    use toml::de::DeValue;
    for (k, v) in table {
        let key: &str = k.get_ref().as_ref();
        // The span of a `[table]` covers its header only, so look inside it.
        if !v.span().contains(&offset) && !matches!(key, "rules" | "identifiers" | "session") {
            continue;
        }
        let found = match (key, v.get_ref()) {
            ("allow" | "terms", DeValue::Array(items)) => {
                let i = items.iter().position(|x| x.span().contains(&offset))?;
                Some((format!("{key}[{i}]"), "expected a string"))
            }
            ("allow" | "terms", _) => Some((key.to_string(), "expected an array of strings")),
            ("rules", DeValue::Table(rules)) => rules
                .iter()
                .find(|(_, x)| x.span().contains(&offset))
                .map(|(rk, _)| {
                    let rk: &str = rk.get_ref().as_ref();
                    (format!("rules.{rk}"), "expected a boolean")
                }),
            // The span of an `[[identifiers.custom]]` entry covers its header only, so
            // look inside every entry first.
            ("identifiers", DeValue::Table(identifiers)) => {
                match identifiers.get("custom").map(|v| v.get_ref()) {
                    Some(DeValue::Array(items)) => locate_custom(items, offset),
                    _ => None,
                }
                .or_else(|| {
                    identifiers
                        .iter()
                        .find(|(_, x)| x.span().contains(&offset))
                        .map(|(ik, x)| {
                            let ik: &str = ik.get_ref().as_ref();
                            match (ik, x.get_ref()) {
                                ("enabled", DeValue::Array(items)) => {
                                    match items.iter().position(|y| y.span().contains(&offset)) {
                                        Some(i) => {
                                            (format!("identifiers.{ik}[{i}]"), "expected a string")
                                        }
                                        None => (
                                            format!("identifiers.{ik}"),
                                            "expected an array of strings",
                                        ),
                                    }
                                }
                                ("enabled", _) => {
                                    (format!("identifiers.{ik}"), "expected an array of strings")
                                }
                                ("custom", DeValue::Array(items)) => locate_custom(items, offset)
                                    .unwrap_or_else(|| {
                                        (format!("identifiers.{ik}"), "expected an array of tables")
                                    }),
                                ("custom", _) => {
                                    (format!("identifiers.{ik}"), "expected an array of tables")
                                }
                                _ => (format!("identifiers.{ik}"), "invalid value"),
                            }
                        })
                })
            }
            ("session", DeValue::Table(session)) => session
                .iter()
                .find(|(_, x)| x.span().contains(&offset))
                .map(|(sk, _)| {
                    let sk: &str = sk.get_ref().as_ref();
                    let expected = match sk {
                        "hotkey" => "expected a string",
                        "primary" => r#"expected "off", "mirror" or "watch""#,
                        "notify" | "tray" => "expected a boolean",
                        _ => "invalid value",
                    };
                    (format!("session.{sk}"), expected)
                }),
            // A `rules`, `identifiers` or `session` that is not a table is rejected in
            // `parse` before this runs.
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// The message for a key that an entry of `[[identifiers.custom]]` needs and lacks, if
/// that is what `serde_message` reports. Only the name of a field of [`CustomFormat`] is
/// taken from the message.
fn missing_custom_key(
    table: &toml::de::DeTable<'_>,
    serde_message: &str,
    offset: Option<usize>,
) -> Option<String> {
    use toml::de::DeValue;
    let name = CUSTOM_KEYS
        .iter()
        .find(|k| serde_message.starts_with(&format!("missing field `{k}`")))?;
    let index = match table.get("identifiers").map(|v| v.get_ref()) {
        Some(DeValue::Table(t)) => match t.get("custom").map(|v| v.get_ref()) {
            Some(DeValue::Array(items)) => {
                offset.and_then(|o| items.iter().position(|x| x.span().contains(&o)))
            }
            _ => None,
        },
        _ => None,
    };
    Some(match index {
        Some(i) => format!("`identifiers.custom[{i}]`: missing key `{name}`"),
        None => format!("`identifiers.custom`: missing key `{name}`"),
    })
}

/// The key in `[[identifiers.custom]]` whose value contains `offset`, and what is expected
/// there.
fn locate_custom(
    items: &[toml::Spanned<toml::de::DeValue<'_>>],
    offset: usize,
) -> Option<(String, &'static str)> {
    use toml::de::DeValue;
    items.iter().enumerate().find_map(|(i, item)| {
        let DeValue::Table(entry) = item.get_ref() else {
            return item
                .span()
                .contains(&offset)
                .then(|| (format!("identifiers.custom[{i}]"), "expected a table"));
        };
        entry
            .iter()
            .find(|(_, x)| x.span().contains(&offset))
            .map(|(k, x)| {
                let k: &str = k.get_ref().as_ref();
                let key = format!("identifiers.custom[{i}].{k}");
                match (k, x.get_ref()) {
                    ("separators" | "keywords", DeValue::Array(list)) => {
                        match list.iter().position(|y| y.span().contains(&offset)) {
                            Some(j) => (format!("{key}[{j}]"), "expected a string"),
                            None => (key, "expected an array of strings"),
                        }
                    }
                    ("separators" | "keywords", _) => (key, "expected an array of strings"),
                    ("id" | "pattern" | "checksum", _) => (key, "expected a string"),
                    ("keep", _) => (key, "expected an integer from 0"),
                    _ => (key, "invalid value"),
                }
            })
    })
}

/// Longest domain of a wildcard entry: a name below it is at most 253 bytes.
const MAX_WILDCARD_DOMAIN_LEN: usize = MAX_NAME_LEN - 2;

/// True if `s` is labels of ASCII letters, digits, `-` and `_` joined by dots, with no
/// empty label, and at most 253 bytes long (no longer DNS name exists). The caller strips
/// a trailing dot.
///
/// ASCII only: the hostname and email rules detect ASCII names only, and a non-ASCII host
/// of a URL is better replaced than kept by a wildcard. [`Allowlist::new`] uses the same
/// check for the domain of a wildcard entry and requires room for one more label, so that
/// every wildcard it accepts can match.
fn is_hostname(s: &str) -> bool {
    s.len() <= MAX_NAME_LEN
        && s.split('.').all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
}

enum Entry {
    /// Lower-case text and its address, if it is one.
    Exact(String, Option<IpAddr>),
    /// `.d` for `*.d`, lower-case.
    Subdomains(String),
    Network(IpAddr, u8),
}

/// Values that are never replaced.
///
/// `Debug` shows the number of entries, never the entries themselves.
pub struct Allowlist {
    entries: Vec<Entry>,
}

// Never prints entries.
impl fmt::Debug for Allowlist {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Allowlist")
            .field("entries", &self.entries.len())
            .finish()
    }
}

fn parse_ip(s: &str) -> Option<IpAddr> {
    parse_v4_lenient(s)
        .map(IpAddr::V4)
        .or_else(|| Ipv6Addr::from_str(s).ok().map(IpAddr::V6))
}

fn parse_network(s: &str) -> Option<(IpAddr, u8)> {
    let (addr, bits) = s.split_once('/')?;
    let addr = parse_ip(addr)?;
    if bits.is_empty() || bits.len() > 3 || !bits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let bits: u8 = bits.parse().ok()?;
    let max = if addr.is_ipv4() { 32 } else { 128 };
    (bits <= max).then_some((addr, bits))
}

fn in_network(addr: IpAddr, net: IpAddr, bits: u8) -> bool {
    match (addr, net) {
        (IpAddr::V4(a), IpAddr::V4(n)) => {
            let mask = u32::MAX.checked_shl(32 - u32::from(bits)).unwrap_or(0);
            u32::from(a) & mask == u32::from(n) & mask
        }
        (IpAddr::V6(a), IpAddr::V6(n)) => {
            let mask = u128::MAX.checked_shl(128 - u32::from(bits)).unwrap_or(0);
            u128::from(a) & mask == u128::from(n) & mask
        }
        _ => false,
    }
}

impl Allowlist {
    /// An allowlist that matches nothing, the allowlist of an [`Engine`] until
    /// [`with_allowlist`](crate::engine::Engine::with_allowlist) replaces it.
    ///
    /// [`Engine`]: crate::engine::Engine
    ///
    /// ```
    /// use sagiri_core::config::Allowlist;
    ///
    /// let allow = Allowlist::empty();
    /// assert!(!allow.matches("192.0.2.10"));
    /// assert!(!allow.matches("www.example.com"));
    /// assert_eq!(format!("{allow:?}"), format!("{:?}", Allowlist::new(&[])?));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn empty() -> Self {
        Allowlist {
            entries: Vec::new(),
        }
    }

    /// Builds the list from `Config::allow`. An invalid entry is an error naming
    /// `allow[index]`.
    ///
    /// Entries are trimmed. Each entry is one of:
    ///
    /// - a network such as `192.0.2.0/24` or `2001:db8::/32`, covering every address in it;
    /// - a wildcard such as `*.example.com`, covering every name below `example.com` but
    ///   not `example.com` itself. The domain is labels of ASCII letters, digits, `-` and
    ///   `_` joined by dots, at most 251 bytes;
    /// - any other text, covering exactly that value, ignoring ASCII case. An entry that is
    ///   an IP address also covers other spellings of the same address.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Invalid`] with key `allow[index]` and no path, for an entry that is
    /// empty, contains a line break, is a malformed network or wildcard, or is a wildcard
    /// whose domain is longer than 251 bytes (no name below it fits in 253).
    ///
    /// ```
    /// use sagiri_core::config::Allowlist;
    ///
    /// let entries = ["192.0.2.0/24", "*.example.com", "Jane.Doe@example.org"].map(String::from);
    /// let allow = Allowlist::new(&entries)?;
    ///
    /// assert!(allow.matches("192.0.2.10"));
    /// assert!(allow.matches("www.example.com"));
    /// assert!(!allow.matches("example.com"));
    /// assert!(allow.matches("jane.doe@EXAMPLE.org"));
    /// assert!(!allow.matches("198.51.100.7"));
    ///
    /// assert!(Allowlist::new(&["192.0.2.0/33".to_string()]).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(entries: &[String]) -> Result<Self, ConfigError> {
        let mut out = Vec::with_capacity(entries.len());
        for (i, raw) in entries.iter().enumerate() {
            let bad = |reason| ConfigError::invalid(format!("allow[{i}]"), reason);
            let e = raw.trim();
            if e.is_empty() {
                return Err(bad("empty entry"));
            }
            if e.contains(['\n', '\r']) {
                return Err(bad("entry contains a line break"));
            }
            if e.contains('/') {
                let (addr, bits) = parse_network(e).ok_or_else(|| bad("malformed network"))?;
                out.push(Entry::Network(addr, bits));
            } else if let Some(domain) = e.strip_prefix("*.") {
                if !is_hostname(domain) {
                    return Err(bad("malformed wildcard"));
                }
                // A name below the domain has at least one label and a dot more.
                if domain.len() > MAX_WILDCARD_DOMAIN_LEN {
                    return Err(bad("wildcard domain too long"));
                }
                out.push(Entry::Subdomains(format!(
                    ".{}",
                    domain.to_ascii_lowercase()
                )));
            } else {
                out.push(Entry::Exact(e.to_ascii_lowercase(), parse_ip(e)));
            }
        }
        Ok(Allowlist { entries: out })
    }

    /// True if the whole `value` is covered by an entry.
    ///
    /// The comparison ignores ASCII case, a trailing dot of a hostname for wildcards, and
    /// the spelling of an IP address. In a value without `@`, the last `%40` counts as `@`
    /// for an exact entry, so an allowed email address is also kept with its separator
    /// percent-encoded. A wildcard `*.d` covers every hostname of at most
    /// 253 bytes (a trailing dot not counted) that ends in `.d`: a longer value, or one
    /// with anything but labels of ASCII letters, digits, `-` and `_` joined by dots, is
    /// never covered by a wildcard. A network covers a value only if the whole
    /// value is an IP address.
    ///
    /// ```
    /// use sagiri_core::config::Allowlist;
    ///
    /// let allow = Allowlist::new(&["2001:db8::/32".to_string(), "*.example.net".to_string()])?;
    /// assert!(allow.matches("2001:DB8:0:0::1"));
    /// assert!(allow.matches("api.example.net."));
    /// assert!(!allow.matches("example.net"));
    /// assert!(!allow.matches("jane@api.example.net"));
    ///
    /// let allow = Allowlist::new(&["jane@example.net".to_string()])?;
    /// assert!(allow.matches("Jane%40example.net"));
    /// assert!(!Allowlist::empty().matches("api.example.net"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn matches(&self, value: &str) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        let lower = value.to_ascii_lowercase();
        let host = lower.strip_suffix('.').unwrap_or(&lower);
        let ip = parse_ip(value);
        // An email address with its separator written as the percent escape `%40`.
        let at_form = if lower.contains('@') {
            None
        } else {
            lower.rsplit_once("%40").map(|(l, d)| format!("{l}@{d}"))
        };
        self.entries.iter().any(|e| match e {
            Entry::Exact(s, eip) => {
                *s == lower || at_form.as_ref() == Some(s) || (ip.is_some() && ip == *eip)
            }
            Entry::Subdomains(suffix) => {
                host.len() > suffix.len() && host.ends_with(suffix) && is_hostname(host)
            }
            Entry::Network(net, bits) => ip.is_some_and(|a| in_network(a, *net, *bits)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;

    fn load_str(src: &str) -> Result<Config, ConfigError> {
        let dir = tempfile::TempDir::new().unwrap();
        let p = dir.path().join("config.toml");
        fs::write(&p, src).unwrap();
        Config::load(&p)
    }

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let m: HashMap<String, OsString> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), OsString::from(v)))
            .collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(load_str("").unwrap(), Config::default());
        assert!(Config::default().rules.enabled(Kind::Phone));
    }

    #[test]
    fn missing_xdg_file_gives_none() {
        let dir = tempfile::TempDir::new().unwrap();
        let env = env_of(&[("XDG_CONFIG_HOME", dir.path().to_str().unwrap())]);
        assert_eq!(resolve_path(None, &env).unwrap(), None);
    }

    #[test]
    fn no_home_and_no_xdg_means_defaults() {
        assert_eq!(resolve_path(None, &env_of(&[])).unwrap(), None);
    }

    #[test]
    fn error_points_at_the_bad_key() {
        let msg = load_str("terms = [\"ok\"]\n[rules]\nterm = \"Secretco\"\nphone = 5")
            .unwrap_err()
            .to_string();
        assert!(
            msg.contains("line 4") && msg.contains("rules.phone"),
            "{msg}"
        );
        let msg = load_str("terms = [\"ok\"]\n[rules]\nphone = 5")
            .unwrap_err()
            .to_string();
        assert!(
            msg.contains("line 3") && msg.contains("rules.phone"),
            "{msg}"
        );
        assert!(!msg.contains("Secretco"));
    }

    #[test]
    fn example_parses() {
        let c = load_str(
            r#"
# Values that are never replaced.
allow = ["intranet.acme.com", "*.github.com", "10.20.0.0/16", "192.0.2.7"]

# Literal terms that are always replaced.
terms = ["Acme Corp", "Project Falcon"]

# Rules are on unless switched off here.
[rules]
phone = false
"#,
        )
        .unwrap();
        let expected = Config {
            allow: [
                "intranet.acme.com",
                "*.github.com",
                "10.20.0.0/16",
                "192.0.2.7",
            ]
            .map(String::from)
            .to_vec(),
            terms: ["Acme Corp", "Project Falcon"].map(String::from).to_vec(),
            rules: RuleToggles {
                phone: false,
                ..RuleToggles::default()
            },
            identifiers: Identifiers::default(),
            session: SessionConfig::default(),
        };
        assert_eq!(c, expected);
    }

    #[test]
    fn every_toggle_is_accepted() {
        let src: String = std::iter::once("[rules]\n".to_string())
            .chain(Kind::ALL.iter().map(|k| format!("{} = false\n", k.id())))
            .collect();
        let c = load_str(&src).unwrap();
        for k in Kind::ALL {
            assert!(!c.rules.enabled(k), "{k:?}");
        }
    }

    #[test]
    fn structural_errors_name_the_key_and_hide_values() {
        let cases = [
            ("allows = [\"hush1\"]", "unknown key `allows`"),
            ("[rules]\nbogus = true", "unknown key `bogus`"),
            ("terms = \"hush2\"", "terms"),
            ("terms = [\"ok one\", 5]", "terms[1]"),
            ("[rules]\nphone = \"hush3\"", "rules.phone"),
            ("rules = \"hush4\"", "rules"),
        ];
        for (src, key) in cases {
            let msg = load_str(src).unwrap_err().to_string();
            assert!(msg.contains(key), "{msg}");
            assert!(msg.contains("config.toml"), "{msg}");
            assert!(msg.contains("line "), "{msg}");
            assert!(!msg.contains("hush"), "{msg}");
        }
    }

    #[test]
    fn unknown_key_is_named_when_plain() {
        let msg = load_str("term = [\"x\"]").unwrap_err().to_string();
        assert!(
            msg.contains("line 1, column 1: unknown key `term`, expected one of"),
            "{msg}"
        );
        let msg = load_str("terms = [\"ok\"]\nterm = [\"x\"]")
            .unwrap_err()
            .to_string();
        assert!(msg.contains("line 2, column 1"), "{msg}");
        assert!(
            msg.contains(
                "unknown key `term`, expected one of `allow`, `terms`, `rules`, `identifiers`, `session`"
            ),
            "{msg}"
        );
        let msg = load_str("[rules]\nphones = false").unwrap_err().to_string();
        assert!(msg.contains("line 2, column 1"), "{msg}");
        assert!(msg.contains("unknown key `phones`"), "{msg}");
        assert!(msg.contains("`payment_card`"), "{msg}");
        let msg = load_str("[session]\nnotfy = false")
            .unwrap_err()
            .to_string();
        assert!(
            msg.contains(
                "unknown key `notfy`, expected one of `hotkey`, `primary`, `notify`, `tray`"
            ),
            "{msg}"
        );
        let plain = "a".repeat(MAX_SHOWN_KEY_LEN);
        let msg = load_str(&format!("{plain} = 1")).unwrap_err().to_string();
        assert!(msg.contains(&format!("unknown key `{plain}`")), "{msg}");
    }

    #[test]
    fn key_lists_match_the_structs() {
        let serde_message = |src: &str| toml::from_str::<Config>(src).unwrap_err().to_string();
        let rule_ids: Vec<&str> = Kind::ALL.iter().map(|k| k.id()).collect();
        for (src, keys) in [
            ("zz = 1", &TOP_KEYS[..]),
            ("[rules]\nzz = 1", &rule_ids[..]),
            ("[identifiers]\nzz = 1", &IDENTIFIERS_KEYS[..]),
            (
                "[[identifiers.custom]]\nid = \"a\"\npattern = \"######\"\nzz = 1",
                &CUSTOM_KEYS[..],
            ),
            ("[session]\nzz = 1", &SESSION_KEYS[..]),
        ] {
            let msg = serde_message(src);
            let expected = format!("{}\n", key_list(keys));
            assert!(msg.contains(&expected), "{src}: {msg}");
        }
    }

    #[test]
    fn unknown_key_without_a_known_list_or_position() {
        let src = "zz = 1";
        let table = toml::de::DeTable::parse(src).unwrap();
        let top = format!("unknown field `zz`, {}", key_list(&TOP_KEYS));
        // No position: the list is still given, the key is not.
        assert_eq!(
            unknown_key(table.get_ref(), &top, None),
            format!("unknown key, {}", key_list(&TOP_KEYS))
        );
        assert_eq!(
            unknown_key(table.get_ref(), &top, Some(0)),
            format!("unknown key `zz`, {}", key_list(&TOP_KEYS))
        );
        // A list that is none of the fixed ones is not repeated.
        let other = "unknown field `zz`, expected one of `zz`, `hush`";
        assert_eq!(unknown_key(table.get_ref(), other, Some(0)), "unknown key");
    }

    #[test]
    fn unknown_key_is_hidden_when_not_plain() {
        let cases = [
            ("\"Hush Corp\" = 1".to_string(), "Hush", 1),
            ("\"\\u001b[31mHUSH\" = 1".to_string(), "HUSH", 1),
            ("\"Hüsh\" = 1".to_string(), "üsh", 1),
            (format!("{} = 1", "Hush".repeat(10)), "Hush", 1),
            (
                format!("Hush{} = 1", "z".repeat(MAX_SHOWN_KEY_LEN - 3)),
                "Hush",
                1,
            ),
            ("[rules]\n\"Hush Corp\" = true".to_string(), "Hush", 2),
            ("[session]\n\"Hush Corp\" = true".to_string(), "Hush", 2),
        ];
        for (src, part, line) in &cases {
            let msg = load_str(src).unwrap_err().to_string();
            assert!(
                msg.contains(&format!("line {line}, column 1: unknown key, expected")),
                "{msg}"
            );
            assert!(!msg.contains(part), "{msg}");
            assert!(!msg.contains('\u{1b}') && !msg.contains("[31m"), "{msg}");
        }
    }

    #[test]
    fn syntax_error_has_position_and_no_term() {
        let msg = load_str("\nterms = [\"Hushed Corp\" \"x\"]")
            .unwrap_err()
            .to_string();
        assert!(msg.contains("line 2, column 24"), "{msg}");
        assert!(!msg.contains("Hushed"), "{msg}");
        let msg = load_str("terms = [\"Hushed\\q\"]").unwrap_err().to_string();
        assert!(!msg.contains("Hushed"), "{msg}");
    }

    #[test]
    fn resolve_path_order() {
        let dir = tempfile::TempDir::new().unwrap();
        let flag = dir.path().join("flag.toml");
        let envf = dir.path().join("env.toml");
        let xdg = dir.path().join("xdg");
        fs::create_dir_all(xdg.join("sagiri")).unwrap();
        let xdg_file = xdg.join("sagiri/config.toml");
        for f in [&flag, &envf, &xdg_file] {
            fs::write(f, "").unwrap();
        }
        let env = env_of(&[
            ("SAGIRI_CONFIG", envf.to_str().unwrap()),
            ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
            ("HOME", "/nonexistent"),
        ]);
        assert_eq!(resolve_path(Some(&flag), &env).unwrap(), Some(flag.clone()));
        assert_eq!(resolve_path(None, &env).unwrap(), Some(envf.clone()));
        let env = env_of(&[
            ("SAGIRI_CONFIG", ""),
            ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ]);
        assert_eq!(resolve_path(None, &env).unwrap(), Some(xdg_file));
    }

    #[test]
    fn explicit_missing_path_is_an_error_naming_it() {
        let env = env_of(&[("SAGIRI_CONFIG", "/nonexistent/sagiri.toml")]);
        let e = resolve_path(None, &env).unwrap_err();
        assert!(e.to_string().contains("/nonexistent/sagiri.toml"));
        let env = env_of(&[]);
        let e = resolve_path(Some(Path::new("/nonexistent/f.toml")), &env).unwrap_err();
        assert!(e.to_string().contains("/nonexistent/f.toml"));
    }

    #[test]
    fn xdg_unset_empty_or_relative_falls_back_to_home() {
        let home = tempfile::TempDir::new().unwrap();
        let dir = home.path().join(".config/sagiri");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        fs::write(&file, "").unwrap();
        let h = home.path().to_str().unwrap();
        for pairs in [
            vec![("HOME", h)],
            vec![("HOME", h), ("XDG_CONFIG_HOME", "")],
            vec![("HOME", h), ("XDG_CONFIG_HOME", "relative/dir")],
        ] {
            let env = env_of(&pairs);
            assert_eq!(resolve_path(None, &env).unwrap(), Some(file.clone()));
        }
    }

    #[test]
    fn relative_home_gives_no_config_file() {
        for pairs in [
            vec![("HOME", "relhome")],
            vec![("HOME", "relhome"), ("XDG_CONFIG_HOME", "relative/dir")],
        ] {
            let env = env_of(&pairs);
            assert_eq!(resolve_path(None, &env).unwrap(), None, "{pairs:?}");
        }
    }

    #[test]
    fn allowlist_table() {
        let list = |e: &[&str]| {
            Allowlist::new(&e.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
        };
        let exact = list(&["Intranet.Acme.com", "10.0.0.1", "2001:db8::1"]);
        assert!(exact.matches("intranet.acme.com"));
        assert!(exact.matches("INTRANET.ACME.COM"));
        assert!(!exact.matches("acme.com"));
        assert!(exact.matches("010.0.0.1"));
        assert!(exact.matches("2001:DB8:0:0:0:0:0:1"));
        assert!(!exact.matches("10.0.0.2"));

        // `%40` counts as `@` only in a value without `@`, and only the last one.
        let addr = list(&["jane@acme.com", "a@b.com@c.org", "a%40b@c.com"]);
        assert!(addr.matches("Jane%40acme.com"));
        assert!(!addr.matches("jane%2540acme.com"));
        assert!(!addr.matches("a%40b.com@c.org"));
        assert!(addr.matches("a%40b%40c.com"));
        assert!(!list(&["a@b%40c.com"]).matches("a%40b%40c.com"));
        assert!(!list(&["a@b@c.com"]).matches("a%40b%40c.com"));

        let wild = list(&["*.github.com"]);
        assert!(wild.matches("api.github.com"));
        assert!(wild.matches("a.b.github.com"));
        assert!(wild.matches("API.GitHub.com."));
        assert!(!wild.matches("github.com"));
        assert!(!wild.matches("notgithub.com"));

        let net = list(&["10.20.0.0/16", "2001:db8::/32", "0.0.0.0/0"]);
        assert!(net.matches("10.20.3.4"));
        assert!(net.matches("10.21.0.1")); // inside 0.0.0.0/0
        assert!(net.matches("2001:db8:1::5"));
        assert!(!net.matches("2001:db9::1"));
        let net = list(&["10.20.0.0/16", "2001:db8::/32"]);
        assert!(!net.matches("10.21.0.1"));
        assert!(!net.matches("example.com"));
        assert!(!Allowlist::empty().matches("10.0.0.1"));
    }

    #[test]
    fn wildcard_covers_hostnames_only() {
        let wild = Allowlist::new(&["*.github.com".to_string()]).unwrap();
        assert!(wild.matches("api.github.com"));
        assert!(wild.matches("API.GitHub.com."));
        for not in [
            "jane@users.noreply.github.com",
            "https://a.test/?x=api.github.com",
            "https://a.test/#raw.github.com",
            "x=api.github.com",
            "a.test/api.github.com",
            "a.test:api.github.com",
            "a..api.github.com",
            "api.github.com..",
            "b\u{fc}cher.github.com",
        ] {
            assert!(!wild.matches(not), "{not}");
        }
    }

    #[test]
    fn wildcard_covers_dns_length_names_only() {
        let wild = Allowlist::new(&["*.d".to_string()]).unwrap();
        // 253 bytes, the longest DNS name; a trailing dot is not counted.
        let max = format!("{}.d", "a".repeat(251));
        assert_eq!(max.len(), 253);
        assert!(wild.matches(&max));
        assert!(wild.matches(&format!("{max}.")));
        let over = format!("a{max}");
        assert!(!wild.matches(&over));
        assert!(!wild.matches(&format!("{over}.")));
    }

    #[test]
    fn network_covers_addresses_only() {
        let net = Allowlist::new(&["10.20.0.0/16".to_string()]).unwrap();
        assert!(net.matches("10.20.3.4"));
        for not in ["http://10.20.3.4/", "10.20.3.4:80", "user@10.20.3.4"] {
            assert!(!net.matches(not), "{not}");
        }
    }

    #[test]
    fn wildcard_domain_leaves_room_for_a_label() {
        assert!(Allowlist::new(&[format!("*.{}", "d".repeat(251))]).is_ok());
        for len in [252, 253, 254, 400] {
            let domain = "d".repeat(len);
            let e = Allowlist::new(&["ok.example.com".to_string(), format!("*.{domain}")])
                .map(|_| ())
                .unwrap_err()
                .to_string();
            assert!(e.contains("allow[1]"), "{len}: {e}");
            assert!(!e.contains("ddd"), "{len}: {e}");
        }
    }

    #[test]
    fn invalid_allow_entries_are_rejected_with_index() {
        for bad in [
            "",
            "  ",
            "*.",
            "*..x",
            "10.0.0.0/33",
            "10.0.0.0/",
            "x/16",
            "*.a b",
            "*.a..b",
            "*.b\u{fc}cher.de",
        ] {
            let e = Allowlist::new(&["ok.example.com".to_string(), bad.to_string()])
                .map(|_| ())
                .unwrap_err()
                .to_string();
            assert!(e.contains("allow[1]"), "{bad:?}: {e}");
            if bad.trim().len() > 2 {
                assert!(!e.contains(&bad[2..]), "{bad:?}: {e}");
            }
        }
        let e = load_str("allow = [\"*.\"]").unwrap_err().to_string();
        assert!(e.contains("allow[0]") && e.contains("config.toml"), "{e}");
    }

    #[test]
    fn invalid_terms_are_rejected_with_index() {
        let e = load_str("terms = [\"fine\", \"x\"]")
            .unwrap_err()
            .to_string();
        assert!(e.contains("terms[1]") && e.contains("config.toml"), "{e}");
        let e = load_str("terms = [\"a\\nb\"]").unwrap_err().to_string();
        assert!(e.contains("terms[0]"), "{e}");
    }

    #[test]
    fn overlong_term_is_rejected_on_load() {
        let src = format!("terms = [\"{}\"]\n", "a".repeat(1001));
        let e = load_str(&src).unwrap_err().to_string();
        assert!(e.contains("config.toml"), "{e}");
        assert!(e.contains("terms[0]"), "{e}");
        assert!(e.contains("term is longer than 1000 characters"), "{e}");
    }

    #[test]
    fn session_defaults() {
        let c = load_str("").unwrap();
        assert_eq!(c.session.hotkey, None);
        assert_eq!(c.session.primary, PrimaryMode::Off);
        assert!(c.session.notify);
        assert!(c.session.tray);
        assert_eq!(c.session, SessionConfig::default());
    }

    #[test]
    fn session_section_parses() {
        let c = load_str(
            r#"
[session]
hotkey = "ctrl+alt+o"
primary = "mirror"
notify = true
tray = false
"#,
        )
        .unwrap();
        let expected = SessionConfig {
            hotkey: Some("ctrl+alt+o".to_string()),
            primary: PrimaryMode::Mirror,
            notify: true,
            tray: false,
        };
        assert_eq!(c.session, expected);
        let c = load_str("[session]\nnotify = false\nhotkey = \"not checked here\"").unwrap();
        assert!(!c.session.notify);
        assert!(c.session.tray);
        assert_eq!(c.session.hotkey.as_deref(), Some("not checked here"));
        for src in ["session = { notify = false }", "session.notify = false"] {
            assert!(!load_str(src).unwrap().session.notify, "{src}");
        }
    }

    #[test]
    fn session_primary_accepts_all_three_words() {
        for (word, mode) in [
            ("off", PrimaryMode::Off),
            ("mirror", PrimaryMode::Mirror),
            ("watch", PrimaryMode::Watch),
        ] {
            let c = load_str(&format!("[session]\nprimary = \"{word}\"")).unwrap();
            assert_eq!(c.session.primary, mode, "{word}");
        }
    }

    #[test]
    fn unknown_session_key_is_error() {
        let msg = load_str("[session]\nnotify = true\nbogus = true")
            .unwrap_err()
            .to_string();
        assert!(msg.contains("bogus"), "{msg}");
        assert!(msg.contains("config.toml"), "{msg}");
        assert!(msg.contains("line 3, column 1"), "{msg}");
    }

    #[test]
    fn invalid_primary_value_is_error() {
        for src in ["[session]\nprimary = \"on\"", "[session]\nprimary = 1"] {
            let msg = load_str(src).unwrap_err().to_string();
            assert!(
                msg.contains(r#"`session.primary`: expected "off", "mirror" or "watch""#),
                "{msg}"
            );
            assert!(msg.contains("line 2"), "{msg}");
            // `on` itself occurs in "session" and "column"; the quoted value must not.
            assert!(!msg.contains("\"on\"") && !msg.contains("`on`"), "{msg}");
        }
        let msg = load_str("[session]\nprimary = \"hush\"")
            .unwrap_err()
            .to_string();
        assert!(!msg.contains("hush"), "{msg}");
    }

    #[test]
    fn wrong_type_for_hotkey_and_notify_is_error() {
        let cases = [
            (
                "[session]\nhotkey = 5",
                "`session.hotkey`: expected a string",
            ),
            (
                "[session]\nnotify = \"hush\"",
                "`session.notify`: expected a boolean",
            ),
            (
                "[session]\ntray = \"hush\"",
                "`session.tray`: expected a boolean",
            ),
        ];
        for (src, expected) in cases {
            let msg = load_str(src).unwrap_err().to_string();
            assert!(msg.contains(expected), "{msg}");
            assert!(msg.contains("config.toml: line 2"), "{msg}");
            assert!(!msg.contains("hush"), "{msg}");
        }
    }

    #[test]
    fn session_that_is_not_a_table_is_error() {
        for src in [
            "session = \"hush\"",
            "session = []",
            "session = [\"hush\", \"watch\", false]",
            "session = [\"hush\", \"watch\", false, 1]",
            "session = true",
        ] {
            let msg = load_str(src).unwrap_err().to_string();
            assert!(msg.contains("`session`: expected a table"), "{msg}");
            assert!(msg.contains("config.toml: line 1, column 11"), "{msg}");
            assert!(!msg.contains("hush"), "{msg}");
        }
        let msg = load_str("[[session]]\nhotkey = \"hush\"")
            .unwrap_err()
            .to_string();
        assert!(msg.contains("`session`: expected a table"), "{msg}");
        assert!(msg.contains("config.toml: line 1"), "{msg}");
        assert!(!msg.contains("hush"), "{msg}");
    }

    fn assert_rules_not_a_table(src: &str, position: &str) {
        let msg = load_str(src).unwrap_err().to_string();
        assert!(msg.contains("`rules`: expected a table"), "{src}: {msg}");
        assert!(msg.contains(position), "{src}: {msg}");
        assert!(!msg.contains("hush"), "{src}: {msg}");
    }

    #[test]
    fn rules_array_is_error() {
        let nine = format!("rules = [{}false]", "true, ".repeat(8));
        let ten = format!("rules = [{}]", ["true"; 10].join(", "));
        for src in [
            "rules = [false]",
            "rules = []",
            "rules = [false, false]",
            nine.as_str(),
            ten.as_str(),
            "rules = [false, \"hush\"]",
            "rules = [[false]]",
        ] {
            assert_rules_not_a_table(src, "config.toml: line 1, column 9");
        }
    }

    #[test]
    fn rules_scalar_is_error() {
        for src in ["rules = \"hush\"", "rules = true", "rules = 1"] {
            assert_rules_not_a_table(src, "config.toml: line 1, column 9");
        }
    }

    #[test]
    fn rules_array_of_tables_is_error() {
        assert_rules_not_a_table("[[rules]]\nterm = false", "config.toml: line 1");
    }

    #[test]
    fn rules_error_position_is_the_value() {
        let src = "allow = [\"*.example.com\"]\nterms = [\"Acme Corp\"]\nrules = [false]";
        assert_rules_not_a_table(src, "line 3, column 9");
    }

    #[test]
    fn rules_table_forms_parse() {
        let term_off = RuleToggles {
            term: false,
            ..RuleToggles::default()
        };
        for src in [
            "[rules]\nterm = false",
            "rules = { term = false }",
            "rules.term = false",
        ] {
            assert_eq!(load_str(src).unwrap().rules, term_off, "{src}");
        }
        for src in ["[rules]", "rules = {}"] {
            assert_eq!(
                load_str(src).unwrap().rules,
                RuleToggles::default(),
                "{src}"
            );
        }
    }

    #[test]
    fn config_debug_hides_entries() {
        let config = Config {
            allow: vec!["canary.acme-corp.com".into()],
            terms: vec!["CANARY-7f3a".into()],
            rules: RuleToggles {
                phone: false,
                ..RuleToggles::default()
            },
            identifiers: Identifiers {
                enabled: Some(vec!["us_ssn".into(), "ch_ahv".into()]),
                custom: vec![CustomFormat {
                    id: "canary_ident".into(),
                    pattern: "CANARYP-######".into(),
                    ..CustomFormat::default()
                }],
            },
            session: SessionConfig {
                hotkey: Some("ctrl+alt+F7".into()),
                ..SessionConfig::default()
            },
        };
        let out = format!("{config:?}");
        assert!(out.contains("phone: false"), "{out}");
        assert!(out.contains("ctrl+alt+F7"), "{out}");
        assert!(!out.contains("CANARY-7f3a"), "{out}");
        assert!(!out.contains("canary.acme-corp.com"), "{out}");
        assert!(out.contains("allow: 1"), "{out}");
        assert!(out.contains("terms: 1"), "{out}");
        assert!(out.contains("identifiers: Some(2)"), "{out}");
        assert!(!out.contains("us_ssn"), "{out}");
        assert!(out.contains("custom_identifiers: 1"), "{out}");
        assert!(!out.contains("canary_ident"), "{out}");
        assert!(!out.contains("CANARYP"), "{out}");
        let out = format!("{:?}", config.identifiers);
        assert!(out.contains("custom: 1"), "{out}");
        assert!(
            !out.contains("canary_ident") && !out.contains("CANARYP"),
            "{out}"
        );
        let out = format!("{:?}", config.identifiers.custom);
        assert!(
            !out.contains("canary_ident") && !out.contains("CANARYP"),
            "{out}"
        );
    }

    #[test]
    fn identifiers_table_parses() {
        assert_eq!(load_str("").unwrap().identifiers.enabled, None);
        assert_eq!(load_str("[identifiers]").unwrap().identifiers.enabled, None);
        let c = load_str("[identifiers]\nenabled = [\"us_ssn\", \"ch_ahv\"]").unwrap();
        assert_eq!(
            c.identifiers.enabled,
            Some(vec!["us_ssn".to_string(), "ch_ahv".to_string()])
        );
        let c = load_str("identifiers.enabled = []").unwrap();
        assert_eq!(c.identifiers.enabled, Some(Vec::new()));
        assert!(Config::default().rules.identifier);
        assert!(
            !load_str("[rules]\nidentifier = false")
                .unwrap()
                .rules
                .identifier
        );
    }

    #[test]
    fn unknown_identifier_is_rejected_without_its_id() {
        let e = load_str("[identifiers]\nenabled = [\"xx_unknown\"]").unwrap_err();
        assert!(
            matches!(&e, ConfigError::Invalid { key, .. } if key == "identifiers.enabled[0]"),
            "{e:?}"
        );
        let msg = e.to_string();
        assert!(msg.contains("config.toml"), "{msg}");
        assert!(msg.contains("identifiers.enabled[0]"), "{msg}");
        assert!(!msg.contains("xx_unknown"), "{msg}");
    }

    #[test]
    fn custom_identifiers_parse() {
        let c = load_str(
            r#"
[[identifiers.custom]]
id = "acme_employee"
pattern = "EMP-######"
separators = ["-", ""]
checksum = "luhn"
keep = 0
keywords = []

[[identifiers.custom]]
id = "acme_contract"
pattern = "CT ## ####"
"#,
        )
        .unwrap();
        assert_eq!(c.identifiers.enabled, None);
        assert_eq!(
            c.identifiers.custom,
            vec![
                CustomFormat {
                    id: "acme_employee".into(),
                    pattern: "EMP-######".into(),
                    separators: Some(vec!["-".into(), "".into()]),
                    checksum: Some("luhn".into()),
                    keep: 0,
                    keywords: Vec::new(),
                },
                CustomFormat {
                    id: "acme_contract".into(),
                    pattern: "CT ## ####".into(),
                    ..CustomFormat::default()
                },
            ]
        );
        assert!(load_str("").unwrap().identifiers.custom.is_empty());
    }

    #[test]
    fn invalid_custom_identifier_names_the_file_and_key() {
        // One case per field; `IdFormat::parse` has a case per rule.
        let cases = [
            (
                "id = \"Hush\"\npattern = \"######\"",
                "identifiers.custom[0].id",
            ),
            (
                "id = \"x\"\npattern = \"HUSH-#####\"",
                "identifiers.custom[0].pattern",
            ),
            (
                "id = \"x\"\npattern = \"######\"\nseparators = [\"hush\"]",
                "identifiers.custom[0].separators[0]",
            ),
            (
                "id = \"x\"\npattern = \"######\"\nchecksum = \"hush\"",
                "identifiers.custom[0].checksum",
            ),
            (
                "id = \"x\"\npattern = \"######\"\nkeep = 6",
                "identifiers.custom[0].keep",
            ),
            (
                "id = \"x\"\npattern = \"######\"\nkeywords = [\"\"]",
                "identifiers.custom[0].keywords[0]",
            ),
        ];
        for (entry, key) in cases {
            let src = format!("[[identifiers.custom]]\n{entry}\n");
            let e = load_str(&src).unwrap_err();
            assert!(
                matches!(&e, ConfigError::Invalid { key: k, path: Some(_), .. } if k == key),
                "{entry}: {e:?}"
            );
            let msg = e.to_string();
            assert!(msg.contains("config.toml") && msg.contains(key), "{msg}");
            assert!(!msg.to_lowercase().contains("hush"), "{msg}");
        }
        // The second entry repeats the id of the first.
        let src = "[[identifiers.custom]]\nid = \"hush\"\npattern = \"###-###\"\n\
                   [[identifiers.custom]]\nid = \"hush\"\npattern = \"A##-###\"\n";
        let msg = load_str(src).unwrap_err().to_string();
        assert!(msg.contains("identifiers.custom[1].id"), "{msg}");
        assert!(!msg.contains("hush"), "{msg}");
    }

    #[test]
    fn custom_identifiers_structure_errors_name_the_key_and_hide_values() {
        let entry = "[[identifiers.custom]]\nid = \"x\"\npattern = \"######\"\n";
        let cases = [
            (
                "[identifiers]\ncustom = \"hush1\"".to_string(),
                "`identifiers.custom`: expected an array of tables",
            ),
            (
                "[identifiers]\ncustom = [\"hush2\"]".to_string(),
                "`identifiers.custom[0]`: expected a table",
            ),
            (
                format!("{entry}keep = -1"),
                "`identifiers.custom[0].keep`: expected an integer from 0",
            ),
            (
                format!("{entry}keep = \"hush3\""),
                "`identifiers.custom[0].keep`: expected an integer from 0",
            ),
            (
                format!("{entry}separators = \"hush4\""),
                "`identifiers.custom[0].separators`: expected an array of strings",
            ),
            (
                format!(
                    "{entry}\n[[identifiers.custom]]\nid = \"y\"\npattern = \"######\"\nkeywords = [\"ok\", 5]"
                ),
                "`identifiers.custom[1].keywords[1]`: expected a string",
            ),
            (
                format!("{entry}checksum = 5"),
                "`identifiers.custom[0].checksum`: expected a string",
            ),
            (
                format!("{entry}hush5 = 1"),
                "unknown key `hush5`, expected one of `id`, `pattern`",
            ),
            (
                "[[identifiers.custom]]\nid = \"x\"\n".to_string(),
                "`identifiers.custom[0]`: missing key `pattern`",
            ),
            (
                format!("{entry}\n[[identifiers.custom]]\npattern = \"###-###\"\n"),
                "`identifiers.custom[1]`: missing key `id`",
            ),
        ];
        for (src, expected) in cases {
            let msg = load_str(&src).unwrap_err().to_string();
            assert!(msg.contains(expected), "{src}: {msg}");
            assert!(msg.contains("config.toml"), "{msg}");
            if !expected.contains("hush") {
                assert!(!msg.contains("hush"), "{msg}");
            }
        }
    }
    #[test]
    fn identifiers_structure_errors_name_the_key_and_hide_values() {
        let cases = [
            ("identifiers = \"hush1\"", "`identifiers`: expected a table"),
            (
                "identifiers = [\"hush2\"]",
                "`identifiers`: expected a table",
            ),
            (
                "[identifiers]\nenabled = \"hush3\"",
                "`identifiers.enabled`: expected an array of strings",
            ),
            (
                "[identifiers]\nenabled = [\"ch_ahv\", 5]",
                "`identifiers.enabled[1]`: expected a string",
            ),
            (
                "[identifiers]\nhush4 = 1",
                "unknown key `hush4`, expected `enabled` or `custom`",
            ),
        ];
        for (src, expected) in cases {
            let msg = load_str(src).unwrap_err().to_string();
            assert!(msg.contains(expected), "{src}: {msg}");
            assert!(msg.contains("config.toml"), "{msg}");
            if !expected.contains("hush") {
                assert!(!msg.contains("hush"), "{msg}");
            }
        }
    }
}
