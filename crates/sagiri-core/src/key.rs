//! The secret key and its key file.
//!
//! A [`Key`] is the only secret of Sagiri: every replacement is derived from it. Keep it,
//! and replacements stay the same across runs and versions as long as its scheme stays
//! the same; lose it, and they change.
//!
//! Every key has a [`Scheme`]: the version of the derivation that turns it into
//! replacements. The key file records the scheme, so that a key keeps its replacements
//! when Sagiri learns a new scheme. A key moves to a newer scheme only through
//! [`Key::upgrade_scheme`].
//!
//! The key file holds the 32 key bytes as 64 lowercase hex characters and a newline. A
//! second line, `scheme ` followed by the label and a newline, names the scheme; a file
//! without it is [`Scheme::V1`]. The file must not be readable or writable by group or
//! others.

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::paths::{PathError, data_dir_with};

const KEY_LEN: usize = 32;
const HEX: &[u8; 16] = b"0123456789abcdef";
/// Start of the scheme line of a key file.
const MARK: &[u8] = b"scheme ";
/// Longest key file that is read: the key line and a scheme line with a long label.
const MAX_FILE: usize = KEY_LEN * 2 + 1 + 128;

/// The version of the derivation that turns a key into replacements.
///
/// The label of the scheme begins every HMAC input. The same key gives unrelated
/// replacements under two schemes, and under one scheme the same replacements in every
/// version of Sagiri. A rule may behave differently under a newer scheme; see
/// [`Context::scheme`](crate::rule::Context::scheme).
///
/// ```
/// use sagiri_core::key::Scheme;
///
/// assert_eq!(Scheme::V1.label(), "sagiri/v1");
/// assert_eq!(Scheme::NEWEST, Scheme::V2);
/// assert_eq!(Scheme::from_label("sagiri/v2"), Some(Scheme::V2));
/// assert_eq!(Scheme::from_label("sagiri/v9"), None);
/// assert!(Scheme::V1 < Scheme::V2);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Scheme {
    /// `sagiri/v1`, the scheme of every key file without a scheme line.
    V1,
    /// `sagiri/v2`, the scheme of a key created by this version.
    V2,
}

impl Scheme {
    /// The scheme a new key gets.
    pub const NEWEST: Scheme = Scheme::V2;

    /// Every scheme, oldest first.
    pub const ALL: [Scheme; 2] = [Scheme::V1, Scheme::V2];

    /// The label of the scheme, as in the key file and at the start of every HMAC input.
    pub fn label(self) -> &'static str {
        match self {
            Scheme::V1 => "sagiri/v1",
            Scheme::V2 => "sagiri/v2",
        }
    }

    /// The scheme with this label, if this version of Sagiri knows it.
    pub fn from_label(label: &str) -> Option<Scheme> {
        Scheme::ALL.into_iter().find(|s| s.label() == label)
    }
}

impl fmt::Display for Scheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// What [`Key::upgrade_scheme`] did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Upgrade {
    /// The key already uses [`Scheme::NEWEST`]. The file is unchanged.
    AlreadyNewest,
    /// The key used the older scheme `from` and now uses [`Scheme::NEWEST`]. Every
    /// replacement of the key changes.
    Moved {
        /// The scheme of the key before.
        from: Scheme,
    },
}

/// Errors creating, generating or loading a key.
#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    /// The key file does not have the expected format.
    #[error(
        "key file {} is malformed: expected 64 lowercase hex characters and a newline, \
         optionally followed by a scheme line",
        .path.display()
    )]
    Malformed {
        /// The key file.
        path: PathBuf,
    },
    /// The key file names a scheme this version does not know. A newer Sagiri wrote it.
    #[error(
        "key file {} uses a scheme this version of Sagiri does not know; \
         a newer Sagiri wrote it",
        .path.display()
    )]
    UnknownScheme {
        /// The key file.
        path: PathBuf,
    },
    /// The key file is readable or writable by group or others.
    #[error(
        "key file {} has insecure permissions; run: chmod 600 {}",
        .path.display(), .path.display()
    )]
    InsecurePermissions {
        /// The key file.
        path: PathBuf,
    },
    /// An I/O operation on the key file failed.
    #[error("cannot access key file {}", .path.display())]
    Io {
        /// The key file.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
    /// The operating system could not provide random bytes.
    #[error("cannot read random bytes from the operating system: {0}")]
    Random(getrandom::Error),
}

