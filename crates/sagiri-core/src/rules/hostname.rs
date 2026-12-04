//! Hostname rule and the hostname mapping shared with the URL rule.

use std::net::Ipv4Addr;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::key::Scheme;
use crate::rule::{Context, Kind, Rule};
use crate::rules::ip::{parse_v4_lenient, pseudonymize_v4, v4_never_replaced};

/// Top-level domains that are also common file extensions or identifiers in code. A bare
/// name ending in one of these is not reported. Keep sorted.
const AMBIGUOUS_TLDS: &[&str] = &[
    "ac", "am", "app", "audio", "auto", "bar", "box", "call", "cc", "cf", "city", "cloud",
    "company", "contact", "date", "dev", "email", "events", "foo", "global", "group", "host", "id",
    "in", "info", "int", "java", "la", "link", "live", "map", "md", "media", "mk", "ml", "mov",
    "name", "network", "new", "next", "now", "one", "online", "open", "page", "phone", "pl", "pm",
    "prod", "ps", "pub", "py", "read", "rs", "run", "search", "services", "sh", "site", "so",
    "space", "store", "stream", "style", "support", "swift", "team", "tf", "tools", "top", "video",
    "work", "works", "world", "zip", "zone",
];

/// The top-level domains under which a bare name is not reported, sorted. Not part of the
/// supported API: it exists so that a test can check that `README.md` lists every entry.
///
/// ```
/// use sagiri_core::rules::hostname::ambiguous_tlds;
///
/// assert!(ambiguous_tlds().contains(&"rs"));
/// ```
#[doc(hidden)]
pub fn ambiguous_tlds() -> &'static [&'static str] {
    AMBIGUOUS_TLDS
}

/// Well-known names from code that look like hostnames. Keep sorted, lower case.
const NOT_HOSTNAMES: &[&str] = &[
    "env.local",
    "java.io",
    "java.net",
    "javax.net",
    "kotlin.io",
    "scala.io",
    "std.io",
    "std.net",
    "system.io",
    "system.net",
];

/// Labels that may trail a hostname inside a file name. Keep sorted.
///
/// A name in code followed by one of these is reported as well: `self.data.csv` gives
/// `self.data` as `self.data.log` did before `csv` was added. That is accepted; the
/// ambiguous top-level domains keep most such names out.
const FILE_EXTENSIONS: &[&str] = &[
    "bak", "bz2", "cer", "cfg", "conf", "crt", "csr", "css", "csv", "db", "gz", "htm", "html",
    "ini", "js", "json", "key", "lock", "log", "old", "orig", "p12", "pem", "pfx", "php", "pid",
    "pub", "service", "sock", "sql", "tar", "tgz", "tmp", "toml", "tsv", "txt", "xml", "xz",
    "yaml", "yml", "zip", "zone",
];

/// Words that tools put between a hostname and the extension of a file named after it:
/// the logs of a web server (`acme.com.access.log`, `acme.com-error.log`), the
/// configuration of its TLS site (`acme.com.ssl.conf`) and copies (`acme.com-backup`).
/// None is a top-level domain. Keep sorted.
const FILE_WORDS: &[&str] = &["access", "audit", "backup", "debug", "error", "ssl"];

/// Suffixes of private networks that are not in the public suffix list (`home.arpa` is
/// handled separately because it has two labels).
const INTERNAL_SUFFIXES: &[&str] = &[
    "corp",
    "internal",
    "intranet",
    "lan",
    "local",
    "localdomain",
];

const RESERVED_LAST_LABELS: &[&str] = &["example", "invalid", "localhost", "test"];
const RESERVED_DOMAINS: &[&str] = &["example.com", "example.net", "example.org"];

/// Longest DNS name in bytes, without a trailing dot.
pub(crate) const MAX_NAME_LEN: usize = 253;

const LABEL: &str = r"[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?";

/// A label that may also hold `_` where it may hold `-`: not as its first or last
/// character.
const LABEL_UNDERSCORE: &str = r"[A-Za-z0-9](?:[A-Za-z0-9_-]*[A-Za-z0-9])?";

/// Candidate names under `sagiri/v1`: labels of letters, digits and `-`.
static CHAIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"{LABEL}(?:\.{LABEL})+")).expect("regex"));

/// Candidate names from `sagiri/v2` on: every label but the last may hold `_`. The last
/// label has none, so a name followed by `_` (`acme.com_old`) ends where it ends under
/// `sagiri/v1`.
static CHAIN_UNDERSCORE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?:{LABEL_UNDERSCORE}\.)+{LABEL}")).expect("regex"));

fn in_list(list: &[&str], s: &str) -> bool {
    list.binary_search(&s).is_ok()
}

fn last_label(s: &str) -> &str {
    s.rsplit('.').next().unwrap_or(s)
}

fn ends_with_domain(name: &str, domain: &str) -> bool {
    name == domain
        || name
            .strip_suffix(domain)
            .is_some_and(|head| head.ends_with('.'))
}

/// `name` is lower case, without a trailing dot.
fn is_reserved(name: &str) -> bool {
    RESERVED_LAST_LABELS.contains(&last_label(name))
        || RESERVED_DOMAINS.iter().any(|d| ends_with_domain(name, d))
}

fn has_internal_suffix(name: &str) -> bool {
    INTERNAL_SUFFIXES.contains(&last_label(name)) || ends_with_domain(name, "home.arpa")
}

/// True if the public suffix list knows the suffix of `name` (lower case).
pub(crate) fn has_public_suffix(name: &str) -> bool {
    psl::suffix(name.as_bytes()).is_some_and(|s| s.is_known())
}

/// The suffix of a lower-case, trailing-dot-free name with at least two labels: `home.arpa`,
/// else the public suffix, which for an unknown last label is that label.
fn suffix_of(name: &str) -> &str {
    if ends_with_domain(name, "home.arpa") {
        return "home.arpa";
    }
    let suffix = psl::suffix_str(name).unwrap_or_else(|| last_label(name));
    if ends_with_domain(name, suffix) {
        suffix
    } else {
        last_label(name)
    }
}

/// True if the suffix of `host` is a known entry of the public suffix list or one of the
/// internal suffixes `local`, `internal`, `lan`, `corp`, `intranet`, `localdomain` and
/// `home.arpa`. A single-label host has no suffix.
///
/// The check ignores ASCII case and a trailing dot.
///
/// ```
/// use sagiri_core::rules::hostname::has_known_suffix;
///
/// assert!(has_known_suffix("www.example.com"));
/// assert!(has_known_suffix("WWW.EXAMPLE.ORG."));
/// assert!(!has_known_suffix("notes.txt"));
/// assert!(!has_known_suffix("fileserver"));
/// ```
pub fn has_known_suffix(host: &str) -> bool {
    let lower = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    has_known_suffix_lower(&lower)
}

/// [`has_known_suffix`] for a name that is already lower case and has no trailing dot.
fn has_known_suffix_lower(lower: &str) -> bool {
    lower.contains('.') && (has_internal_suffix(lower) || has_public_suffix(lower))
}

/// Maps a hostname to a fake one. The suffix is kept, every other label is replaced by
/// pseudo-text of the same shape, seeded by the name from that label to the end.
///
/// The kept suffix depends on the scheme of the key. Under `sagiri/v2` it is a known entry
/// of the public suffix list or an internal suffix (see [`has_known_suffix`]); a name
/// without one has every label replaced, the last one included. Under `sagiri/v1` the last
/// label of a name the public suffix list does not know is kept as its suffix.
///
/// The canonical form is the ASCII-lowercase name, so two spellings of one name get the
/// same replacement, each keeping its case and trailing dot. Because each label is seeded
/// by the rest of the name, names that share a parent domain share its replacement.
/// The host is kept if the allowlist of `ctx` covers it, if it is a reserved name
/// (`example.com`, `example.net`, `example.org` and names below them, and names ending in
/// `.example`, `.invalid`, `.localhost` or `.test`), or if it is only a suffix. This is
/// the mapping of [`HostnameRule`], of the host of a URL and of the domain of an email
/// address.
///
/// ```
/// use sagiri_core::rules::hostname::pseudonymize;
/// # use sagiri_core::{engine::Engine, key::Key, pseudo::Pseudonymizer, rules::default_rules};
/// # let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
/// # let engine = Engine::new(Pseudonymizer::new(&key), default_rules());
/// let ctx = engine.context();
///
/// // Reserved names are kept.
/// assert_eq!(pseudonymize("www.example.com", &ctx), "www.example.com");
///
/// let fake = pseudonymize("fileserver", &ctx);
/// assert_ne!(fake, "fileserver");
/// assert_eq!(fake.len(), "fileserver".len());
/// assert_eq!(pseudonymize("FileServer", &ctx).to_lowercase(), fake);
/// ```
///
/// Under `sagiri/v2` a name without a known suffix keeps none of its labels:
///
/// ```
/// use sagiri_core::key::{Key, Scheme};
/// use sagiri_core::rules::hostname::pseudonymize;
/// # use sagiri_core::{engine::Engine, pseudo::Pseudonymizer, rules::default_rules};
/// let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
/// # let engine = Engine::new(Pseudonymizer::new(&key), default_rules());
/// let ctx = engine.context();
///
/// assert!(pseudonymize("www.acme.co.uk", &ctx).ends_with(".co.uk"));
/// assert!(pseudonymize("db01.corp", &ctx).ends_with(".corp"));
/// assert!(!pseudonymize("db01.acme", &ctx).ends_with(".acme"));
/// ```
///
/// Under `sagiri/v2` an IPv4 address written inside a name gets the replacement of the
/// address alone, in the same notation: as the four leading labels (`192.0.2.10.nip.io`),
/// as the four labels before `in-addr.arpa`, reversed (`10.2.0.192.in-addr.arpa`), or as
/// four numbers joined by `-` inside one label (`ip-192-0-2-10.ec2.internal`). The mapped
/// octets have their own number of digits. The other labels, and the rest of a label that
/// holds an address, are replaced as above. An address that the IPv4 rule does not replace
/// (`127.0.0.1`, or one an exact or network entry of the allowlist covers) is kept. Under
/// `sagiri/v1`, and when the engine runs no IPv4 rule (`[rules] ipv4 = false`), such labels
/// are replaced as any other label.
///
/// A label that a wildcard entry of the public suffix list matches is part of the suffix,
/// unless, under `sagiri/v2` with the IPv4 rule running, it holds an address in one of
/// these notations: then it is replaced as above and only the suffix to its right is kept
/// (`ec2-198-51-100-7.compute-1.amazonaws.com` keeps `.compute-1.amazonaws.com`).
///
/// ```
/// use sagiri_core::key::{Key, Scheme};
/// use sagiri_core::rules::{hostname::pseudonymize, ip::pseudonymize_v4};
/// use std::net::Ipv4Addr;
/// # use sagiri_core::{engine::Engine, pseudo::Pseudonymizer, rules::default_rules};
/// let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
/// # let engine = Engine::new(Pseudonymizer::new(&key), default_rules());
/// let ctx = engine.context();
///
/// let fake = pseudonymize_v4(Ipv4Addr::new(192, 0, 2, 10), ctx.pseudo()).to_string();
/// let name = pseudonymize("192.0.2.10.nip.io", &ctx);
/// assert!(name.starts_with(&format!("{fake}.")));
///
/// assert!(pseudonymize("127.0.0.1.nip.io", &ctx).starts_with("127.0.0.1."));
/// ```
pub fn pseudonymize(host: &str, ctx: &Context<'_>) -> String {
    if ctx.is_allowed(host) {
        return host.to_string();
    }
    let (name, dot) = match host.strip_suffix('.') {
        Some(n) => (n, "."),
        None => (host, ""),
    };
    // ASCII lower-casing keeps byte offsets identical to `name`.
    let lower = name.to_ascii_lowercase();
    if is_reserved(&lower) {
        return host.to_string();
    }
    // Under `sagiri/v1` an unknown last label is kept as the suffix. From `sagiri/v2` on
    // only a known suffix is kept; otherwise every label is replaced.
    let keeps_suffix =
        lower.contains('.') && (ctx.scheme() == Scheme::V1 || has_known_suffix_lower(&lower));
    // From `sagiri/v2` on, labels that spell an IPv4 address get the address mapping, if
    // the IPv4 rule runs.
    let addresses = ctx.scheme() != Scheme::V1 && ctx.has_rule(Kind::Ipv4);
    let suffix_len = match keeps_suffix.then(|| suffix_of(&lower)) {
        Some(suffix) if addresses => kept_suffix_len(&lower, suffix),
        Some(suffix) => suffix.len(),
        None => 0,
    };
    let head_end = if suffix_len == 0 {
        name.len()
    } else if suffix_len + 1 >= name.len() {
        // The name is only a suffix.
        return host.to_string();
    } else {
        name.len() - suffix_len - 1
    };
    let mut whole = if addresses {
        address_labels(&lower, name[..head_end].split('.').count(), ctx)
    } else {
        Vec::new()
    };
    let mut out = String::with_capacity(host.len());
    let mut offset = 0;
    for (i, label) in name[..head_end].split('.').enumerate() {
        let seed = &lower[offset..];
        offset += label.len() + 1;
        if let Some(fixed) = whole.get_mut(i).and_then(Option::take) {
            out.push_str(&fixed);
            out.push('.');
            continue;
        }
        let shape = shape_of(label);
        let fake = ctx.pseudo().mimic("hostname", seed.as_bytes(), shape);
        match addresses.then(|| dashed_address(shape)).flatten() {
            Some((range, octets)) => {
                // `mimic` keeps the number of characters, so the address sits at the same
                // character position in `fake` as in `shape`.
                let before = shape[..range.start].chars().count();
                out.extend(fake.chars().take(before));
                match map_octets(octets, ctx) {
                    Some(m) => out.push_str(&format!("{}-{}-{}-{}", m[0], m[1], m[2], m[3])),
                    None => out.push_str(&shape[range.clone()]),
                }
                out.extend(fake.chars().skip(before + range.len()));
            }
            None => out.push_str(&fake),
        }
        out.push('.');
    }
    if suffix_len == 0 {
        out.pop();
    } else {
        out.push_str(&name[head_end + 1..]);
    }
    out.push_str(dot);
    out
}

