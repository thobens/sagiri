//! Keeps the command helpers in `tests/helpers/` honest: the helpers of `filter.rs`,
//! `config.rs`, `cli_tool.rs`, `scheme.rs` and `session.rs` must not let `SAGIRI_CONFIG`
//! or `SAGIRI_KEY_FILE` from the shell that runs the tests reach a binary.
//!
//! Two test files are left out. `session_x11.rs` needs an X server and runs only through
//! `scripts/x11-test.sh`; its commands always pass `--key-file` and `--config`. `cli.rs`
//! runs only `--version` and `--help`, which load neither a key nor a config.

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use predicates::str::contains;
use tempfile::TempDir;

#[path = "helpers/cli_tool.rs"]
mod cli_tool;
#[path = "helpers/config.rs"]
mod config;
#[path = "helpers/filter.rs"]
mod filter;
#[path = "helpers/scheme.rs"]
mod scheme;
#[path = "helpers/session.rs"]
mod session;

/// Set in the environment of the second run of this test binary, the one that runs the
/// helpers.
const CHILD: &str = "HELPERS_CLEAR_ENVIRONMENT_CHILD";
const TEST: &str = "helpers_clear_sagiri_environment";
const INPUT: &str = "gateway 192.0.2.10 is down\n";

/// Runs this test binary again with `SAGIRI_CONFIG` and `SAGIRI_KEY_FILE` exported, as a
/// developer's shell may have them, but pointing to paths that do not exist. The second
/// run sends one command through each helper. A config path given by the environment must
/// exist, and no key file can be created below a regular file, so a helper that lets a
/// variable through makes its command fail.
///
/// The variables are set on the child process because the edition forbids setting them
/// on this one without `unsafe`.
#[test]
fn helpers_clear_sagiri_environment() {
    if std::env::var_os(CHILD).is_some() {
        run_every_helper();
        return;
    }
    let dir = TempDir::new().unwrap();
    // Neither path exists, and nothing can be created below a regular file, not even by
    // root.
    let file = dir.path().join("not-a-directory");
    std::fs::write(&file, "").unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([TEST, "--exact", "--test-threads=1"])
        .env(CHILD, "1")
        .env("SAGIRI_CONFIG", file.join("config.toml"))
        .env("SAGIRI_KEY_FILE", file.join("key"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "a helper lets SAGIRI_CONFIG or SAGIRI_KEY_FILE through:\n{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // The filter matched the test, so the helpers really ran.
    assert!(stdout.contains("1 passed"), "{stdout}");
}

fn run_every_helper() {
    assert!(std::env::var_os("SAGIRI_CONFIG").is_some());
    assert!(std::env::var_os("SAGIRI_KEY_FILE").is_some());
    let stdin = |home: &Path, make: fn(&Path) -> assert_cmd::Command| {
        make(home).write_stdin(INPUT).assert().success();
    };
    stdin(TempDir::new().unwrap().path(), filter::sagiri);
    stdin(TempDir::new().unwrap().path(), config::sagiri);
    stdin(TempDir::new().unwrap().path(), |home| {
        cli_tool::command("sagiri-cli", home)
    });
    stdin(TempDir::new().unwrap().path(), |home| {
        scheme::command("sagiri", home)
    });
    // `run` loads the config and the key before it looks for a display. The directory of
    // the socket must have mode 0700.
    let dir = tempfile::Builder::new()
        .permissions(Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    session::session(dir.path())
        .arg("run")
        .arg("--socket")
        .arg(dir.path().join("s.sock"))
        .assert()
        .code(1)
        .stderr(contains("session mode is not available"));
}