/// 32 secret bytes and the [`Scheme`] they are used with. The bytes are zeroized on drop.
///
/// The bytes cannot be read back through the public API, and [`Debug`](fmt::Debug)
/// prints the scheme and no bytes. Hand the key to [`Pseudonymizer::new`] to use it.
///
/// [`Pseudonymizer::new`]: crate::pseudo::Pseudonymizer::new
pub struct Key {
    bytes: Zeroizing<[u8; KEY_LEN]>,
    scheme: Scheme,
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Key(<redacted>, {})", self.scheme)
    }
}

impl Key {
    /// A fresh key from the operating system's random source, with [`Scheme::NEWEST`].
    ///
    /// # Errors
    ///
    /// [`KeyError::Random`] if the operating system cannot provide random bytes.
    ///
    /// ```
    /// use sagiri_core::key::{Key, Scheme};
    /// use sagiri_core::pseudo::Pseudonymizer;
    ///
    /// let a = Key::generate()?;
    /// let b = Key::generate()?;
    /// assert_eq!(a.scheme(), Scheme::NEWEST);
    ///
    /// // Two fresh keys give unrelated values.
    /// let derive = |k: &Key| {
    ///     let mut out = [0u8; 16];
    ///     Pseudonymizer::new(k).stream("doc", b"seed").fill(&mut out);
    ///     out
    /// };
    /// assert_ne!(derive(&a), derive(&b));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn generate() -> Result<Key, KeyError> {
        let mut b = [0u8; KEY_LEN];
        getrandom::fill(&mut b).map_err(KeyError::Random)?;
        let key = Key::from_bytes(b).with_scheme(Scheme::NEWEST);
        zeroize::Zeroize::zeroize(&mut b);
        Ok(key)
    }

    /// Wraps existing key bytes, with [`Scheme::V1`] like a key file without a scheme line.
    ///
    /// Any 32 bytes are a valid key. The same bytes under the same scheme always give the
    /// same replacements.
    ///
    /// ```
    /// use sagiri_core::key::{Key, Scheme};
    ///
    /// // The test key of the golden vectors: 0x00, 0x01, … 0x1f.
    /// let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
    /// assert_eq!(key.scheme(), Scheme::V1);
    /// assert_eq!(format!("{key:?}"), "Key(<redacted>, sagiri/v1)");
    /// ```
    pub fn from_bytes(bytes: [u8; 32]) -> Key {
        Key {
            bytes: Zeroizing::new(bytes),
            scheme: Scheme::V1,
        }
    }

    /// The same key bytes under another scheme.
    ///
    /// ```
    /// use sagiri_core::key::{Key, Scheme};
    /// use sagiri_core::pseudo::Pseudonymizer;
    ///
    /// let bytes: [u8; 32] = std::array::from_fn(|i| i as u8);
    /// let v1 = Key::from_bytes(bytes);
    /// let v2 = Key::from_bytes(bytes).with_scheme(Scheme::V2);
    /// assert_eq!(v2.scheme(), Scheme::V2);
    /// let derive = |k: &Key| Pseudonymizer::new(k).mimic("doc", b"seed", "abc123");
    /// assert_ne!(derive(&v1), derive(&v2));
    /// ```
    pub fn with_scheme(self, scheme: Scheme) -> Key {
        Key { scheme, ..self }
    }

    /// The scheme the key is used with.
    ///
    /// ```
    /// use sagiri_core::key::{Key, Scheme};
    ///
    /// let key = Key::from_bytes(std::array::from_fn(|i| i as u8));
    /// assert_eq!(key.scheme(), Scheme::V1);
    /// assert_eq!(key.with_scheme(Scheme::NEWEST).scheme(), Scheme::V2);
    /// ```
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    pub(crate) fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.bytes
    }

    /// Loads the key at `path`, creating it (and parent directories) if missing.
    ///
    /// A loaded key has the scheme its file names, [`Scheme::V1`] if the file names none.
    /// A new key is generated from the operating system's random source and gets
    /// [`Scheme::NEWEST`], which its file records. Missing parent
    /// directories are created with mode `0700`, the file with mode `0600`. The file
    /// appears atomically: a concurrent caller sees either no file or the whole key, and
    /// two callers racing to create it end up with the same key.
    ///
    /// # Errors
    ///
    /// - [`KeyError::Malformed`] if the file exists but is not 64 lowercase hex
    ///   characters and a newline, optionally followed by a scheme line.
    /// - [`KeyError::UnknownScheme`] if the scheme line names a scheme this version does
    ///   not know.
    /// - [`KeyError::InsecurePermissions`] if group or others have any access to the file.
    /// - [`KeyError::Io`] if a directory or the file cannot be created, read or written.
    /// - [`KeyError::Random`] if a new key is needed and no random bytes are available.
    ///
    /// ```
    /// use sagiri_core::key::{Key, Scheme};
    /// use sagiri_core::pseudo::Pseudonymizer;
    /// use std::os::unix::fs::PermissionsExt;
    ///
    /// let dir = tempfile::tempdir()?;
    /// let path = dir.path().join("sagiri/key");
    ///
    /// let first = Key::load_or_create(&path)?; // creates the file
    /// let mode = std::fs::metadata(&path)?.permissions().mode();
    /// assert_eq!(mode & 0o777, 0o600);
    ///
    /// let again = Key::load_or_create(&path)?; // loads the same key
    /// assert_eq!(again.scheme(), Scheme::NEWEST);
    /// let derive = |k: &Key| Pseudonymizer::new(k).mimic("doc", b"seed", "abc123");
    /// assert_eq!(derive(&first), derive(&again));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn load_or_create(path: &Path) -> Result<Key, KeyError> {
        let io_err = |source| KeyError::Io {
            path: path.to_path_buf(),
            source,
        };
        match fs::symlink_metadata(path) {
            Ok(_) => return load(path),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err(e)),
        }
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(io_err)?;
        }
        let key = Key::generate()?;
        // Write a private temp file first and publish it with an atomic hard link, so a
        // concurrent reader never sees a partial key and a failed write leaves nothing behind.
        match write_then(path, &key, |tmp| fs::hard_link(tmp, path))? {
            Ok(()) => Ok(key),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => load(path),
            Err(e) => Err(io_err(e)),
        }
    }

    /// Moves the key at `path` to [`Scheme::NEWEST`]. Every replacement of the key changes.
    ///
    /// The key bytes stay the same; only the scheme line of the file is rewritten. The new
    /// file replaces the old one atomically and has mode `0600`. If `path` is a symbolic
    /// link, the file it points to is rewritten. A key that already uses the newest scheme
    /// is left alone. Nothing is created: a missing file is an error.
    ///
    /// The new file is a new inode. Other hard links to the old file keep the old content
    /// and so the old scheme. Just before the rename, the move checks that the file is
    /// still the one it read and fails otherwise. The check narrows a race with another
    /// process that replaces the file, but does not close it: a replacement between the
    /// check and the rename is overwritten.
    ///
    /// # Errors
    ///
    /// The errors of loading the file (see [`load_or_create`](Self::load_or_create)), and
    /// [`KeyError::Io`] if the file is missing, cannot be rewritten or was replaced during
    /// the move.
    ///
    /// ```
    /// use sagiri_core::key::{Key, Scheme, Upgrade};
    /// use std::io::Write;
    /// use std::os::unix::fs::OpenOptionsExt;
    ///
    /// let dir = tempfile::tempdir()?;
    /// let path = dir.path().join("key");
    /// // A key file without a scheme line, as Sagiri 0.1 writes it.
    /// let hex: String = (0u8..32).map(|b| format!("{b:02x}")).collect();
    /// std::fs::OpenOptions::new()
    ///     .write(true)
    ///     .create_new(true)
    ///     .mode(0o600)
    ///     .open(&path)?
    ///     .write_all(format!("{hex}\n").as_bytes())?;
    /// assert_eq!(Key::load_or_create(&path)?.scheme(), Scheme::V1);
    ///
    /// assert_eq!(Key::upgrade_scheme(&path)?, Upgrade::Moved { from: Scheme::V1 });
    /// assert_eq!(Key::load_or_create(&path)?.scheme(), Scheme::V2);
    /// assert_eq!(Key::upgrade_scheme(&path)?, Upgrade::AlreadyNewest);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn upgrade_scheme(path: &Path) -> Result<Upgrade, KeyError> {
        let io_err = |source| KeyError::Io {
            path: path.to_path_buf(),
            source,
        };
        // Resolve first and read the resolved file, so that the file read is the one
        // replaced even if a symbolic link on the way changes.
        let target = fs::canonicalize(path).map_err(io_err)?;
        let loaded = load_file(&target)?;
        let from = loaded.key.scheme();
        if from == Scheme::NEWEST {
            return Ok(Upgrade::AlreadyNewest);
        }
        let key = loaded.key.with_scheme(Scheme::NEWEST);
        write_then(&target, &key, |tmp| {
            replace_if_unchanged(tmp, &target, (loaded.dev, loaded.ino))
        })?
        .map_err(io_err)?;
        Ok(Upgrade::Moved { from })
    }
}

