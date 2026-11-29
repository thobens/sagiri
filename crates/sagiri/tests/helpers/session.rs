//! The command helper of `tests/session.rs`, shared with `tests/environment.rs`.

use std::path::Path;

use assert_cmd::Command;

/// A `sagiri-session` command that never sees the real environment: key, config and
/// runtime locations point into `home`, and no display is reachable.
pub fn session(home: &Path) -> Command {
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
