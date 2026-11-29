//! The command helper of `tests/config.rs`, shared with `tests/environment.rs`.

use std::path::Path;

use assert_cmd::Command;

/// A command that sees no real key or config: everything points into `home`.
pub fn sagiri(home: &Path) -> Command {
    let mut cmd = Command::cargo_bin("sagiri").unwrap();
    cmd.env_remove("SAGIRI_CONFIG")
        .env("SAGIRI_KEY_FILE", home.join("key"))
        .env("HOME", home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CONFIG_HOME", home.join("config"));
    cmd
}
