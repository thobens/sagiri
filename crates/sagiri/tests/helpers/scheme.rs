//! The command helper of `tests/scheme.rs`, shared with `tests/environment.rs`.

use std::path::Path;

use assert_cmd::Command;

/// A command that never sees the real environment: key, config and runtime locations
/// point into `home`, and no display is reachable.
pub fn command(bin: &str, home: &Path) -> Command {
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
