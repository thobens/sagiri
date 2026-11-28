//! The scheme of the key file, and its explicit move to the newest scheme, through all
//! three binaries.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;

use assert_cmd::Command;
use predicates::str::contains;
use tempfile::TempDir;

/// The test key 0x00..=0x1f, as Sagiri 0.1 writes a key file: no scheme line.
const KEY_V1: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f\n";
const INPUT: &[u8] = b"gateway 10.1.2.3 is down\n";
/// The golden vector of 10.1.2.3 under `sagiri/v1` (`golden_ip.rs`).
const OUT_V1: &str = "gateway 10.154.112.225 is down\n";
/// The golden vector of 10.1.2.3 under `sagiri/v2` (`golden_v2.rs`).
const OUT_V2: &str = "gateway 10.158.50.105 is down\n";

/// A command that never sees the real environment: key, config and runtime locations
/// point into `home`, and no display is reachable.
fn command(bin: &str, home: &Path) -> Command {
    let mut cmd = Command::cargo_bin(bin).unwrap();
    cmd.env_remove("SAGIRI_KEY_FILE")
        .env_remove("SAGIRI_CONFIG")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env("HOME", home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_RUNTIME_DIR", home.join("run"));
    cmd
}

fn write_private(path: &Path, content: &str) {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap()
        .write_all(content.as_bytes())
        .unwrap();
}

/// The output of `bin` for `INPUT` with the key file `key`.
fn obfuscate(bin: &str, home: &Path, key: &Path) -> String {
    let out = command(bin, home)
        .arg("--key-file")
        .arg(key)
        .write_stdin(INPUT)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    String::from_utf8(out).unwrap()
}

/// Runs the move through `bin` and returns its stdout.
fn upgrade(bin: &str, home: &Path, key: &Path) -> String {
    let mut cmd = command(bin, home);
    if bin == "sagiri-session" {
        cmd.arg("upgrade-scheme").arg("--key-file").arg(key);
    } else {
        cmd.arg("--upgrade-scheme").arg("--key-file").arg(key);
    }
    let out = cmd.assert().success().get_output().stdout.clone();
    String::from_utf8(out).unwrap()
}

#[test]
fn move_changes_the_output_once_and_on_purpose() {
    for bin in ["sagiri", "sagiri-cli", "sagiri-session"] {
        let dir = TempDir::new().unwrap();
        let key = dir.path().join("key");
        write_private(&key, KEY_V1);

        // Before the move: the replacements of today, on every run, in both filters.
        for _ in 0..2 {
            assert_eq!(obfuscate("sagiri", dir.path(), &key), OUT_V1, "{bin}");
            assert_eq!(obfuscate("sagiri-cli", dir.path(), &key), OUT_V1, "{bin}");
        }
        // Using the key does not move it.
        assert_eq!(fs::read_to_string(&key).unwrap(), KEY_V1, "{bin}");

        let line = upgrade(bin, dir.path(), &key);
        assert_eq!(line.lines().count(), 1, "{bin}: {line}");
        assert!(line.contains(key.to_str().unwrap()), "{bin}: {line}");
        assert!(line.contains("every replacement changes"), "{bin}: {line}");
        assert!(!line.contains("000102"), "{bin}: {line}");

        // After the move: other replacements, and the same ones on every run.
        for _ in 0..2 {
            assert_eq!(obfuscate("sagiri", dir.path(), &key), OUT_V2, "{bin}");
            assert_eq!(obfuscate("sagiri-cli", dir.path(), &key), OUT_V2, "{bin}");
        }
        assert_ne!(OUT_V1, OUT_V2);

        // A second move changes nothing.
        let again = upgrade(bin, dir.path(), &key);
        assert!(again.contains("nothing changed"), "{bin}: {again}");
        assert_eq!(obfuscate("sagiri", dir.path(), &key), OUT_V2, "{bin}");
    }
}

#[test]
fn move_of_a_missing_key_file_fails_and_creates_nothing() {
    for bin in ["sagiri", "sagiri-cli", "sagiri-session"] {
        let dir = TempDir::new().unwrap();
        let key = dir.path().join("key");
        let mut cmd = command(bin, dir.path());
        if bin == "sagiri-session" {
            cmd.arg("upgrade-scheme");
        } else {
            cmd.arg("--upgrade-scheme");
        }
        cmd.arg("--key-file")
            .arg(&key)
            .assert()
            .code(1)
            .stderr(contains(key.to_str().unwrap()));
        assert!(!key.exists(), "{bin}");
    }
}

#[test]
fn new_key_file_records_the_newest_scheme() {
    let dir = TempDir::new().unwrap();
    let key = dir.path().join("key");
    obfuscate("sagiri", dir.path(), &key);
    let text = fs::read_to_string(&key).unwrap();
    assert_eq!(text.lines().nth(1), Some("scheme sagiri/v2"));
    assert!(upgrade("sagiri", dir.path(), &key).contains("already uses sagiri/v2"));
}

#[test]
fn unknown_scheme_exits_1_without_content() {
    for bin in ["sagiri", "sagiri-cli"] {
        let dir = TempDir::new().unwrap();
        let key = dir.path().join("key");
        write_private(&key, &format!("{KEY_V1}scheme sagiri/v7\n"));
        let out = command(bin, dir.path())
            .arg("--key-file")
            .arg(&key)
            .write_stdin(INPUT)
            .assert()
            .code(1)
            .get_output()
            .clone();
        assert!(out.stdout.is_empty(), "{bin}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains(key.to_str().unwrap()), "{bin}: {err}");
        assert!(err.contains("newer Sagiri"), "{bin}: {err}");
        assert!(
            !err.contains("000102") && !err.contains("sagiri/v"),
            "{bin}: {err}"
        );
    }
}

#[test]
fn upgrade_flag_does_not_combine_with_obfuscation_flags() {
    let dir = TempDir::new().unwrap();
    command("sagiri-cli", dir.path())
        .args(["--upgrade-scheme", "--in", "stdin"])
        .assert()
        .code(2);
}
