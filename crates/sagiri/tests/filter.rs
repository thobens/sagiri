use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tempfile::TempDir;

#[path = "helpers/filter.rs"]
mod helper;
use helper::sagiri;

fn run(home: &Path, key: &Path, input: &[u8]) -> Vec<u8> {
    sagiri(home)
        .arg("--key-file")
        .arg(key)
        .write_stdin(input.to_vec())
        .assert()
        .success()
        .get_output()
        .stdout
        .clone()
}

/// The text between `prefix` and `suffix` in `out`.
fn between<'a>(out: &'a str, prefix: &str, suffix: &str) -> &'a str {
    let rest = out.strip_prefix(prefix).expect("prefix kept");
    rest.strip_suffix(suffix).expect("suffix kept")
}

#[test]
fn reference_example_is_consistent_across_runs() {
    let dir = TempDir::new().unwrap();
    let key = dir.path().join("key");
    let a = String::from_utf8(run(dir.path(), &key, b"server 198.51.100.7 is down")).unwrap();
    let b = String::from_utf8(run(dir.path(), &key, b"ping 198.51.100.7 failed")).unwrap();
    let ra = between(&a, "server ", " is down");
    let rb = between(&b, "ping ", " failed");
    assert_eq!(ra, rb);
    assert_ne!(ra, "198.51.100.7");
    assert!(ra.parse::<std::net::Ipv4Addr>().is_ok());
}

#[test]
fn different_keys_give_different_replacements() {
    let dir = TempDir::new().unwrap();
    let a = run(
        dir.path(),
        &dir.path().join("k1"),
        b"host 198.51.100.7 up\n",
    );
    let b = run(
        dir.path(),
        &dir.path().join("k2"),
        b"host 198.51.100.7 up\n",
    );
    assert_ne!(a, b);
}

#[test]
fn text_without_findings_is_unchanged() {
    let dir = TempDir::new().unwrap();
    let key = dir.path().join("key");
    for input in [
        &b"hello world, nothing to see"[..],
        b"line one\r\nline two\r\n",
        b"trailing newline\n",
        b"\n\n",
    ] {
        assert_eq!(run(dir.path(), &key, input), input);
    }
}

#[test]
fn empty_input_gives_empty_output() {
    let dir = TempDir::new().unwrap();
    assert!(run(dir.path(), &dir.path().join("key"), b"").is_empty());
}

#[test]
fn key_is_created_under_xdg_data_home() {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("xdg-data");
    sagiri(dir.path())
        .env("XDG_DATA_HOME", &data)
        .write_stdin("a 198.51.100.7 b\n")
        .assert()
        .success();
    let key = data.join("sagiri/key");
    let mode = fs::metadata(&key).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn relative_home_creates_no_key() {
    let dir = TempDir::new().unwrap();
    let out = assert_cmd::Command::cargo_bin("sagiri")
        .unwrap()
        .current_dir(dir.path())
        .env_remove("SAGIRI_KEY_FILE")
        .env_remove("SAGIRI_CONFIG")
        .env_remove("XDG_DATA_HOME")
        .env_remove("XDG_CONFIG_HOME")
        .env("HOME", "relhome")
        .write_stdin("a 198.51.100.7 b\n")
        .assert()
        .code(1)
        .get_output()
        .clone();
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("HOME"), "{stderr}");
    assert!(!stderr.contains("198.51.100.7"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn env_key_file_is_used() {
    let dir = TempDir::new().unwrap();
    let key = dir.path().join("from-env");
    sagiri(dir.path())
        .env("SAGIRI_KEY_FILE", &key)
        .write_stdin("a 198.51.100.7 b\n")
        .assert()
        .success();
    assert!(key.exists());
    assert!(!dir.path().join("data/sagiri/key").exists());
}

#[test]
fn flag_wins_over_env() {
    let dir = TempDir::new().unwrap();
    let env_key = dir.path().join("from-env");
    let flag_key = dir.path().join("from-flag");
    sagiri(dir.path())
        .env("SAGIRI_KEY_FILE", &env_key)
        .arg("--key-file")
        .arg(&flag_key)
        .write_stdin("a 198.51.100.7 b\n")
        .assert()
        .success();
    assert!(flag_key.exists());
    assert!(!env_key.exists());
}

#[test]
fn invalid_utf8_is_rejected() {
    let dir = TempDir::new().unwrap();
    let out = sagiri(dir.path())
        .arg("--key-file")
        .arg(dir.path().join("key"))
        .write_stdin(vec![b'a', 0xff, 0xfe, b'S', b'E', b'C', b'R', b'E', b'T'])
        .assert()
        .code(1)
        .get_output()
        .clone();
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("UTF-8"));
    assert!(!stderr.contains("SECRET"));
}

#[test]
fn insecure_key_file_is_rejected() {
    let dir = TempDir::new().unwrap();
    let key = dir.path().join("key");
    fs::write(&key, format!("{}\n", "ab".repeat(32))).unwrap();
    fs::set_permissions(&key, fs::Permissions::from_mode(0o644)).unwrap();
    let out = sagiri(dir.path())
        .arg("--key-file")
        .arg(&key)
        .write_stdin("a 198.51.100.7 b\n")
        .assert()
        .code(1)
        .get_output()
        .clone();
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.starts_with("sagiri: "));
    assert!(stderr.contains(key.to_str().unwrap()));
}

#[test]
fn large_input() {
    let dir = TempDir::new().unwrap();
    let mut input = String::new();
    let mut i = 0u32;
    while input.len() < 5 * 1024 * 1024 {
        input.push_str(&format!(
            "2026-11-12 10:00:{:02} INFO conn from 203.0.113.{} port {} ok\n",
            i % 60,
            i % 250 + 1,
            1024 + i % 5000
        ));
        i += 1;
    }
    let out = run(dir.path(), &dir.path().join("key"), input.as_bytes());
    let count = |b: &[u8]| b.iter().filter(|&&c| c == b'\n').count();
    assert_eq!(count(&out), count(input.as_bytes()));
    assert_ne!(out, input.as_bytes());
}

#[test]
fn io_error_cause_is_printed_once() {
    let dir = TempDir::new().unwrap();
    let blocker = dir.path().join("file");
    fs::write(&blocker, "x").unwrap();
    let key = blocker.join("sub/key");
    let out = sagiri(dir.path())
        .arg("--key-file")
        .arg(&key)
        .write_stdin("a b\n")
        .assert()
        .code(1)
        .get_output()
        .clone();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains(blocker.to_str().unwrap()));
    assert!(stderr.contains("(os error"));
    assert_eq!(stderr.matches("(os error").count(), 1, "{stderr}");
}