/// A label without the `xn--` of an internationalized label: the part that is replaced
/// with pseudo-text of the same shape.
fn shape_of(label: &str) -> &str {
    match label.get(..4) {
        Some(p) if p.eq_ignore_ascii_case("xn--") => &label[4..],
        _ => label,
    }
}

/// The length of the suffix that is kept of the lower-cased name `lower`, whose suffix is
/// `suffix`, when labels that spell an IPv4 address get the address mapping.
///
/// That is `suffix`, unless a wildcard entry of the public suffix list
/// (`*.compute-1.amazonaws.com`) matches its first label and that label holds an address:
/// as four numbers joined by `-` (`ec2-198-51-100-7`), or as the last of the four leading
/// labels of the name (the `7` of `198.51.100.7.compute-1.amazonaws.com`). Then the label
/// is not kept, and the suffix is the rest (`compute-1.amazonaws.com`).
fn kept_suffix_len(lower: &str, suffix: &str) -> usize {
    let Some((first, parent)) = suffix.split_once('.') else {
        return suffix.len();
    };
    if !is_wildcard_parent(parent) {
        return suffix.len();
    }
    let head = &lower[..lower.len() - suffix.len()];
    let leading = || {
        let labels: Vec<&str> = head.split_terminator('.').collect();
        labels.len() == 3 && parse_octets(&[labels[0], labels[1], labels[2], first]).is_some()
    };
    if dashed_address(shape_of(first)).is_some() || leading() {
        parent.len()
    } else {
        suffix.len()
    }
}

/// True if the public suffix list has a wildcard entry `*.{parent}`, for a lower-case
/// `parent`.
fn is_wildcard_parent(parent: &str) -> bool {
    // A wildcard entry matches any label, also `_`, which no entry spells out.
    let probe = format!("_.{parent}");
    psl::suffix(probe.as_bytes()).is_some_and(|s| s.is_known() && s.as_bytes().len() == probe.len())
}

/// True for a label that a name in code cannot hold, or rarely does: one with a `-` or a
/// digit.
fn has_dash_or_digit(label: &str) -> bool {
    label.bytes().any(|b| b == b'-' || b.is_ascii_digit())
}

/// True if the public suffix of the lower-case, trailing-dot-free name `lower` is matched
/// by a wildcard entry with at least two labels right of the `*` (`*.run.app`) and the
/// label that the `*` matches holds a `-` or a digit, such as `ec2-198-51-100-7.run.app`
/// or `my-svc-4f2a.run.app`. Such a name is unlikely to be code, so from `sagiri/v2` on it
/// is reported also under an ambiguous top-level domain. A name whose wildcard label has
/// neither (`myapp.run.app`, `steps.build.run`) can be a path in code and is not.
fn under_multi_label_wildcard(lower: &str) -> bool {
    psl::suffix_str(lower)
        .and_then(|suffix| suffix.split_once('.'))
        .is_some_and(|(label, parent)| {
            has_dash_or_digit(label) && parent.contains('.') && is_wildcard_parent(parent)
        })
}

/// The octets of four parts that are each a decimal number from 0 to 255 with one to three
/// digits, as the IPv4 rule reads them (leading zeros are decimal). No part holds a `.`.
fn parse_octets(parts: &[&str]) -> Option<[u8; 4]> {
    if parts.len() != 4 {
        return None;
    }
    parse_v4_lenient(&parts.join(".")).map(|a| a.octets())
}

/// The octets of the replacement of the address `octets`, as the IPv4 rule gives it, or
/// `None` if that rule keeps the address: it is never replaced or the allowlist covers it.
fn map_octets(octets: [u8; 4], ctx: &Context<'_>) -> Option<[u8; 4]> {
    let addr = Ipv4Addr::from(octets);
    if v4_never_replaced(addr) || ctx.is_allowed(&addr.to_string()) {
        return None;
    }
    Some(pseudonymize_v4(addr, ctx.pseudo()).octets())
}

/// The replacements of the whole labels of a name that spell an IPv4 address, one slot per
/// label of the head (the `head_count` labels left of the kept suffix); the other slots are
/// `None`. `lower` is the lower-cased name without a trailing dot.
///
/// Two notations: the four labels before `in-addr.arpa`, reversed, and else the four
/// leading labels. A kept address keeps its labels as written.
fn address_labels(lower: &str, head_count: usize, ctx: &Context<'_>) -> Vec<Option<String>> {
    let all: Vec<&str> = lower.split('.').collect();
    let mut out = vec![None; head_count];
    let n = all.len();
    let reverse = (n >= 6 && ends_with_domain(lower, "in-addr.arpa"))
        .then(|| n - 6)
        .filter(|&first| first + 4 <= head_count)
        .and_then(|first| {
            let mut octets = parse_octets(&all[first..first + 4])?;
            octets.reverse();
            Some((first, octets, true))
        });
    let leading = || {
        (head_count >= 4)
            .then(|| parse_octets(&all[..4]))
            .flatten()
            .map(|octets| (0, octets, false))
    };
    let Some((first, octets, reversed)) = reverse.or_else(leading) else {
        return out;
    };
    let labels: Vec<String> = match map_octets(octets, ctx) {
        Some(mut mapped) => {
            if reversed {
                mapped.reverse();
            }
            mapped.iter().map(u8::to_string).collect()
        }
        None => all[first..first + 4]
            .iter()
            .map(|l| l.to_string())
            .collect(),
    };
    for (slot, label) in out[first..first + 4].iter_mut().zip(labels) {
        *slot = Some(label);
    }
    out
}

/// The first IPv4 address inside one label written as four numbers joined by `-`: its
/// byte range in `label` and its octets. Each number is a whole part of the label between
/// its start, its end and single `-`: `node-10-20-30-40` holds one, `v1-2-3-4-rc1` none.
/// A `_` ends a part as a `-` does, but does not join the numbers: `ip_10-20-30-40` holds
/// one, `ip_10_20_30_40` none.
fn dashed_address(label: &str) -> Option<(Range<usize>, [u8; 4])> {
    // (start, part, the separator before it).
    let mut parts = Vec::new();
    let mut start = 0;
    let mut sep = None;
    for part in label.split(['-', '_']) {
        parts.push((start, part, sep));
        sep = label[start + part.len()..].chars().next();
        start += part.len() + 1;
    }
    parts.windows(4).find_map(|w| {
        if w[1..].iter().any(|&(_, _, sep)| sep != Some('-')) {
            return None;
        }
        let texts: Vec<&str> = w.iter().map(|&(_, p, _)| p).collect();
        let octets = parse_octets(&texts)?;
        Some((w[0].0..w[3].0 + w[3].1.len(), octets))
    })
}

/// Detects and replaces bare hostnames.
///
/// Reports a name of at least two labels with a known suffix (see [`has_known_suffix`])
/// and replaces it with [`pseudonymize`]. Names that are common in code, such as
/// `std.io`, reserved names such as `example.com`, and names whose last label is also a
/// common file extension or identifier, such as `.rs` or `.py`, are left alone. Under
/// `sagiri/v2` a name under such a last label is reported after all when its public
/// suffix is a wildcard entry with at least two labels and the label the `*` matches
/// holds a `-` or a digit (`ec2-198-51-100-7.run.app`).
///
/// A file-name tail after a name is not part of the range: a file extension, a number
/// after one, a word such as `access` before one (`acme.com.access.log`), or a `-` and a
/// number, date, extension or such a word (`acme.com-2024-01-01`). A name that remains
/// after a tail is cut needs a suffix in the public suffix list. A percent escape or one
/// of the escapes `\n`, `\t` and `\r` directly before a name is a boundary.
///
/// For a key under `sagiri/v2` a label other than the last may hold `_` (see
/// [`Rule::detect_for`]); [`Rule::detect`] is the detection of `sagiri/v1`, where a name
/// starts after a `_`.
///
/// ```
/// use sagiri_core::key::Scheme;
/// use sagiri_core::rule::Rule;
/// use sagiri_core::rules::hostname::HostnameRule;
///
/// let text = "my_build.acme-corp.com";
/// assert_eq!(HostnameRule.detect(text), vec![3..text.len()]);
/// // The range of `sagiri/v1` comes too; the engine keeps the longer one.
/// assert!(HostnameRule.detect_for(text, Scheme::V2).contains(&(0..text.len())));
/// assert!(HostnameRule.detect_for("std::net_util.io", Scheme::V2).is_empty());
/// ```
pub struct HostnameRule;

