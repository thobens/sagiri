use std::path::Path;

use assert_cmd::Command;
use predicates::str::contains;
use tempfile::TempDir;

/// A `sagiri-session` command that never sees the real environment: key, config and
/// runtime locations point into `home`, and no display is reachable.
fn session(home: &Path) -> Command {
    let mut cmd = Command::cargo_bin("sagiri-session").unwrap();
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

#[test]
fn no_command_exits_2() {
    let dir = TempDir::new().unwrap();
    session(dir.path())
        .assert()
        .code(2)
        .stdout("")
        .stderr(contains("Usage: sagiri-session"));
}

#[test]
fn client_without_daemon_exits_1() {
    let dir = TempDir::new().unwrap();
    let socket = dir.path().join("s.sock");
    session(dir.path())
        .arg("status")
        .arg("--socket")
        .arg(&socket)
        .assert()
        .code(1)
        .stdout("")
        .stderr(
            "sagiri-session: no session process is running; \
             start one with 'sagiri-session run'\n",
        );
}

#[test]
fn missing_runtime_dir_exits_1() {
    let dir = TempDir::new().unwrap();
    session(dir.path())
        .env_remove("XDG_RUNTIME_DIR")
        .arg("status")
        .assert()
        .code(1)
        .stdout("")
        .stderr(
            "sagiri-session: XDG_RUNTIME_DIR is not set to an absolute path; \
             use --socket <PATH>\n",
        );
}

/// `sagiri-session run` with a socket, key and config inside `home`.
fn run(home: &Path) -> Command {
    std::fs::write(home.join("config.toml"), "").unwrap();
    let mut cmd = session(home);
    cmd.arg("run")
        .arg("--socket")
        .arg(home.join("s.sock"))
        .arg("--key-file")
        .arg(home.join("key"))
        .arg("--config")
        .arg(home.join("config.toml"));
    cmd
}

#[cfg(target_os = "linux")]
#[test]
fn run_without_display_exits_1() {
    let dir = TempDir::new().unwrap();
    run(dir.path()).assert().code(1).stdout("").stderr(
        "sagiri-session: session mode is not available: no X display: DISPLAY is not set\n",
    );
    assert!(!dir.path().join("s.sock").exists());
    // The key was created where the flag pointed.
    assert!(dir.path().join("key").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn run_under_wayland_exits_1() {
    let dir = TempDir::new().unwrap();
    run(dir.path())
        .env("WAYLAND_DISPLAY", "wayland-0")
        .env("DISPLAY", ":0")
        .assert()
        .code(1)
        .stdout("")
        .stderr(
            "sagiri-session: session mode is not available: \
             Wayland sessions are not supported yet\n",
        );
    assert!(!dir.path().join("s.sock").exists());
}

/// A forwarded display (`ssh -X`) is reached over TCP and refused. The message gives the
/// reason, not the value.
#[cfg(target_os = "linux")]
#[test]
fn run_with_display_host_exits_1() {
    let dir = TempDir::new().unwrap();
    let output = run(dir.path())
        .env("DISPLAY", "localhost:10.0")
        .assert()
        .code(1)
        .stdout("")
        .stderr(contains(
            "has a host part and would be reached over the network",
        ))
        .get_output()
        .clone();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!stderr.contains("localhost:10.0"));
    assert!(!dir.path().join("s.sock").exists());
}

#[cfg(not(target_os = "linux"))]
#[test]
fn run_is_unsupported() {
    let dir = TempDir::new().unwrap();
    run(dir.path())
        .env("DISPLAY", ":0")
        .assert()
        .code(1)
        .stdout("")
        .stderr(
            "sagiri-session: session mode is not available: session mode needs Linux with X11\n",
        );
    assert!(!dir.path().join("s.sock").exists());
}

/// `run(home)` with `content` as the config file.
fn run_with_config(home: &Path, content: &str) -> Command {
    let cmd = run(home);
    std::fs::write(home.join("config.toml"), content).unwrap();
    cmd
}

#[test]
fn invalid_hotkey_exits_1() {
    let dir = TempDir::new().unwrap();
    run_with_config(dir.path(), "[session]\nhotkey = \"o\"\n")
        .assert()
        .code(1)
        .stdout("")
        .stderr("sagiri-session: session.hotkey needs ctrl, alt or super\n");
    assert!(!dir.path().join("s.sock").exists());
}

#[test]
fn valid_hotkey_reaches_backend_check() {
    let dir = TempDir::new().unwrap();
    let reason = if cfg!(target_os = "linux") {
        "no X display: DISPLAY is not set"
    } else {
        "session mode needs Linux with X11"
    };
    run_with_config(dir.path(), "[session]\nhotkey = \"ctrl+alt+o\"\n")
        .assert()
        .code(1)
        .stdout("")
        .stderr(format!(
            "sagiri-session: session mode is not available: {reason}\n"
        ));
    assert!(!dir.path().join("s.sock").exists());
}
