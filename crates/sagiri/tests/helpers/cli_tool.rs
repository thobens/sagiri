//! The command helper of `tests/cli_tool.rs`, shared with `tests/environment.rs`.

use std::path::Path;

use assert_cmd::Command;

/// A command that never sees the real environment: every variable that could locate the
/// real key or config is replaced by a path inside `home`. `DISPLAY` and `WAYLAND_DISPLAY`
/// are removed, so every test also shows that the stdin path needs no display and that no
/// test can reach the real clipboard.
pub fn command(bin: &str, home: &Path) -> Command {
    let mut cmd = Command::cargo_bin(bin).unwrap();
    cmd.env_remove("SAGIRI_KEY_FILE")
        .env_remove("SAGIRI_CONFIG")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env("HOME", home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CONFIG_HOME", home.join("config"));
    cmd
}