/// The length of the escape that `text[start..]` continues, if any: 1 for the `n`, `t` or
/// `r` of a backslash escape (`\n`, `\t`, `\r`), else 0. The backslash is the byte before
/// `start`. Such an escape before a name is a boundary, as a percent escape is.
pub(crate) fn backslash_escape_len(text: &str, start: usize) -> usize {
    let b = text.as_bytes();
    let escaped = start > 0
        && b[start - 1] == b'\\'
        && b.get(start)
            .is_some_and(|c| matches!(c, b'n' | b't' | b'r'));
    usize::from(escaped)
}

/// Candidate chains as (start, end, starts right after an escape). A `%XX` escape or one
/// of the backslash escapes `\n`, `\t` and `\r` directly before a chain is a boundary: the
/// chain starts after it.
fn chains(text: &str, chain: &Regex) -> Vec<(usize, usize, bool)> {
    let mut out = Vec::new();
    for m in chain.find_iter(text) {
        let (start, end) = (m.start(), m.end());
        let percent = start > 0
            && text.as_bytes()[start - 1] == b'%'
            && m.as_str().as_bytes()[..2].iter().all(u8::is_ascii_hexdigit);
        let skip = if percent {
            2
        } else {
            backslash_escape_len(text, start)
        };
        if skip > 0 {
            if let Some(sub) = chain.find(&text[start + skip..end]) {
                out.push((start + skip + sub.start(), end, sub.start() == 0));
            }
        } else {
            out.push((start, end, false));
        }
    }
    out
}

/// How far past the start of a part of a candidate a cut is tried: the longest name, and
/// room for a tail that [`shorten`] drops (`.tar.gz`, `.access.log`).
const CUT_WINDOW: usize = MAX_NAME_LEN + 64;

/// The positions in `text[start..end]`, a candidate, right before the first `_` of a
/// label, ascending, where the part of the label before the `_` can end a name or a tail
/// that [`shorten`] drops: it ends in a letter or a digit, and [`may_end_a_name`] holds for
/// the candidate up to it. The other positions cannot end a name.
fn underscore_cuts(text: &str, start: usize, end: usize) -> Vec<usize> {
    let b = text.as_bytes();
    let mut cuts = Vec::new();
    let mut label_start = start;
    let mut seen = false;
    for i in start..end {
        match b[i] {
            b'.' => {
                label_start = i + 1;
                seen = false;
            }
            b'_' if !seen => {
                seen = true;
                if i > label_start
                    && b[i - 1].is_ascii_alphanumeric()
                    && may_end_a_name(&text[start..i], i - label_start)
                {
                    cuts.push(i);
                }
            }
            _ => {}
        }
    }
    cuts
}

/// False for a candidate `chain`, whose last label is `last_len` bytes long, that no name
/// and no droppable tail can end in: one whose last label is a single letter, or an
/// ambiguous top-level domain that does not end a name under a wildcard entry with at least
/// two labels (see [`under_multi_label_wildcard`]). Only a cheap filter before
/// [`name_in_chain`]; it is used from `sagiri/v2` on only.
fn may_end_a_name(chain: &str, last_len: usize) -> bool {
    let last = &chain[chain.len() - last_len..];
    let tail = last.contains('-')
        || is_file_extension(last)
        || is_file_word(last)
        || last.bytes().all(|b| b.is_ascii_digit());
    if tail {
        return true;
    }
    if !is_alpha_label(last) {
        return false;
    }
    if !in_list(AMBIGUOUS_TLDS, &last.to_ascii_lowercase()) {
        return true;
    }
    // Only the end of the chain, a name at most: the candidate is ASCII, and the check
    // stays bounded however long the chain is.
    let tail = &chain[chain.len().saturating_sub(MAX_NAME_LEN)..];
    // The wildcard label is left of at least two labels and holds a `-` or a digit: a
    // cheap test before the copy and the lookup.
    let mut right = tail.rsplitn(3, '.');
    let head = right.nth(2);
    head.is_some_and(has_dash_or_digit) && under_multi_label_wildcard(&tail.to_ascii_lowercase())
}

