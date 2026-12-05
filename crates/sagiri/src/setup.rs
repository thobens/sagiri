//! Turns options into an `Engine`. The single place that does so.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use sagiri_core::config::{self, Allowlist, Config};
use sagiri_core::engine::Engine;
use sagiri_core::key::{Key, Scheme, Upgrade, resolve_path};
use sagiri_core::pseudo::Pseudonymizer;
use sagiri_core::rule::{Kind, Rule};
use sagiri_core::rules::default_rules;
use sagiri_core::rules::ident::IdentifierRule;
use sagiri_core::rules::term::TermRule;

/// Settings that influence how the engine is built.
#[derive(Debug, Default)]
pub struct Options {
    /// Explicit key file (`--key-file`); wins over `SAGIRI_KEY_FILE` and the XDG path.
    pub key_file: Option<PathBuf>,
    /// Explicit config file (`--config`); wins over `SAGIRI_CONFIG` and the XDG path.
    pub config: Option<PathBuf>,
}

/// The engine and the config it was built from.
pub struct Loaded {
    pub engine: Engine,
    pub config: Config,
}

/// Loads the config, loads (or creates) the key and builds the engine.
pub fn build_engine(opts: &Options) -> anyhow::Result<Engine> {
    load(opts).map(|l| l.engine)
}

/// Like [`build_engine`], and also returns the config.
pub fn load(opts: &Options) -> anyhow::Result<Loaded> {
    let path = resolve_path(opts.key_file.as_deref(), &|k| std::env::var_os(k))
        .context("cannot locate the key file")?;
    let config = match config::resolve_path(opts.config.as_deref(), &|k| std::env::var_os(k))? {
        Some(p) => {
            let config = Config::load(&p)?;
            if let Some(line) = mode_warning(&p, &config) {
                eprintln!("{line}");
            }
            config
        }
        None => Config::default(),
    };
    let key = Key::load_or_create(&path)?;
    let mut rules: Vec<Box<dyn Rule>> = default_rules()
        .into_iter()
        .filter(|r| config.rules.enabled(r.kind()))
        .collect();
    // `[identifiers] enabled` replaces the formats that are on by default, and the
    // formats of `[[identifiers.custom]]` come after the built-in ones.
    let ids = &config.identifiers;
    if (ids.enabled.is_some() || !ids.custom.is_empty())
        && let Some(slot) = rules.iter_mut().find(|r| r.kind() == Kind::Identifier)
    {
        *slot = Box::new(IdentifierRule::new(ids.enabled.as_deref(), &ids.custom)?);
    }
    if config.rules.term && !config.terms.is_empty() {
        rules.insert(0, Box::new(TermRule::new(&config.terms)?));
    }
    let engine =
        Engine::new(Pseudonymizer::new(&key), rules).with_allowlist(Allowlist::new(&config.allow)?);
    Ok(Loaded { engine, config })
}

/// The warning for a config file with terms that group or others can access, if any.
///
/// Checked right after the file was read. The line names the path and nothing from the
/// file. A file without terms, or one whose mode cannot be read, gives no warning.
fn mode_warning(path: &Path, config: &Config) -> Option<String> {
    use std::os::unix::fs::PermissionsExt as _;
    if config.terms.is_empty() {
        return None;
    }
    let mode = std::fs::metadata(path).ok()?.permissions().mode();
    (mode & 0o077 != 0).then(|| {
        format!(
            "sagiri: warning: config file {} holds terms and group or others have access to it; \
             it should have mode 0600",
            path.display()
        )
    })
}