/// Renames `tmp` over `target` unless `target` is no longer the file `id` (device, inode)
/// names, so that a file that replaced the one read in the meantime is not overwritten.
fn replace_if_unchanged(tmp: &Path, target: &Path, id: (u64, u64)) -> io::Result<()> {
    let now = fs::symlink_metadata(target)?;
    if (now.dev(), now.ino()) != id {
        return Err(io::Error::other(
            "the key file was replaced during the move",
        ));
    }
    fs::rename(tmp, target)
}

/// Writes the key file content of `key` to a new private temp file next to `path`, calls
/// `publish` with the temp file and removes the temp file afterwards.
///
/// The outer error is a failure to get random bytes for the temp file name, the inner one
/// a failure to write or publish the file.
fn write_then(
    path: &Path,
    key: &Key,
    publish: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<io::Result<()>, KeyError> {
    let mut suffix = [0u8; 8];
    getrandom::fill(&mut suffix).map_err(KeyError::Random)?;
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(format!(".tmp{:016x}", u64::from_be_bytes(suffix)));
    let tmp = path.with_file_name(tmp_name);
    let written = (|| {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(&encode(key))?;
        f.sync_all()?;
        publish(&tmp)
    })();
    let _ = fs::remove_file(&tmp);
    Ok(written)
}

/// The key file content: the key line, and a scheme line unless the scheme is
/// [`Scheme::V1`], so that a `sagiri/v1` file keeps the format of Sagiri 0.1.
fn encode(key: &Key) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(Vec::with_capacity(MAX_FILE));
    for b in key.as_bytes() {
        out.push(HEX[(b >> 4) as usize]);
        out.push(HEX[(b & 15) as usize]);
    }
    out.push(b'\n');
    if key.scheme() != Scheme::V1 {
        out.extend_from_slice(MARK);
        out.extend_from_slice(key.scheme().label().as_bytes());
        out.push(b'\n');
    }
    out
}