/// True if `before` ends in `::` after a letter, a digit or `_`.
fn after_path_separator(before: &str) -> bool {
    before
        .strip_suffix("::")
        .and_then(|b| b.chars().next_back())
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// True for a name with the shape of a path in code: two labels, a `_` in the first, no
/// `_` in the second and no `-` (`net_util.io`, `my_module.py`).
fn has_code_shape(name: &str) -> bool {
    name.split_once('.').is_some_and(|(first, last)| {
        first.contains('_') && !last.contains(['.', '_']) && !name.contains('-')
    })
}

fn is_alpha_label(label: &str) -> bool {
    label.len() >= 2 && label.bytes().all(|b| b.is_ascii_alphabetic())
}

/// Whether the (possibly shortened) chain is reported as a hostname. `lower` is the
/// chain in lower case, at most [`MAX_NAME_LEN`] bytes and without a trailing dot.
///
/// A name under an ambiguous top-level domain is not reported, except from `sagiri/v2` on
/// where [`under_multi_label_wildcard`] holds for it (`ec2-198-51-100-7.run.app`).
fn accepted(lower: &str, shortened: bool, followed_by_paren: bool, scheme: Scheme) -> bool {
    let last = last_label(lower);
    is_alpha_label(last)
        && if shortened {
            has_public_suffix(lower)
        } else {
            has_known_suffix_lower(lower)
        }
        && (!in_list(AMBIGUOUS_TLDS, last)
            || (scheme != Scheme::V1 && under_multi_label_wildcard(lower)))
        && !in_list(NOT_HOSTNAMES, lower)
        && !is_reserved(lower)
        && (shortened || !followed_by_paren)
}

fn is_file_extension(label: &str) -> bool {
    FILE_EXTENSIONS
        .iter()
        .any(|e| e.eq_ignore_ascii_case(label))
}

/// True if `tail`, what follows the first `-` of a last label, is a file extension
/// (`old`), a number or a date (`0001`, `2024-01-01`) or one of [`FILE_WORDS`]: what a
/// `-` cut may remove.
fn is_tail_word(tail: &str) -> bool {
    is_file_extension(tail)
        || is_file_word(tail)
        || (tail.starts_with(|c: char| c.is_ascii_digit())
            && tail.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
}

fn is_file_word(label: &str) -> bool {
    FILE_WORDS.iter().any(|w| w.eq_ignore_ascii_case(label))
}

/// Shortens a chain of labels from its end until `accept` takes it, and returns the
/// length of the accepted prefix of `chain`. `accept` gets the candidate and whether it
/// is shorter than `chain`; the candidates get shorter with each call.
///
/// `accept` should take a shortened candidate only if it has a public suffix: the steps
/// below do not check the suffix, so that check is what keeps `settings.local.json` and
/// `printer.local-old` out.
///
/// Steps, tried on each candidate in turn:
///
/// - A last label with a `-` is cut at its first `-` if the part after it is a number
///   or a date (`com-0001`,
///   `com-2024-01-01`), a file extension or one of [`FILE_WORDS`] (`com-old`,
///   `com-access`). That cut candidate is the last one tried.
/// - A last label that is a file extension (`log`) is dropped, and so is a number after
///   an extension (`1` in `acme.com.log.1`), but not a number on its own: `self.data.0`
///   is a tuple field.
/// - Once per chain, and only after an extension was dropped, a last label
///   that is one of [`FILE_WORDS`] is dropped (`access` in `acme.com.access.log`).
///
/// `words`: whether the `-` cut and the word drop are tried at all.
///
/// A label is dropped only while at least two labels stay.
pub(crate) fn shorten(
    chain: &str,
    words: bool,
    mut accept: impl FnMut(&str, bool) -> bool,
) -> Option<usize> {
    let mut cand = chain;
    let mut shortened = false;
    let mut extension_dropped = false;
    let mut word_dropped = false;
    loop {
        if accept(cand, shortened) {
            return Some(cand.len());
        }
        let (head, last) = cand.rsplit_once('.')?;
        if words
            && let Some((left, tail)) = last.split_once('-')
            && !left.is_empty()
            && is_tail_word(tail)
        {
            let cut = &cand[..head.len() + 1 + left.len()];
            return accept(cut, true).then_some(cut.len());
        }
        if !head.contains('.') {
            return None;
        }
        let rotated =
            last.bytes().all(|b| b.is_ascii_digit()) && is_file_extension(last_label(head));
        if is_file_extension(last) || rotated {
            extension_dropped = true;
        } else if words && extension_dropped && !word_dropped && is_file_word(last) {
            word_dropped = true;
        } else {
            return None;
        }
        cand = head;
        shortened = true;
    }
}

/// The name that the candidate `text[start..end]` holds, if any: the candidate or, for a
/// file name, the part of it before the tail (see [`shorten`]). `after_escape`: the
/// candidate starts right after an escape, so a letter before it is no boundary.
fn name_in_chain(
    text: &str,
    start: usize,
    end: usize,
    after_escape: bool,
    scheme: Scheme,
) -> Option<Range<usize>> {
    if !after_escape
        && text[..start]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
    {
        return None;
    }
    let after = text[end..].chars().next();
    if after.is_some_and(char::is_alphanumeric) {
        return None;
    }
    let chain = &text[start..end];
    if chain.split('.').any(|l| l.len() > 63) {
        return None;
    }
    let paren = after == Some('(');
    // Lower-cased once, when the candidate is first short enough to be a name.
    let mut lower: Option<String> = None;
    // A word is not dropped before `(`: `self.data.error(x)` is code.
    let len = shorten(chain, !paren, |cand, shortened| {
        if cand.len() > MAX_NAME_LEN {
            return false;
        }
        let l = lower.get_or_insert_with(|| cand.to_ascii_lowercase());
        accepted(&l[..cand.len()], shortened, paren, scheme)
    })?;
    Some(start..start + len)
}

impl Rule for HostnameRule {
    fn kind(&self) -> Kind {
        Kind::Hostname
    }

    fn detect(&self, text: &str) -> Vec<Range<usize>> {
        self.detect_for(text, Scheme::V1)
    }

    /// From `sagiri/v2` on, a label left of the last may hold `_` where it may hold `-`.
    ///
    /// A candidate with a `_` is read from the left in parts. A part is the longest name
    /// that starts at the start of the part and ends at the end of the candidate or right
    /// before the first `_` of a label (`build.acme-corp.com` in
    /// `build.acme-corp.com_backup.tar.gz`); the next part starts at the next letter or
    /// digit after that `_`. Where no such name starts, the rest of the candidate has no
    /// more parts.
    ///
    /// A name right after `::` that follows a letter, a digit or `_`, with two labels, a
    /// `_` only in the first and no `-` (`std::net_util.io`), is a path in code and not
    /// reported. Every other range that [`detect`](Rule::detect) reports is reported as
    /// well, so that the engine falls back to it where a longer name overlaps the value of
    /// another rule (`a::b_acme.com`, where `a::b` is an IPv6 address) or has no part.
    fn detect_for(&self, text: &str, scheme: Scheme) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        for (start, end, after_escape) in chains(text, &CHAIN) {
            out.extend(name_in_chain(text, start, end, after_escape, scheme));
        }
        if scheme == Scheme::V1 {
            return out;
        }
        // Names of code, in text order.
        let mut code: Vec<Range<usize>> = Vec::new();
        for (start, end, after_escape) in chains(text, &CHAIN_UNDERSCORE) {
            if !text[start..end].contains('_') {
                // The same candidate as under `sagiri/v1`, already looked at.
                continue;
            }
            let cuts = underscore_cuts(text, start, end);
            let (mut part, mut escape) = (start, after_escape);
            loop {
                // The end of the candidate, then the cuts, longest first. Past the first
                // part only within the window, so that each part costs at most the
                // window and the parts move forward.
                let lo = cuts.partition_point(|&c| c <= part);
                let hi = cuts.partition_point(|&c| c <= part + CUT_WINDOW);
                let whole = (part == start || end - part <= CUT_WINDOW).then_some(end);
                let found = whole
                    .into_iter()
                    .chain(cuts[lo..hi].iter().rev().copied())
                    .find_map(|e| Some((name_in_chain(text, part, e, escape, scheme)?, e)));
                let Some((name, e)) = found else {
                    break;
                };
                if after_path_separator(&text[..name.start]) && has_code_shape(&text[name.clone()])
                {
                    code.push(name);
                } else {
                    out.push(name);
                }
                match text[e..end].find(|c: char| c.is_ascii_alphanumeric()) {
                    Some(i) => (part, escape) = (e + i, false),
                    None => break,
                }
            }
        }
        if !code.is_empty() {
            // Nothing inside a name of code is reported, also not what `detect` reports.
            out.retain(|r| {
                let i = code.partition_point(|c| c.end <= r.start);
                code.get(i).is_none_or(|c| r.end <= c.start)
            });
        }
        out
    }

    fn replace(&self, original: &str, ctx: &Context<'_>) -> String {
        pseudonymize(original, ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::key::Key;
    use crate::pseudo::Pseudonymizer;
    use crate::rules::ip::Ipv4Rule;

    fn engine() -> Engine {
        let mut b = [0u8; 32];
        for (i, x) in b.iter_mut().enumerate() {
            *x = i as u8;
        }
        Engine::new(
            Pseudonymizer::new(&Key::from_bytes(b)),
            vec![Box::new(HostnameRule)],
        )
    }

    fn map(host: &str) -> String {
        let e = engine();
        pseudonymize(host, &e.context())
    }

    fn found(text: &str) -> Vec<&str> {
        HostnameRule
            .detect(text)
            .into_iter()
            .map(|r| &text[r])
            .collect()
    }

    #[test]
    fn lists_are_sorted() {
        for list in [
            AMBIGUOUS_TLDS,
            NOT_HOSTNAMES,
            FILE_EXTENSIONS,
            FILE_WORDS,
            INTERNAL_SUFFIXES,
        ] {
            assert!(list.windows(2).all(|w| w[0] < w[1]));
        }
    }

    #[test]
    fn hierarchy_shares_parent_mapping() {
        let a = map("git.acme.com");
        let c = map("www.acme.com");
        let b = map("acme.com");
        let (la, ra) = a.split_once('.').unwrap();
        let (lc, rc) = c.split_once('.').unwrap();
        assert_eq!(ra, b);
        assert_eq!(rc, b);
        assert_ne!(la, lc);
        assert!(b.ends_with(".com") && b != "acme.com");
    }

    /// Under `sagiri/v2`, with the IPv4 rule running as by default.
    fn map_v2(host: &str) -> String {
        let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
        let e = Engine::new(
            Pseudonymizer::new(&key),
            vec![Box::new(HostnameRule), Box::new(Ipv4Rule)],
        );
        pseudonymize(host, &e.context())
    }

    fn same_shape(a: &str, b: &str) -> bool {
        a.len() == b.len()
            && a.bytes().zip(b.bytes()).all(|(x, y)| {
                (x == y && !x.is_ascii_alphanumeric())
                    || (x.is_ascii_lowercase() && y.is_ascii_lowercase())
                    || (x.is_ascii_uppercase() && y.is_ascii_uppercase())
                    || (x.is_ascii_digit() && y.is_ascii_digit())
            })
    }

    #[test]
    fn unknown_last_label_is_kept_under_v1() {
        let out = map("payments.acme-prod");
        assert!(out.ends_with(".acme-prod"), "{out}");
        assert!(!out.starts_with("payments."), "{out}");
    }

    #[test]
    fn unknown_last_label_is_replaced_under_v2() {
        for host in [
            "payments.acme-prod",
            "db01.acme",
            "jenkins.office.acme",
            "Jenkins.Office.ACME.",
        ] {
            let out = map_v2(host);
            assert!(same_shape(host, &out), "{host} -> {out}");
            let lower = host.to_ascii_lowercase();
            let fake = out.to_ascii_lowercase();
            for label in lower.trim_end_matches('.').split('.') {
                assert!(!fake.split('.').any(|l| l == label), "{host} -> {out}");
            }
        }
        // Labels left of the last keep their seed: the parent domain shares its mapping.
        let child = map_v2("jenkins.office.acme");
        assert_eq!(child.split_once('.').unwrap().1, map_v2("office.acme"));
        // Case and a trailing dot do not change the mapping.
        assert_eq!(
            map_v2("Jenkins.Office.ACME.").to_ascii_lowercase(),
            format!("{child}.")
        );
    }

    /// Each label is seeded by itself and everything to its right in the original, the
    /// same seed as under `sagiri/v1`, so only the formerly kept last label is new.
    #[test]
    fn labels_keep_their_seed_under_v2() {
        let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
        let p = Pseudonymizer::new(&key);
        let want = format!(
            "{}.{}",
            p.mimic("hostname", b"payments.acme-prod", "payments"),
            p.mimic("hostname", b"acme-prod", "acme-prod"),
        );
        assert_eq!(map_v2("payments.acme-prod"), want);
        // The first label has the seed it has under `sagiri/v1`.
        let p1 = Pseudonymizer::new(&Key::from_bytes(std::array::from_fn(|i| i as u8)));
        let v1_first = p1.mimic("hostname", b"payments.acme-prod", "payments");
        assert_eq!(map("payments.acme-prod"), format!("{v1_first}.acme-prod"));
    }

    fn key_v2() -> Key {
        Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2)
    }

    fn mapped_v2(addr: &str) -> Ipv4Addr {
        pseudonymize_v4(addr.parse().unwrap(), &Pseudonymizer::new(&key_v2()))
    }

    /// The address written in `name` in one of the three notations, read without the
    /// parser under test: the output writes octets in canonical form, which the strict
    /// parser of the standard library reads.
    fn read_back_or_none(name: &str) -> Option<Ipv4Addr> {
        let labels: Vec<&str> = name.split('.').collect();
        let strict = |parts: &[&str]| parts.join(".").parse::<Ipv4Addr>().ok();
        if name.ends_with(".in-addr.arpa")
            && labels.len() == 6
            && let Some(addr) = strict(&labels[..4])
        {
            let mut octets = addr.octets();
            octets.reverse();
            return Some(Ipv4Addr::from(octets));
        }
        if let Some(addr) = labels.get(..4).and_then(strict) {
            return Some(addr);
        }
        let parts: Vec<&str> = labels[0].split(['-', '_']).collect();
        parts.windows(4).find_map(strict)
    }

    fn read_back(name: &str) -> Ipv4Addr {
        read_back_or_none(name).unwrap()
    }

    #[test]
    fn address_in_name_maps_like_the_bare_address() {
        for (name, addr) in [
            ("10.20.30.40.nip.io", "10.20.30.40"),
            ("192.0.2.10.nip.io", "192.0.2.10"),
            ("010.020.030.040.nip.io", "10.20.30.40"),
            ("1.2.3.4.5.acme-corp.com", "1.2.3.4"),
            ("40.30.20.10.in-addr.arpa", "10.20.30.40"),
            ("10.2.0.192.in-addr.arpa", "192.0.2.10"),
            ("ip-10-20-30-40.ec2.internal", "10.20.30.40"),
            ("ip-192-0-2-10.eu.compute.internal", "192.0.2.10"),
            ("node-10-20-30-40.acme-corp.com", "10.20.30.40"),
            ("ip-10-192-255-10-2.ec2.internal", "10.192.255.10"),
            ("10-20-30-40-db.acme-corp.com", "10.20.30.40"),
            ("ip_10-20-30-40.ec2.internal", "10.20.30.40"),
            ("my_build-10-20-30-40.acme-corp.com", "10.20.30.40"),
        ] {
            let out = map_v2(name);
            assert_eq!(read_back(&out), mapped_v2(addr), "{name} -> {out}");
            assert_eq!(out.split('.').count(), name.split('.').count(), "{out}");
        }
        // The other labels keep their seed: the parent of the address labels is mapped as
        // the parent alone.
        let out = map_v2("10.20.30.40.nip.io");
        assert_eq!(out.splitn(5, '.').nth(4).unwrap(), map_v2("nip.io"));
        let mut reversed = mapped_v2("10.20.30.40").octets();
        reversed.reverse();
        assert_eq!(
            map_v2("40.30.20.10.in-addr.arpa"),
            format!("{}.in-addr.arpa", Ipv4Addr::from(reversed))
        );
        // In a dashed label the rest of the label is replaced with the seed of the label,
        // and the labels to its right are mapped as for any name.
        let out = map_v2("ip-10-20-30-40.ec2.internal");
        let (first, rest) = out.split_once('.').unwrap();
        assert_eq!(rest, map_v2("ec2.internal"));
        let fake = Pseudonymizer::new(&key_v2()).mimic(
            "hostname",
            b"ip-10-20-30-40.ec2.internal",
            "ip-10-20-30-40",
        );
        let [a, b, c, d] = mapped_v2("10.20.30.40").octets();
        assert_eq!(first, format!("{}-{a}-{b}-{c}-{d}", &fake[..2]));
        assert!(!first.starts_with("ip-"), "{out}");
        // Case and a trailing dot do not change the mapping.
        assert_eq!(
            map_v2("IP-10-20-30-40.EC2.Internal.").to_ascii_lowercase(),
            format!("{out}.")
        );
    }

    /// Literal outputs under the test key, independent of any parser: the address
    /// `10.20.30.40` maps to `10.93.8.18` (golden vector of `sagiri/v2`).
    #[test]
    fn address_in_name_literal_outputs() {
        assert_eq!(mapped_v2("10.20.30.40"), Ipv4Addr::new(10, 93, 8, 18));
        for (name, want) in [
            ("10.20.30.40.nip.io", "10.93.8.18.imu.io"),
            ("010.020.030.040.nip.io", "10.93.8.18.imu.io"),
            ("40.30.20.10.in-addr.arpa", "18.8.93.10.in-addr.arpa"),
            ("ip-10-20-30-40.ec2.internal", "ug-10-93-8-18.er7.internal"),
            (
                "ec2-198-51-100-7.compute-1.amazonaws.com",
                "me9-37-128-80-39.compute-1.amazonaws.com",
            ),
            (
                "IP-10-20-30-40.EC2.Internal.",
                "UG-10-93-8-18.ER7.Internal.",
            ),
        ] {
            assert_eq!(map_v2(name), want, "{name}");
        }
    }

    /// `*.compute-1.amazonaws.com` makes `ec2-198-51-100-7.compute-1.amazonaws.com` a
    /// public suffix. Under `sagiri/v2` a label that a wildcard entry matches and that holds
    /// an address is not kept: the address is mapped, the rest of the label is replaced and
    /// the suffix to its right is kept.
    #[test]
    fn address_under_wildcard_suffix() {
        let name = "ec2-198-51-100-7.compute-1.amazonaws.com";
        assert!(psl::suffix_str(name) == Some(name), "a public suffix");
        let out = map_v2(name);
        let (first, rest) = out.split_once('.').unwrap();
        assert_eq!(rest, "compute-1.amazonaws.com", "{out}");
        let fake =
            Pseudonymizer::new(&key_v2()).mimic("hostname", name.as_bytes(), "ec2-198-51-100-7");
        let [a, b, c, d] = mapped_v2("198.51.100.7").octets();
        assert_eq!(first, format!("{}-{a}-{b}-{c}-{d}", &fake[..3]), "{out}");
        assert!(!first.starts_with("ec2-"), "{out}");
        assert_eq!(read_back(&out), mapped_v2("198.51.100.7"));
        // Case and a trailing dot do not change the mapping.
        assert_eq!(
            map_v2("EC2-198-51-100-7.Compute-1.AmazonAWS.com.").to_ascii_lowercase(),
            format!("{out}.")
        );
        // A name below it keeps the seed of its labels; the address label is mapped too.
        let below = map_v2(&format!("web.{name}"));
        assert_eq!(below.split_once('.').unwrap().1, out);
        // Other wildcard entries, and the leading-label notation whose last label the
        // wildcard matches.
        for (name, addr, kept) in [
            ("host-203-0-113-5.kawasaki.jp", "203.0.113.5", "kawasaki.jp"),
            ("node-198-51-100-2.nom.br", "198.51.100.2", "nom.br"),
            (
                "ip_192-0-2-10.compute-1.amazonaws.com",
                "192.0.2.10",
                "compute-1.amazonaws.com",
            ),
            (
                "192.0.2.10.compute-1.amazonaws.com",
                "192.0.2.10",
                "compute-1.amazonaws.com",
            ),
        ] {
            let out = map_v2(name);
            assert_eq!(read_back(&out), mapped_v2(addr), "{name} -> {out}");
            assert!(out.ends_with(&format!(".{kept}")), "{name} -> {out}");
            assert_eq!(out.split('.').count(), name.split('.').count(), "{out}");
        }
        // A wildcard label without an address stays part of the suffix.
        for name in [
            "web.compute-1.amazonaws.com",
            "v1-2-3-4-rc1.compute-1.amazonaws.com",
        ] {
            assert_eq!(map_v2(name), name);
        }
        // A kept address stays, the rest of its label is replaced.
        let out = map_v2("ec2-127-0-0-1.compute-1.amazonaws.com");
        assert!(out.ends_with("-127-0-0-1.compute-1.amazonaws.com"), "{out}");
        assert!(!out.starts_with("ec2-"), "{out}");
        // An address that an exact or network allow entry covers stays as written; the
        // rest of its label is still replaced and the label is not part of the suffix.
        for entry in ["198.51.100.7", "198.51.100.0/24"] {
            let out = map_v2_allowing(&[entry], name);
            let (first, rest) = out.split_once('.').unwrap();
            assert!(first.ends_with("-198-51-100-7"), "{entry}: {out}");
            assert!(!first.starts_with("ec2-"), "{entry}: {out}");
            assert_eq!(rest, "compute-1.amazonaws.com", "{entry}: {out}");
        }
        // Exception entries (`!city.kawasaki.jp`, `!www.ck`) are no suffix: the address
        // label below them is mapped as below any registrable name.
        for (name, kept) in [
            ("ip-192-0-2-1.city.kawasaki.jp", ".kawasaki.jp"),
            ("ip-192-0-2-1.www.ck", ".ck"),
        ] {
            let out = map_v2(name);
            assert_eq!(read_back(&out), mapped_v2("192.0.2.1"), "{name} -> {out}");
            let (_, rest) = out.split_once('.').unwrap();
            let parent = name.split_once('.').unwrap().1;
            assert_eq!(rest, map_v2(parent), "{name} -> {out}");
            assert!(rest.ends_with(kept) && rest != parent, "{name} -> {out}");
        }
    }

    /// The host of a URL, the domain of an email address and a query value that is such a
    /// name get the mapping of the name on its own.
    #[test]
    fn address_under_wildcard_suffix_in_url_email_and_query() {
        let key = key_v2();
        let e = Engine::new(Pseudonymizer::new(&key), crate::rules::default_rules());
        let name = "ec2-203-0-113-9.kawasaki.jp";
        let fake = map_v2(name);
        assert!(
            fake.ends_with(".kawasaki.jp") && !fake.starts_with("ec2-"),
            "{fake}"
        );
        assert_eq!(
            e.obfuscate(&format!("https://{name}:8080/health")),
            format!("https://{fake}:8080/health")
        );
        let mail = e.obfuscate(&format!("ops@{name}"));
        assert!(mail.ends_with(&format!("@{fake}")), "{mail}");
        // A query value that is such a name was mimicked as a whole while the name was only
        // a suffix; now it is replaced as a hostname and keeps the suffix to its right.
        let url = e.obfuscate(&format!("https://www.acme-corp.com/x?id={name}"));
        assert!(url.ends_with(&format!("?id={fake}")), "{url}");
        // A query value that is only a suffix is still mimicked as a whole.
        let url = e.obfuscate("https://www.acme-corp.com/x?id=web.kawasaki.jp");
        let value = url.split_once("?id=").unwrap().1;
        assert!(!value.ends_with(".kawasaki.jp"), "{url}");
        assert_eq!(value.len(), "web.kawasaki.jp".len(), "{url}");
    }

    /// Under `sagiri/v1`, and without the IPv4 rule, a name that is only a wildcard suffix
    /// is kept whole, as before ticket 0076.
    #[test]
    fn address_under_wildcard_suffix_is_kept_under_v1() {
        for name in [
            "ec2-198-51-100-7.compute-1.amazonaws.com",
            "EC2-198-51-100-7.Compute-1.AmazonAWS.com.",
            "host-203-0-113-5.kawasaki.jp",
        ] {
            assert_eq!(map(name), name);
            let e = Engine::new(Pseudonymizer::new(&key_v2()), vec![Box::new(HostnameRule)]);
            assert_eq!(pseudonymize(name, &e.context()), name);
        }
        let out = map("web.ec2-198-51-100-7.compute-1.amazonaws.com");
        assert!(
            out.ends_with(".ec2-198-51-100-7.compute-1.amazonaws.com"),
            "{out}"
        );
    }

    /// Under `sagiri/v2` a bare name whose suffix a wildcard entry with at least two labels
    /// matches (`*.run.app`), with a `-` or a digit in the label the `*` matches, is found
    /// under an ambiguous top-level domain, and its address is mapped. Other names under
    /// such a domain stay as they are (ticket 0078).
    #[test]
    fn wildcard_suffix_under_ambiguous_tld() {
        let rules = || -> Vec<Box<dyn Rule>> { vec![Box::new(HostnameRule), Box::new(Ipv4Rule)] };
        let e = Engine::new(Pseudonymizer::new(&key_v2()), rules());
        let name = "ec2-198-51-100-7.run.app";
        assert!(psl::suffix_str(name) == Some(name), "a public suffix");
        assert!(in_list(AMBIGUOUS_TLDS, "app"));
        assert_eq!(found_v2(name), [name]);
        let out = e.obfuscate(name);
        assert_eq!(out, map_v2(name));
        assert_eq!(out, "so8-37-128-80-39.run.app");
        assert_eq!(read_back(&out), mapped_v2("198.51.100.7"));
        // In text, below the suffix, with a file tail and after a `_` in a label.
        for (text, want) in [
            (
                "ssh ec2-198-51-100-7.run.app:22",
                "ec2-198-51-100-7.run.app",
            ),
            (
                "web.ec2-198-51-100-7.run.app",
                "web.ec2-198-51-100-7.run.app",
            ),
            ("ec2-198-51-100-7.run.app.log", "ec2-198-51-100-7.run.app"),
            (
                "my_svc.ec2-198-51-100-7.run.app_old.log",
                "my_svc.ec2-198-51-100-7.run.app",
            ),
        ] {
            assert_eq!(found_v2(text), [want], "{text}");
        }
        // Other wildcard entries under ambiguous top-level domains.
        for (name, addr, kept) in [
            ("ip-203-0-113-5.replit.dev", "203.0.113.5", "replit.dev"),
            ("node-192-0-2-10.code.run", "192.0.2.10", "code.run"),
            ("ip-198-51-100-2.triton.zone", "198.51.100.2", "triton.zone"),
            (
                "x-192-0-2-1.privatelink.snowflake.app",
                "192.0.2.1",
                "privatelink.snowflake.app",
            ),
        ] {
            assert_eq!(found_v2(name), [name]);
            let out = e.obfuscate(name);
            assert_eq!(read_back(&out), mapped_v2(addr), "{name} -> {out}");
            assert!(out.ends_with(&format!(".{kept}")), "{name} -> {out}");
        }
        // The leading-label notation: the `*` matches the digits `7`.
        assert_eq!(found_v2("198.51.100.7.run.app"), ["198.51.100.7.run.app"]);
        // A wildcard label with a `-` and no address is found, but it is a public suffix
        // and kept; a name below it is replaced.
        assert_eq!(found_v2("my-svc-4f2a.run.app"), ["my-svc-4f2a.run.app"]);
        assert_eq!(e.obfuscate("my-svc-4f2a.run.app"), "my-svc-4f2a.run.app");
        let below = e.obfuscate("www.my-svc-4f2a.run.app");
        assert!(below.ends_with(".my-svc-4f2a.run.app"), "{below}");
        assert!(!below.starts_with("www."), "{below}");
        // Names under an ambiguous top-level domain that no such entry matches, or whose
        // wildcard label has neither a `-` nor a digit: code.
        for text in [
            "main.rs",
            "index.app",
            "acme-corp.app",
            "api.acme-corp.dev",
            "run.app",
            "ec2-198-51-100-7.acme-corp.app",
            "web.run.app",
            "myapp.run.app",
            "www.myapp.run.app",
            "a.b.c.run.app",
            "const fn = this.steps.build.run;",
            "handler = self.jobs.migration.run",
            "x = ctx.pipeline.build.run",
            "cfg.services.database.run = true",
            "if (opts.self.code.run) {}",
            "self.tasks.build.run_once",
            "self.a.code.run_id = 1",
            "foo.bar.gateway.dev",
            "self.code.run",
            "task.migration.run()",
            "this.build.run.bind(this)",
            "ns::my_x.build.run",
        ] {
            assert!(found_v2(text).is_empty(), "{text}: {:?}", found_v2(text));
            assert_eq!(e.obfuscate(text), text);
        }
    }

    /// Under `sagiri/v1` the names of [`wildcard_suffix_under_ambiguous_tld`] are not found
    /// (pinned).
    #[test]
    fn wildcard_suffix_under_ambiguous_tld_is_kept_under_v1() {
        let e = Engine::new(
            Pseudonymizer::new(&Key::from_bytes(std::array::from_fn(|i| i as u8))),
            vec![Box::new(HostnameRule), Box::new(Ipv4Rule)],
        );
        for text in [
            "ec2-198-51-100-7.run.app",
            "ssh ec2-198-51-100-7.run.app:22",
            "web.ec2-198-51-100-7.run.app",
            "ec2-198-51-100-7.run.app.log",
            "main.rs",
            "index.app",
        ] {
            assert!(found(text).is_empty(), "{text}: {:?}", found(text));
            assert_eq!(e.obfuscate(text), text);
        }
        // After a `_` only the part that `sagiri/v1` reads anywhere is looked at.
        assert!(found("my_svc.ec2-198-51-100-7.run.app_old.log").is_empty());
    }

    /// Four labels before `in-addr.arpa` that are no address: the leading four labels are
    /// read as the address, and the other labels are replaced as ordinary labels.
    #[test]
    fn in_addr_arpa_without_reversed_address_falls_back_to_leading_labels() {
        let out = map_v2("10.20.30.40.x.in-addr.arpa");
        assert_eq!(out, "10.93.8.18.d.in-addr.arpa");
        let p = Pseudonymizer::new(&key_v2());
        assert_eq!(p.mimic("hostname", b"x.in-addr.arpa", "x"), "d");
    }

    #[test]
    fn address_in_name_is_replaced_as_labels_under_v1() {
        for name in [
            "10.20.30.40.nip.io",
            "40.30.20.10.in-addr.arpa",
            "ip-10-20-30-40.ec2.internal",
        ] {
            let out = map(name);
            let p = Pseudonymizer::new(&Key::from_bytes(std::array::from_fn(|i| i as u8)));
            let (first, _) = name.split_once('.').unwrap();
            let want = p.mimic("hostname", name.as_bytes(), first);
            assert_eq!(out.split_once('.').unwrap().0, want, "{name} -> {out}");
            assert!(same_shape(name, &out), "{name} -> {out}");
        }
    }

    #[test]
    fn kept_address_in_name_is_kept() {
        let out = map_v2("127.0.0.1.nip.io");
        assert_eq!(out, format!("127.0.0.1.{}", map_v2("nip.io")));
        assert_eq!(map_v2("1.0.0.127.in-addr.arpa"), "1.0.0.127.in-addr.arpa");
        let out = map_v2("ip-127-0-0-1.ec2.internal");
        assert!(out.contains("-127-0-0-1."), "{out}");
        assert!(!out.starts_with("ip-"), "{out}");
    }

    fn map_v2_allowing(entries: &[&str], host: &str) -> String {
        let entries: Vec<String> = entries.iter().map(|e| e.to_string()).collect();
        let allow = crate::config::Allowlist::new(&entries).unwrap();
        let e = Engine::new(
            Pseudonymizer::new(&key_v2()),
            vec![Box::new(HostnameRule), Box::new(Ipv4Rule)],
        )
        .with_allowlist(allow);
        pseudonymize(host, &e.context())
    }

    #[test]
    fn allowed_address_in_name_is_kept() {
        let out = map_v2_allowing(&["192.0.2.10"], "192.0.2.10.nip.io");
        assert_eq!(out, format!("192.0.2.10.{}", map_v2("nip.io")));
        // A network entry covers an address in each notation.
        for net in ["10.20.0.0/16", "10.20.30.40"] {
            let out = map_v2_allowing(&[net], "10.20.30.40.nip.io");
            assert_eq!(out, format!("10.20.30.40.{}", map_v2("nip.io")), "{net}");
            let out = map_v2_allowing(&[net], "40.30.20.10.in-addr.arpa");
            assert_eq!(out, "40.30.20.10.in-addr.arpa", "{net}");
            let out = map_v2_allowing(&[net], "ip-10-20-30-40.ec2.internal");
            let (first, rest) = out.split_once('.').unwrap();
            assert!(first.ends_with("-10-20-30-40"), "{net}: {out}");
            assert!(!first.starts_with("ip-"), "{net}: {out}");
            assert_eq!(rest, map_v2("ec2.internal"), "{net}");
        }
        // An address outside the network is mapped.
        let out = map_v2_allowing(&["10.20.0.0/16"], "ip-10-21-30-40.ec2.internal");
        let want = mapped_v2("10.21.30.40")
            .octets()
            .map(|o| o.to_string())
            .join("-");
        assert!(
            out.split_once('.')
                .unwrap()
                .0
                .ends_with(&format!("-{want}")),
            "{out}"
        );
    }

    /// With `[rules] ipv4 = false` a bare address is kept, so an address inside a name is
    /// not mapped as an address either: its labels are replaced as ordinary labels, as
    /// under `sagiri/v1`.
    #[test]
    fn address_in_name_without_ipv4_rule_is_replaced_as_labels() {
        let e = Engine::new(Pseudonymizer::new(&key_v2()), vec![Box::new(HostnameRule)]);
        let p = Pseudonymizer::new(&key_v2());
        for name in [
            "10.20.30.40.nip.io",
            "40.30.20.10.in-addr.arpa",
            "ip-10-20-30-40.ec2.internal",
        ] {
            let out = pseudonymize(name, &e.context());
            let (first, _) = name.split_once('.').unwrap();
            let want = p.mimic("hostname", name.as_bytes(), first);
            assert_eq!(out.split_once('.').unwrap().0, want, "{name} -> {out}");
            assert!(same_shape(name, &out), "{name} -> {out}");
            assert_ne!(
                read_back_or_none(&out),
                Some(mapped_v2("10.20.30.40")),
                "{out}"
            );
        }
    }

    #[test]
    fn not_an_address() {
        let p = Pseudonymizer::new(&key_v2());
        for name in [
            "v1-2-3-4-rc1.acme-corp.com",
            "300.1.2.3.acme-corp.com",
            "build-10-2.acme-corp.com",
            "10--20-30-40.acme-corp.com",
        ] {
            let out = map_v2(name);
            assert!(same_shape(name, &out), "{name} -> {out}");
            // Replaced as ordinary labels: each label is `mimic` of its seed.
            let mut want = Vec::new();
            let mut offset = 0;
            for label in name.strip_suffix(".com").unwrap().split('.') {
                want.push(p.mimic("hostname", &name.as_bytes()[offset..], label));
                offset += label.len() + 1;
            }
            assert_eq!(out, format!("{}.com", want.join(".")), "{name}");
        }
    }

    #[test]
    fn dashed_address_pattern() {
        assert_eq!(
            dashed_address("node-10-20-30-40"),
            Some((5..16, [10, 20, 30, 40]))
        );
        assert_eq!(
            dashed_address("10-20-30-40"),
            Some((0..11, [10, 20, 30, 40]))
        );
        assert_eq!(dashed_address("a-1-2-3-4-b"), Some((2..9, [1, 2, 3, 4])));
        // More than four numbers: the first four that are an address.
        assert_eq!(
            dashed_address("10-192-255-10-2"),
            Some((0..13, [10, 192, 255, 10]))
        );
        assert_eq!(
            dashed_address("300-192-255-10-2"),
            Some((4..16, [192, 255, 10, 2]))
        );
        // A `_` ends a part, but does not join the numbers.
        assert_eq!(
            dashed_address("ip_10-20-30-40_a"),
            Some((3..14, [10, 20, 30, 40]))
        );
        assert_eq!(
            dashed_address("1_10-20-30-40"),
            Some((2..13, [10, 20, 30, 40]))
        );
        for label in [
            "ip_10_20_30_40",
            "10-20_30-40",
            "v1-2-3-4-rc1",
            "1-2-3-4x",
            "1-2-3",
            "10--20-30-40",
            "256-1-2-3",
            "1-2-3-1000",
        ] {
            assert_eq!(dashed_address(label), None, "{label}");
        }
    }

    #[test]
    fn known_suffix_is_kept_under_v2() {
        for (host, suffix) in [
            ("www.acme.co.uk", ".co.uk"),
            ("db01.corp", ".corp"),
            ("db-prod-01.corp.internal", ".internal"),
            ("nas.home.arpa", ".home.arpa"),
            ("ACME.github.io", ".github.io"),
        ] {
            let out = map_v2(host);
            assert!(out.ends_with(suffix), "{host} -> {out}");
            assert_ne!(out, host);
        }
        // A name that is only a known suffix stays as it is.
        assert_eq!(map_v2("co.uk"), "co.uk");
        assert_eq!(map_v2("home.arpa"), "home.arpa");
    }

    #[test]
    fn shape_is_kept() {
        let out = map("db-prod-01.corp.internal");
        assert!(out.ends_with(".internal"));
        let labels: Vec<&str> = out.split('.').collect();
        assert_eq!(labels.len(), 3);
        let orig = ["db-prod-01", "corp"];
        for (o, n) in orig.iter().zip(&labels) {
            assert_eq!(o.len(), n.len());
            for (a, b) in o.chars().zip(n.chars()) {
                assert_eq!(a.is_ascii_digit(), b.is_ascii_digit(), "{out}");
                assert_eq!(a == '-', b == '-', "{out}");
                assert_eq!(a.is_ascii_alphabetic(), b.is_ascii_alphabetic(), "{out}");
            }
            assert_ne!(o, n);
        }
    }

    #[test]
    fn case_and_trailing_dot() {
        let lower = map("acme.com");
        let (label, _) = lower.split_once('.').unwrap();
        assert_eq!(map("ACME.com"), format!("{}.com", label.to_uppercase()));
        assert_eq!(map("acme.com."), format!("{lower}."));
    }

    #[test]
    fn suffix_is_kept() {
        assert!(map("www.acme.co.uk").ends_with(".co.uk"));
        assert!(map("acme.github.io").ends_with(".github.io"));
        assert!(map("printer.home.arpa").ends_with(".home.arpa"));
        assert_ne!(map("acme.github.io"), "acme.github.io");
        assert_eq!(map("co.uk"), "co.uk");
        assert_eq!(map("github.io"), "github.io");
    }

    #[test]
    fn wildcard_suffix_is_kept() {
        // `*.ck` is a wildcard rule in the public suffix list: `foo.ck` is the suffix.
        let m = map("acme.foo.ck");
        assert!(m.ends_with(".foo.ck"));
        assert_eq!(m.len(), "acme.foo.ck".len());
        assert_ne!(m, "acme.foo.ck");
        assert_eq!(map("foo.ck"), "foo.ck");
    }

    #[test]
    fn escape_before_chain_is_a_boundary() {
        for (text, want) in [
            ("%2Fgit.acme.com", "git.acme.com"),
            ("https%3A%2F%2Fgit.acme.com%2F", "git.acme.com"),
            ("%2F.acme.com", "acme.com"),
            ("a%2Facme.com", "acme.com"),
        ] {
            assert_eq!(found(text), vec![want], "{text}");
        }
        assert_eq!(
            engine().obfuscate("x%2Fgit.acme.com"),
            format!("x%2F{}", map("git.acme.com"))
        );
        assert!(found("%2Fmain.rs").is_empty());
    }

    #[test]
    fn escape_before_a_name_is_a_boundary() {
        let text = r#""hosts":"build.acme-corp.com\ngit.acme-corp.com\n""#;
        assert_eq!(
            found(text),
            vec!["build.acme-corp.com", "git.acme-corp.com"]
        );
        assert_eq!(
            engine().obfuscate(text),
            format!(
                r#""hosts":"{}\n{}\n""#,
                map("build.acme-corp.com"),
                map("git.acme-corp.com")
            )
        );
        for (text, want) in [
            (r"\tgit.acme.com", "git.acme.com"),
            (r"\rgit.acme.com", "git.acme.com"),
            (r"x\ngit.acme.com", "git.acme.com"),
            // Another letter after a backslash is no escape.
            (r"\xgit.acme.com", "xgit.acme.com"),
            // `n` without a backslash is part of the name.
            ("ngit.acme.com", "ngit.acme.com"),
        ] {
            assert_eq!(found(text), vec![want], "{text}");
        }
        // What is left after the escape still has to be a name.
        assert_eq!(found(r"\n.acme.com"), vec!["acme.com"]);
        assert!(found(r"\nmain.rs").is_empty());
        // A Windows path: `\t` of `\table.com` is an escape too, so the name is `able.com`.
        assert_eq!(found(r"C:\new\table.com"), vec!["able.com"]);
        assert_eq!(
            engine().obfuscate(r"C:\new\table.com"),
            format!(r"C:\new\t{}", map("able.com"))
        );
        assert_eq!(engine().obfuscate(r"C:\new\table.com"), r"C:\new\tdufi.com");
    }

    #[test]
    fn identifiers_stay_untouched() {
        // Under `sagiri/v1` `util.io` after `_` in `std::net_util.io` is reported, as
        // `acme.com` in `my_acme.com` is (pinned by `underscore_under_v1_is_unchanged`).
        for text in ["snake_case.rs", "my_module.py", "foo_bar.name"] {
            assert!(found(text).is_empty(), "{text}");
        }
        for text in [
            "snake_case.rs",
            "my_module.py",
            "foo_bar.name",
            "std::net_util.io",
            "use std::net_util.io;",
            "crate_a::net_util.io",
            "std::io::net_util.io",
            "__init__.py",
        ] {
            assert!(found_v2(text).is_empty(), "{text}: {:?}", found_v2(text));
            assert_eq!(engine_v2().obfuscate(text), text);
        }
    }

    /// The ranges the rule reports under `sagiri/v2` that the engine keeps when the rule
    /// runs alone: by start, the longest first, none that overlaps one kept before.
    fn picked_v2(text: &str) -> Vec<Range<usize>> {
        let mut all = HostnameRule.detect_for(text, Scheme::V2);
        all.sort_by(|a, b| a.start.cmp(&b.start).then(b.len().cmp(&a.len())));
        let mut out: Vec<Range<usize>> = Vec::new();
        for r in all {
            if out.last().is_none_or(|l| l.end <= r.start) {
                out.push(r);
            }
        }
        out
    }

    /// The names the rule finds under `sagiri/v2`, as [`picked_v2`] keeps them.
    fn found_v2(text: &str) -> Vec<&str> {
        picked_v2(text).into_iter().map(|r| &text[r]).collect()
    }

    fn engine_v2() -> Engine {
        let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
        Engine::new(Pseudonymizer::new(&key), vec![Box::new(HostnameRule)])
    }

    #[test]
    fn underscore_is_part_of_a_label() {
        let name = "my_build.acme-corp.com";
        assert_eq!(found_v2(name), vec![name]);
        let e = engine_v2();
        let f = e.analyze(name);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].span, 0..name.len());
        let out = e.obfuscate(name);
        // The `_` stays in place like a `-`, the label keeps its shape, and the parent
        // keeps the replacement it has on its own.
        assert!(same_shape(name, &out), "{out}");
        assert_eq!(out.find('_'), Some(2), "{out}");
        assert_eq!(out, pseudonymize(name, &e.context()));
        assert_eq!(out.split_once('.').unwrap().1, e.obfuscate("acme-corp.com"));
        assert!(!out.starts_with("my_"), "{out}");
        // Case does not change the mapping; the `_` is part of the seed as written.
        assert_eq!(
            e.obfuscate("MY_BUILD.acme-corp.com").to_ascii_lowercase(),
            out
        );
        assert_ne!(e.obfuscate("my-build.acme-corp.com").replace('-', "_"), out);
        // An `_` may stand where a `-` may: inside a label of any position but the last.
        for (text, want) in [
            (
                "db_primary.corp.acme-corp.co.uk",
                "db_primary.corp.acme-corp.co.uk",
            ),
            ("a.b_c.acme-corp.com", "a.b_c.acme-corp.com"),
            ("svc__x.acme-corp.net", "svc__x.acme-corp.net"),
            ("x my_build.acme-corp.com, y", "my_build.acme-corp.com"),
            ("build_01.acme-corp.com.log", "build_01.acme-corp.com"),
            (r"\nmy_build.acme-corp.com", "my_build.acme-corp.com"),
            ("%5Fmy_build.acme-corp.com", "my_build.acme-corp.com"),
            // Not first in a label: the name starts after it, as under `sagiri/v1`.
            ("_dmarc.acme-corp.com", "dmarc.acme-corp.com"),
            ("_ldap._tcp.acme-corp.com", "tcp.acme-corp.com"),
            // Not in the last label: the name ends before it, as under `sagiri/v1`.
            ("acme-corp.com_old", "acme-corp.com"),
            ("a_b.c_d.acme-corp.com_e", "a_b.c_d.acme-corp.com"),
        ] {
            assert_eq!(found_v2(text), vec![want], "{text}");
        }
    }

    #[test]
    fn underscore_candidate_that_is_no_name_is_cut() {
        // `build.acme-corp.com_backup.tar.gz` is one candidate under `sagiri/v2`, and no
        // name; cut before the `_` it is the name that `sagiri/v1` finds.
        for text in [
            "build.acme-corp.com_backup.tar.gz",
            "build.acme-corp.com_old.log",
            "std::build.acme-corp.com_backup.tar.gz",
        ] {
            assert_eq!(found(text), vec!["build.acme-corp.com"], "{text}");
            assert_eq!(found_v2(text), vec!["build.acme-corp.com"], "{text}");
        }
        // A cut keeps the `_` of the labels before it.
        assert_eq!(
            found("x_build.acme-corp.com_old.log"),
            vec!["build.acme-corp.com"]
        );
        assert_eq!(
            found_v2("x_build.acme-corp.com_old.log"),
            vec!["x_build.acme-corp.com"]
        );
        // Without a name in any cut, the candidate is looked at as under `sagiri/v1`: here
        // the first label is longer than 63 bytes with its `_`, and not without.
        let text = format!("{}_build.acme-corp.com", "a".repeat(60));
        assert_eq!(found(&text), vec!["build.acme-corp.com"]);
        assert_eq!(found_v2(&text), found(&text));
    }

    /// True if every range that `sagiri/v1` detects in `text` lies inside a range that
    /// `sagiri/v2` detects.
    fn v2_covers_v1(text: &str) -> bool {
        let v2 = picked_v2(text);
        HostnameRule
            .detect(text)
            .iter()
            .all(|r| v2.iter().any(|w| w.start <= r.start && r.end <= w.end))
    }

    #[test]
    fn underscore_name_after_a_path_separator_is_code() {
        // Right after `::` that follows a letter, a digit or `_`, a name of two labels with
        // `_` only in the first and no `-` is a path in code: nothing of it is reported,
        // also not the part after the `_` that `sagiri/v1` reports.
        for text in [
            "std::net_util.io",
            "ns::my_module.py",
            "crate_a::net_util.io",
            "1::net_util.io",
            "std::net_util.io_backup.tar.gz",
            "std::net_util.io.log",
        ] {
            assert!(found_v2(text).is_empty(), "{text}: {:?}", found_v2(text));
        }
        assert_eq!(found("std::net_util.io_backup.tar.gz"), vec!["util.io"]);
        // Any other name after `::` is a name.
        for (text, want) in [
            ("ns::my_build.acme-corp.com", vec!["my_build.acme-corp.com"]),
            (
                "std::build_01.acme-corp.com",
                vec!["build_01.acme-corp.com"],
            ),
            ("Foo::bar_baz.acme-corp.com", vec!["bar_baz.acme-corp.com"]),
            (
                "ns::my-build_x.acme-corp.com",
                vec!["my-build_x.acme-corp.com"],
            ),
            ("a::b_c.d.acme-corp.com", vec!["b_c.d.acme-corp.com"]),
            ("a::b::c_d.acme-corp.com", vec!["c_d.acme-corp.com"]),
            ("ns::build.my_acme.com", vec!["build.my_acme.com"]),
            (
                "ns::build.acme-corp.com_x.acme-corp.com",
                vec!["build.acme-corp.com_x.acme-corp.com"],
            ),
            (
                "ns::x.acme-corp.com_db.acme-corp.com",
                vec!["x.acme-corp.com_db.acme-corp.com"],
            ),
            (
                "jane@ns::my_build.acme-corp.com",
                vec!["my_build.acme-corp.com"],
            ),
            (
                "2001:db8::my_build.acme-corp.com",
                vec!["my_build.acme-corp.com"],
            ),
            ("fe80::a_b.acme-corp.com", vec!["a_b.acme-corp.com"]),
            ("a::b_192.0.2.10.nip.io", vec!["b_192.0.2.10.nip.io"]),
            ("acme::db.acme-corp.com", vec!["db.acme-corp.com"]),
            // `::` counts only after a letter, a digit or `_`.
            ("::net_util.io", vec!["net_util.io"]),
            (":: net_util.io", vec!["net_util.io"]),
        ] {
            assert_eq!(found_v2(text), want, "{text}");
            assert!(v2_covers_v1(text), "{text}");
        }
    }

    #[test]
    fn name_overlapping_another_value_falls_back_to_v1() {
        // `a::b` and `fe80::a` are IPv6 addresses that start before the name with `_`.
        // The engine keeps the address, and then the name of `sagiri/v1` after the `_`.
        let key = Key::from_bytes(std::array::from_fn(|i| i as u8)).with_scheme(Scheme::V2);
        let e = Engine::new(Pseudonymizer::new(&key), crate::rules::default_rules());
        for (text, name) in [
            ("a::b_build.acme-corp.com", "build.acme-corp.com"),
            ("fe80::a_b.acme-corp.com", "b.acme-corp.com"),
        ] {
            let f = e.analyze(text);
            assert_eq!(f.len(), 2, "{text}: {f:?}");
            assert_eq!(f[0].kind, Kind::Ipv6, "{text}");
            assert_eq!((f[1].kind, f[1].original.as_str()), (Kind::Hostname, name));
            assert!(!e.obfuscate(text).contains("acme-corp"), "{text}");
        }
    }

    #[test]
    fn rest_after_a_cut_is_read_too() {
        // After a name cut before a `_`, the rest of the candidate is read as well.
        let text = format!("x.acme-corp.com_{}.acme-corp.com", "y".repeat(60));
        let second = format!("{}.acme-corp.com", "y".repeat(60));
        assert_eq!(found_v2(&text), vec!["x.acme-corp.com", second.as_str()]);
        assert!(v2_covers_v1(&text));
        // The rest is a name of 253 bytes: with the first part the candidate is too long
        // for a name.
        let long = format!("{}acme-corp.com", "node01x.".repeat(30));
        assert_eq!(long.len(), MAX_NAME_LEN);
        let text = format!("build.acme-corp.com_{long}");
        assert_eq!(found_v2(&text), vec!["build.acme-corp.com", long.as_str()]);
        assert!(v2_covers_v1(&text));
        for text in [
            "build.acme-corp.com_x.acme-corp.org.tar.gz",
            "x.acme-corp.com_db.acme-corp.rs",
            "x.acme-corp.com_db.acme-corp.com.rs",
            "snake_case.rs_build.acme-corp.com",
            "my_std.io_x.acme-corp.com",
            "a_b.acme-corp.com_c_d.acme-corp.com_e",
        ] {
            assert!(v2_covers_v1(text), "{text}: {:?}", found_v2(text));
        }
        assert_eq!(
            found_v2("x.acme-corp.com_db.acme-corp.rs"),
            vec!["x.acme-corp.com"]
        );
    }

    /// The `sagiri/v1` outputs of the two forms of ticket 0075, with the test key.
    #[test]
    fn underscore_under_v1_is_unchanged() {
        let e = engine();
        assert_eq!(found("my_build.acme-corp.com"), vec!["build.acme-corp.com"]);
        assert_eq!(
            e.obfuscate("my_build.acme-corp.com"),
            "my_ovone.fase-efup.com"
        );
        assert_eq!(found("std::net_util.io"), vec!["util.io"]);
        assert_eq!(e.obfuscate("std::net_util.io"), "std::net_apam.io");
        assert_eq!(found("acme::db.acme-corp.com"), vec!["db.acme-corp.com"]);
        // `detect` is the detection of `sagiri/v1`.
        for text in [
            "my_build.acme-corp.com",
            "std::net_util.io",
            "_ldap._tcp.acme.com",
        ] {
            assert_eq!(
                HostnameRule.detect(text),
                HostnameRule.detect_for(text, Scheme::V1)
            );
        }
    }

    #[test]
    fn escape_boundary_applies_outside_urls_too() {
        assert_eq!(found("%41cme.com"), vec!["cme.com"]);
    }

    #[test]
    fn reserved_names_untouched() {
        for h in [
            "localhost",
            "example.com",
            "www.example.org",
            "a.b.example.net",
            "foo.test",
            "x.invalid",
            "foo.localhost",
            "my.example",
        ] {
            assert_eq!(map(h), h);
        }
        assert_ne!(map("notexample.com"), "notexample.com");
    }

    #[test]
    fn single_label_and_punycode() {
        let m = map("db-prod-01");
        assert_ne!(m, "db-prod-01");
        assert_eq!(m.len(), 10);
        let x = map("xn--bcher-kva.acme.de");
        assert!(!x.contains("xn--"));
        assert!(x.ends_with(".de"));
    }

    #[test]
    fn known_suffixes() {
        for h in [
            "a.com",
            "a.co.uk",
            "a.github.io",
            "a.local",
            "a.internal",
            "a.lan",
            "a.corp",
            "a.intranet",
            "a.localdomain",
            "a.home.arpa",
            "A.COM.",
        ] {
            assert!(has_known_suffix(h), "{h}");
        }
        for h in ["a.foo1", "a.string", "com", "localhost", "a.conf"] {
            assert!(!has_known_suffix(h), "{h}");
        }
    }

    #[test]
    fn must_match() {
        let cases: [(&str, &str); 14] = [
            ("git.acme.com", "git.acme.com"),
            ("acme.com", "acme.com"),
            ("www.acme.co.uk", "www.acme.co.uk"),
            ("db01.corp.internal", "db01.corp.internal"),
            ("printer.local", "printer.local"),
            ("acme.io", "acme.io"),
            ("(git.acme.com)", "git.acme.com"),
            ("see git.acme.com.", "git.acme.com"),
            ("git.acme.com:22", "git.acme.com"),
            ("*.acme.com", "acme.com"),
            ("/etc/letsencrypt/live/acme.com/fullchain.pem", "acme.com"),
            ("sites-enabled/acme.com.conf", "acme.com"),
            ("backup_acme.com.tar.gz", "acme.com"),
            ("_dmarc.acme.com", "dmarc.acme.com"),
        ];
        for (text, want) in cases {
            assert_eq!(found(text), vec![want], "{text}");
        }
    }

    #[test]
    fn file_name_tails_are_cut() {
        for text in [
            "/etc/letsencrypt/live/build.acme-corp.com-0001/fullchain.pem",
            "/var/log/nginx/build.acme-corp.com-access.log",
            "/var/log/nginx/build.acme-corp.com.access.log",
            "build.acme-corp.com.log.1",
            "build.acme-corp.com.csv",
        ] {
            let ranges = HostnameRule.detect(text);
            assert_eq!(ranges.len(), 1, "{text}");
            assert_eq!(&text[ranges[0].clone()], "build.acme-corp.com", "{text}");
        }
    }

    #[test]
    fn file_names_stay_untouched() {
        for text in [
            "Makefile.am.in",
            "jquery.min.js",
            "README.md.bak",
            "archive.tar.gz.1",
            "config.local.yaml.orig",
            "settings.local.json",
            "main.rs.orig",
            "notes.txt.1",
        ] {
            assert!(found(text).is_empty(), "{text}: {:?}", found(text));
        }
    }

    #[test]
    fn code_after_a_name_stays_untouched() {
        for text in [
            "x = self.data.items()",
            "self.request.data.items()",
            "self.shop.items",
            "this.news.length",
            "obj.bank.account",
            "self.photo.url",
            "self.chat.send(msg)",
            "config.security.enabled",
            "self.blog.posts",
            "user.design.width",
            "com.google.gson",
            "defaults read com.apple.finder",
            "com.microsoft.VSCode",
            "self.data.error(x)",
            "self.data.error",
            "self.shop.0",
            "self.data.0",
            "x = self.photo.2",
        ] {
            assert!(found(text).is_empty(), "{text}: {:?}", found(text));
        }
    }

    #[test]
    fn hyphenated_words_are_not_cut() {
        for text in [
            "provider = aws.us-east-1",
            "aws.eu-west-1",
            "google.ca-central-1",
            "foo.co-located",
            "acme.de-facto",
            "req.us-ascii",
            "iso.de-ch",
        ] {
            assert!(found(text).is_empty(), "{text}: {:?}", found(text));
        }
        for (text, want) in [
            ("acme-corp.com-2024-01-01.tar.gz", "acme-corp.com"),
            ("acme-corp.com-1", "acme-corp.com"),
            ("acme-corp.com-old", "acme-corp.com"),
            ("acme-corp.com-backup", "acme-corp.com"),
            ("acme-corp.com-error.log", "acme-corp.com"),
        ] {
            assert_eq!(found(text), vec![want], "{text}");
        }
    }

    #[test]
    fn shortening_limits() {
        // One file word per chain: with two, the name is not found.
        for text in [
            "/var/log/nginx/build.acme-corp.com.access.error.log",
            // A file word is dropped only before an extension or a number.
            "build.acme-corp.com.access",
            // A shortened name needs a public suffix.
            "printer.local.csv",
            "/var/log/db01.corp.internal.log",
            // A cut name needs a public suffix, like every shortened name.
            "printer.local-old",
            "build.acme-corp.access-log",
            // No cut and no word drop before `(`.
            "acme-corp.com-1(x)",
            "acme-corp.com.access.log(x)",
        ] {
            assert!(found(text).is_empty(), "{text}: {:?}", found(text));
        }
        assert_eq!(found("acme-corp.com.log(x)"), vec!["acme-corp.com"]);
        assert_eq!(
            found("build.acme-corp.com.ssl.conf"),
            vec!["build.acme-corp.com"]
        );
    }

    #[test]
    fn file_words_are_no_suffixes() {
        for w in FILE_WORDS {
            assert!(!has_known_suffix(&format!("a.{w}")), "{w}");
            assert!(!in_list(FILE_EXTENSIONS, w), "{w}");
        }
    }

    #[test]
    fn host_before_a_file_tail_maps_like_the_bare_name() {
        let b: [u8; 32] = std::array::from_fn(|i| i as u8);
        let e = Engine::new(
            Pseudonymizer::new(&Key::from_bytes(b)),
            crate::rules::default_rules(),
        );
        assert_eq!(
            e.obfuscate("/etc/letsencrypt/live/build.acme-corp.com-0001/fullchain.pem"),
            format!(
                "/etc/letsencrypt/live/{}-0001/fullchain.pem",
                map("build.acme-corp.com")
            )
        );
    }

    #[test]
    fn dmarc_keeps_underscore() {
        assert_eq!(
            engine().obfuscate("_dmarc.acme.com"),
            format!("_{}", map("dmarc.acme.com"))
        );
    }

    #[test]
    fn must_not_match() {
        for text in [
            "main.rs",
            "README.md",
            "script.py",
            "Main.java",
            "main.tf",
            "archive.zip",
            "Cargo.toml",
            "index.html",
            "jquery.min.js",
            "settings.local.json",
            ".env.local",
            "user.name",
            "item.id",
            "foo.bar",
            "e.g.",
            "v1.2.3",
            "1.2.3.4",
            "java.lang.String",
            "java.io.File",
            "import java.io.*;",
            "using System.Net;",
            "com.acme.Service.run(x)",
            "process.env.NODE_ENV",
            "obj.com(x)",
            "localhost",
            "www.example.org",
            "foo.test",
            "acme.comé",
            "éacme.com",
        ] {
            assert!(found(text).is_empty(), "{text}: {:?}", found(text));
        }
    }

    #[test]
    fn label_and_length_limits() {
        let long = "a".repeat(64);
        assert!(found(&format!("{long}.com")).is_empty());
        let ok = "a".repeat(63);
        assert_eq!(found(&format!("{ok}.com")).len(), 1);
        let too_long = format!("{0}.{0}.{0}.{0}.com", "a".repeat(62));
        assert!(found(&too_long).is_empty());
    }

    #[test]
    fn engine_replaces_consistently() {
        let e = engine();
        assert_eq!(
            e.obfuscate("ssh git.acme.com, git.acme.com"),
            format!("ssh {0}, {0}", map("git.acme.com"))
        );
    }
}
