//! The command helper of `tests/filter.rs`, shared with `tests/environment.rs`.

use std::path::Path;

use assert_cmd::Command;

/// A command that never sees the real environment: every variable that could locate the
/// real key or config is replaced by a path inside `home`.
pub fn sagiri(home: &Path) -> Command {
    let mut cmd = Command::cargo_bin("sagiri").unwrap();
    cmd.env_remove("SAGIRI_KEY_FILE")
        .env_remove("SAGIRI_CONFIG")
        .env("HOME", home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CONFIG_HOME", home.join("config"));
    cmd
}