/// A loaded key and the identity (device and inode) of the file it was read from.
struct Loaded {
    key: Key,
    dev: u64,
    ino: u64,
}

fn load(path: &Path) -> Result<Key, KeyError> {
    load_file(path).map(|l| l.key)
}

fn load_file(path: &Path) -> Result<Loaded, KeyError> {
    let io_err = |source| KeyError::Io {
        path: path.to_path_buf(),
        source,
    };
    let mut file = fs::File::open(path).map_err(io_err)?;
    let meta = file.metadata().map_err(io_err)?;
    if meta.mode() & 0o077 != 0 {
        return Err(KeyError::InsecurePermissions {
            path: path.to_path_buf(),
        });
    }
    let malformed = || KeyError::Malformed {
        path: path.to_path_buf(),
    };
    // Read at most one byte more than the longest file, so a huge file is cheap to reject.
    let mut buf = Zeroizing::new(Vec::with_capacity(MAX_FILE + 1));
    (&mut file)
        .take((MAX_FILE + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(io_err)?;
    if buf.len() < KEY_LEN * 2 + 1 || buf[KEY_LEN * 2] != b'\n' {
        return Err(malformed());
    }
    let mut bytes = Zeroizing::new([0u8; KEY_LEN]);
    for (i, byte) in bytes.iter_mut().enumerate() {
        let hi = nibble(buf[2 * i]).ok_or_else(malformed)?;
        let lo = nibble(buf[2 * i + 1]).ok_or_else(malformed)?;
        *byte = hi << 4 | lo;
    }
    let rest = &buf[KEY_LEN * 2 + 1..];
    let scheme = if rest.is_empty() {
        Scheme::V1
    } else {
        // Anything after the key line must be one scheme line with a label of the form
        // `sagiri/v<digits>`. Such a label that this version does not know, or one too long
        // to read, comes from a newer Sagiri; any other line is malformed.
        let label = rest.strip_prefix(MARK).ok_or_else(malformed)?;
        let unknown = || KeyError::UnknownScheme {
            path: path.to_path_buf(),
        };
        let (label, complete) = match label.strip_suffix(b"\n") {
            Some(label) if buf.len() <= MAX_FILE => (label, true),
            // Too long to read; the newline of a file one byte too long is not label.
            _ if buf.len() > MAX_FILE => (label.strip_suffix(b"\n").unwrap_or(label), false),
            _ => return Err(malformed()),
        };
        if !is_label_form(label) {
            return Err(malformed());
        }
        if !complete {
            return Err(unknown());
        }
        std::str::from_utf8(label)
            .ok()
            .and_then(Scheme::from_label)
            .ok_or_else(unknown)?
    };
    Ok(Loaded {
        key: Key::from_bytes(*bytes).with_scheme(scheme),
        dev: meta.dev(),
        ino: meta.ino(),
    })
}

/// True if `label` has the form of a scheme label: `sagiri/v` and one or more digits.
fn is_label_form(label: &[u8]) -> bool {
    label
        .strip_prefix(b"sagiri/v")
        .is_some_and(|n| !n.is_empty() && n.iter().all(u8::is_ascii_digit))
}

fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

/// Key file location: the flag, else `SAGIRI_KEY_FILE`, else `<data dir>/key`.
///
/// `env` looks up environment variables; pass `&|k| std::env::var_os(k)` for the process
/// environment. An empty `SAGIRI_KEY_FILE` counts as unset. The data directory is the one
/// of [`data_dir_with`]. Only the path is computed; nothing is read or created.
///
/// # Errors
///
/// [`PathError::NoHome`] if neither the flag nor `SAGIRI_KEY_FILE` is given and the data
/// directory needs `HOME`, which is unset, empty or relative.
///
/// ```
/// use sagiri_core::key::resolve_path;
/// use std::ffi::OsString;
///
/// let home = tempfile::tempdir()?;
/// let env = |k: &str| (k == "HOME").then(|| OsString::from(home.path()));
///
/// let path = resolve_path(None, &env)?;
/// assert_eq!(path, home.path().join(".local/share/sagiri/key"));
///
/// // A flag wins over everything else.
/// let flag = home.path().join("other-key");
/// assert_eq!(resolve_path(Some(&flag), &env)?, flag);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn resolve_path(
    flag: Option<&Path>,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, PathError> {
    if let Some(p) = flag {
        return Ok(p.to_path_buf());
    }
    if let Some(v) = env("SAGIRI_KEY_FILE").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(v));
    }
    Ok(data_dir_with(env)?.join("key"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const GOOD: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

    fn mode(p: &Path) -> u32 {
        fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    fn write_private(path: &Path, content: &[u8]) {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .unwrap();
        f.write_all(content).unwrap();
    }

    #[test]
    fn creates_file_and_dirs_with_private_modes_and_reloads() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a/b/key");
        let k1 = Key::load_or_create(&path).unwrap();
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(mode(path.parent().unwrap().parent().unwrap()), 0o700);
        let k2 = Key::load_or_create(&path).unwrap();
        assert_eq!(k1.as_bytes(), k2.as_bytes());
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.len(), 65 + "scheme sagiri/v2\n".len());
        // No temp file is left behind.
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn new_key_gets_the_newest_scheme() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("key");
        let created = Key::load_or_create(&path).unwrap();
        assert_eq!(created.scheme(), Scheme::NEWEST);
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1], format!("scheme {}", Scheme::NEWEST.label()));
        assert_eq!(Key::load_or_create(&path).unwrap().scheme(), Scheme::NEWEST);
        assert_eq!(Key::generate().unwrap().scheme(), Scheme::NEWEST);
    }

    #[test]
    fn unmarked_key_is_v1() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("key");
        write_private(&path, format!("{GOOD}\n").as_bytes());
        let key = Key::load_or_create(&path).unwrap();
        assert_eq!(key.scheme(), Scheme::V1);
        assert_eq!(Key::from_bytes([0; 32]).scheme(), Scheme::V1);
        // An explicit mark of a known label is read as well.
        let marked = tmp.path().join("marked");
        write_private(&marked, format!("{GOOD}\nscheme sagiri/v1\n").as_bytes());
        assert_eq!(Key::load_or_create(&marked).unwrap().scheme(), Scheme::V1);
        let v2 = tmp.path().join("v2");
        write_private(&v2, format!("{GOOD}\nscheme sagiri/v2\n").as_bytes());
        let v2 = Key::load_or_create(&v2).unwrap();
        assert_eq!(v2.scheme(), Scheme::V2);
        assert_eq!(v2.as_bytes(), key.as_bytes());
    }

    #[test]
    fn unknown_scheme_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        // A label too long to read: the part that is read has the form of a label.
        let long = format!("{GOOD}\nscheme sagiri/v{}\n", "9".repeat(300));
        // The longest file that is read whole, and one byte more, which ends in its newline.
        let longest = format!("{GOOD}\nscheme sagiri/v{}\n", "9".repeat(112));
        let one_more = format!("{GOOD}\nscheme sagiri/v{}\n", "9".repeat(113));
        assert_eq!((longest.len(), one_more.len()), (MAX_FILE, MAX_FILE + 1));
        let cases = [
            format!("{GOOD}\nscheme sagiri/v3\n"),
            format!("{GOOD}\nscheme sagiri/v10\n"),
            long,
            longest,
            one_more,
        ];
        for (i, content) in cases.iter().enumerate() {
            let path = tmp.path().join(format!("key{i}"));
            write_private(&path, content.as_bytes());
            let err = Key::load_or_create(&path).unwrap_err();
            assert!(matches!(err, KeyError::UnknownScheme { .. }), "case {i}");
            let msg = err.to_string();
            assert!(msg.contains(path.to_str().unwrap()), "case {i}");
            assert!(msg.contains("newer Sagiri"), "case {i}");
            // No content of the file: neither key bytes nor the label.
            assert!(!msg.contains(&GOOD[..16]), "case {i}");
            assert!(!msg.contains("sagiri/v"), "case {i}");
            assert!(!msg.contains("scheme sagiri"), "case {i}");
            assert!(!msg.contains("999"), "case {i}");
            // The file is left alone.
            assert_eq!(fs::read_to_string(&path).unwrap(), *content, "case {i}");
        }
    }

    #[test]
    fn upgrade_rewrites_the_mark_only() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("key");
        write_private(&path, format!("{GOOD}\n").as_bytes());
        let before = Key::load_or_create(&path).unwrap();
        assert_eq!(
            Key::upgrade_scheme(&path).unwrap(),
            Upgrade::Moved { from: Scheme::V1 }
        );
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("{GOOD}\nscheme sagiri/v2\n")
        );
        assert_eq!(mode(&path), 0o600);
        let after = Key::load_or_create(&path).unwrap();
        assert_eq!(after.as_bytes(), before.as_bytes());
        assert_eq!(after.scheme(), Scheme::V2);
        // A second move does nothing.
        assert_eq!(Key::upgrade_scheme(&path).unwrap(), Upgrade::AlreadyNewest);
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn upgrade_follows_a_symlink_and_creates_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        write_private(&real, format!("{GOOD}\n").as_bytes());
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        Key::upgrade_scheme(&link).unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(Key::load_or_create(&real).unwrap().scheme(), Scheme::V2);

        let missing = tmp.path().join("missing");
        assert!(matches!(
            Key::upgrade_scheme(&missing),
            Err(KeyError::Io { .. })
        ));
        assert!(!missing.exists());
    }

    #[test]
    fn upgrade_refuses_what_load_refuses() {
        let tmp = tempfile::tempdir().unwrap();
        let unknown = tmp.path().join("unknown");
        let content = format!("{GOOD}\nscheme sagiri/v3\n");
        write_private(&unknown, content.as_bytes());
        assert!(matches!(
            Key::upgrade_scheme(&unknown),
            Err(KeyError::UnknownScheme { .. })
        ));
        assert_eq!(fs::read_to_string(&unknown).unwrap(), content);
        let open = tmp.path().join("open");
        write_private(&open, format!("{GOOD}\n").as_bytes());
        fs::set_permissions(&open, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(
            Key::upgrade_scheme(&open),
            Err(KeyError::InsecurePermissions { .. })
        ));
    }

    #[test]
    fn concurrent_creation_yields_one_key_and_one_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("d/key");
        let keys: Vec<[u8; 32]> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..8)
                .map(|_| s.spawn(|| *Key::load_or_create(&path).unwrap().as_bytes()))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(keys.iter().all(|k| *k == keys[0]));
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn rejects_group_or_other_permissions() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("key");
        Key::load_or_create(&path).unwrap();
        for m in [0o644, 0o640, 0o604, 0o660] {
            fs::set_permissions(&path, fs::Permissions::from_mode(m)).unwrap();
            assert!(matches!(
                Key::load_or_create(&path),
                Err(KeyError::InsecurePermissions { .. })
            ));
        }
        let msg = Key::load_or_create(&path).unwrap_err().to_string();
        assert!(msg.contains("chmod 600"));
        assert!(msg.contains(path.to_str().unwrap()));
    }

    #[test]
    fn rejects_malformed_files_without_leaking_content() {
        let good = GOOD;
        let cases = [
            good[..63].to_string() + "\n",
            good.to_string() + "00\n",
            good.to_uppercase() + "\n",
            good.replace("00", "zz") + "\n",
            good.to_string(),
            good.to_string() + "\r\n",
            String::new(),
            good.to_string() + "\n\n",
            good.to_string() + "\n" + good + "\n",
            good.to_string() + "\nscheme=sagiri/v2\n",
            good.to_string() + "\nscheme sagiri/v2",
            good.to_string() + "\nscheme sagiri/v2\nscheme sagiri/v2\n",
            good.replace("00", "zz") + "\nscheme sagiri/v2\n",
            // Lines that are no scheme label, so no newer Sagiri wrote them.
            good.to_string() + "\nscheme \n",
            good.to_string() + "\nscheme sagiri/v\n",
            good.to_string() + "\nscheme sagiri/v2 \n",
            good.to_string() + "\nscheme sagiri/v2\r\n",
            good.to_string() + "\nscheme SAGIRI/V2\n",
            good.to_string() + "\nscheme sagiri/x2\n",
            // Too long to read, and the part that is read is no label.
            good.to_string() + "\nscheme sagiri/" + &"x".repeat(300) + "\n",
        ];
        let tmp = tempfile::tempdir().unwrap();
        for (i, content) in cases.iter().enumerate() {
            let path = tmp.path().join(format!("key{i}"));
            write_private(&path, content.as_bytes());
            let err = Key::load_or_create(&path).unwrap_err();
            assert!(matches!(err, KeyError::Malformed { .. }), "case {i}");
            let msg = err.to_string();
            assert!(!msg.contains(&good[..16]), "case {i}");
            assert!(!msg.contains("xxx"), "case {i}");
            assert!(msg.contains(path.to_str().unwrap()));
        }
    }

    #[test]
    fn upgrade_leaves_a_replaced_file_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("key");
        write_private(&path, format!("{GOOD}\n").as_bytes());
        let meta = fs::metadata(&path).unwrap();
        let id = (meta.dev(), meta.ino());
        // Another file takes the place of the one read.
        let other = tmp.path().join("other");
        write_private(&other, b"other\n");
        fs::rename(&other, &path).unwrap();
        let new = tmp.path().join("new");
        write_private(&new, b"new\n");
        assert!(replace_if_unchanged(&new, &path, id).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "other\n");
        // The file read is still in place: it is replaced.
        let meta = fs::metadata(&path).unwrap();
        replace_if_unchanged(&new, &path, (meta.dev(), meta.ino())).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
    }

    #[test]
    fn upgrade_leaves_other_hard_links_on_the_old_scheme() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("key");
        write_private(&path, format!("{GOOD}\n").as_bytes());
        let link = tmp.path().join("link");
        fs::hard_link(&path, &link).unwrap();
        Key::upgrade_scheme(&path).unwrap();
        assert_eq!(Key::load_or_create(&path).unwrap().scheme(), Scheme::V2);
        assert_eq!(Key::load_or_create(&link).unwrap().scheme(), Scheme::V1);
    }

    #[test]
    fn valid_file_loads() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("key");
        write_private(
            &path,
            b"000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f\n",
        );
        let k = Key::load_or_create(&path).unwrap();
        let expected: Vec<u8> = (0..32).collect();
        assert_eq!(&k.as_bytes()[..], &expected[..]);
    }

    #[test]
    fn debug_is_redacted() {
        let k = Key::from_bytes([0xab; 32]);
        let s = format!("{k:?}");
        assert_eq!(s, "Key(<redacted>, sagiri/v1)");
        assert!(!s.contains("ab"));
        let s = format!("{:?}", Key::from_bytes([0xab; 32]).with_scheme(Scheme::V2));
        assert_eq!(s, "Key(<redacted>, sagiri/v2)");
    }

    #[test]
    fn generate_gives_different_keys() {
        let a = Key::generate().unwrap();
        let b = Key::generate().unwrap();
        assert_ne!(a.as_bytes(), b.as_bytes());
    }

    #[test]
    fn resolve_path_order() {
        let env = |k: &str| match k {
            "SAGIRI_KEY_FILE" => Some(OsString::from("/env/key")),
            "XDG_DATA_HOME" => Some(OsString::from("/xdg")),
            "HOME" => Some(OsString::from("/home/u")),
            _ => None,
        };
        let flag = Path::new("/flag/key");
        assert_eq!(resolve_path(Some(flag), &env).unwrap(), flag);
        assert_eq!(resolve_path(None, &env).unwrap(), PathBuf::from("/env/key"));
        let env2 = |k: &str| match k {
            "SAGIRI_KEY_FILE" => Some(OsString::new()),
            "XDG_DATA_HOME" => Some(OsString::from("/xdg")),
            _ => None,
        };
        assert_eq!(
            resolve_path(None, &env2).unwrap(),
            PathBuf::from("/xdg/sagiri/key")
        );
        let env3 = |k: &str| (k == "HOME").then(|| OsString::from("/home/u"));
        assert_eq!(
            resolve_path(None, &env3).unwrap(),
            PathBuf::from("/home/u/.local/share/sagiri/key")
        );
        let none = |_: &str| None;
        assert!(matches!(resolve_path(None, &none), Err(PathError::NoHome)));
    }
}