/// Moves the key file to the newest scheme, on the explicit request of the user.
///
/// Returns the one line to show: the key file and that every replacement changes, or that
/// nothing changed. A missing key file is an error; nothing is created.
pub fn upgrade_scheme(key_file: Option<&Path>) -> anyhow::Result<String> {
    let path =
        resolve_path(key_file, &|k| std::env::var_os(k)).context("cannot locate the key file")?;
    let newest = Scheme::NEWEST;
    Ok(match Key::upgrade_scheme(&path)? {
        Upgrade::Moved { .. } => format!(
            "key file {} now uses {newest}: every replacement changes from now on",
            path.display()
        ),
        Upgrade::AlreadyNewest => format!(
            "key file {} already uses {newest}; nothing changed",
            path.display()
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, OpenOptions};
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;

    #[test]
    fn load_returns_config() {
        let dir = tempfile::TempDir::new().unwrap();
        // The test key: bytes 0x00..=0x1f.
        let key_file = dir.path().join("key");
        let hex: String = (0u8..32).map(|b| format!("{b:02x}")).collect();
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&key_file)
            .unwrap()
            .write_all(format!("{hex}\n").as_bytes())
            .unwrap();
        let config = dir.path().join("config.toml");
        fs::write(&config, "[session]\nnotify = false\n").unwrap();
        let opts = Options {
            key_file: Some(key_file),
            config: Some(config),
        };
        let loaded = load(&opts).unwrap();
        // The key file has no scheme line, so this is `sagiri/v1`.
        assert!(!loaded.config.session.notify);
        // Golden vector from `golden_ip.rs`.
        assert_eq!(loaded.engine.obfuscate("10.1.2.3"), "10.154.112.225");
        assert_eq!(
            build_engine(&opts).unwrap().obfuscate("10.1.2.3"),
            "10.154.112.225"
        );
    }

    #[test]
    fn custom_identifier_formats_reach_the_engine() {
        let dir = tempfile::TempDir::new().unwrap();
        let key_file = dir.path().join("key");
        let hex: String = (0u8..32).map(|b| format!("{b:02x}")).collect();
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&key_file)
            .unwrap()
            .write_all(format!("{hex}\n").as_bytes())
            .unwrap();
        let config = dir.path().join("config.toml");
        fs::write(
            &config,
            "[[identifiers.custom]]\nid = \"acme_employee\"\npattern = \"EMP-######\"\n\
             separators = [\"-\", \"\"]\nchecksum = \"luhn\"\n",
        )
        .unwrap();
        let opts = Options {
            key_file: Some(key_file),
            config: Some(config.clone()),
        };
        let engine = build_engine(&opts).unwrap();
        // Golden vector from `golden_ident.rs`.
        assert_eq!(engine.obfuscate("EMP-123455"), "EMP-002964");
        // The built-in formats that are on by default still run.
        assert_ne!(engine.obfuscate("756.1234.5678.97"), "756.1234.5678.97");

        fs::write(
            &config,
            "[[identifiers.custom]]\nid = \"acme_employee\"\npattern = \"EMP-#####\"\n",
        )
        .unwrap();
        let msg = build_engine(&opts).err().unwrap().to_string();
        assert!(msg.contains("identifiers.custom[0].pattern"), "{msg}");
        assert!(!msg.contains("EMP"), "{msg}");
    }

    #[test]
    fn mode_warning_needs_terms_and_access_by_others() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "terms = [\"Project Falcon\"]\n").unwrap();
        let with_terms = Config::load(&path).unwrap();
        let without_terms = Config::default();
        for (mode, warns) in [
            (0o600, false),
            (0o400, false),
            (0o640, true),
            (0o604, true),
            (0o620, true),
            (0o601, true),
        ] {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            let line = mode_warning(&path, &with_terms);
            assert_eq!(line.is_some(), warns, "{mode:o}");
            if let Some(line) = line {
                assert!(!line.contains('\n'));
                assert!(line.contains(path.to_str().unwrap()));
                assert!(line.contains("0600"));
                assert!(!line.contains("Falcon"));
            }
            assert_eq!(mode_warning(&path, &without_terms), None, "{mode:o}");
        }
    }

    #[test]
    fn upgrade_scheme_reports_in_one_line() {
        let dir = tempfile::TempDir::new().unwrap();
        let key_file = dir.path().join("key");
        let hex: String = (0u8..32).map(|b| format!("{b:02x}")).collect();
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&key_file)
            .unwrap()
            .write_all(format!("{hex}\n").as_bytes())
            .unwrap();
        let moved = upgrade_scheme(Some(&key_file)).unwrap();
        assert!(!moved.contains('\n'));
        assert!(moved.contains(key_file.to_str().unwrap()));
        assert!(moved.contains("every replacement changes"));
        let again = upgrade_scheme(Some(&key_file)).unwrap();
        assert!(again.contains("nothing changed"));
        let config = dir.path().join("config.toml");
        fs::write(&config, "").unwrap();
        let opts = Options {
            key_file: Some(key_file),
            config: Some(config),
        };
        // Golden vector from `golden_v2.rs`.
        assert_eq!(
            build_engine(&opts).unwrap().obfuscate("10.1.2.3"),
            "10.158.50.105"
        );

        let missing = dir.path().join("missing");
        assert!(upgrade_scheme(Some(&missing)).is_err());
        assert!(!missing.exists());
    }
}
