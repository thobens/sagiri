//! The seam to the display: the backend watches the selections and sends
//! `Event::Changed` and `Event::BackendLost`. It also shows the tray icon.

use std::ffi::OsStr;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use sagiri_core::config::SessionConfig;
use sagiri_core::paths::EnvLookup;

use super::core::Event;
use super::tray::TrayState;

/// The display backend session mode can use.
#[derive(Debug, PartialEq, Eq)]
pub enum Backend {
    /// A local X11 display, watched through the XFixes extension. It holds the display in
    /// the form that `x11rb` reaches over a Unix socket only (see `local_display`).
    X11(String),
    /// No usable backend; the reason is shown to the user.
    Unsupported(&'static str),
}

/// The reason given on every platform other than Linux.
const NOT_LINUX: &str = "session mode needs Linux with X11";

/// The reason given without `DISPLAY`.
const NO_DISPLAY: &str = "no X display: DISPLAY is not set";

/// The reason given for a `DISPLAY` with a host part, such as `localhost:10.0` of
/// `ssh -X`: such a display is reached over TCP.
const REMOTE_DISPLAY: &str = "the X display has a host part and would be reached over the \
                              network; a local display such as :0 is needed";

/// The reason given for a `DISPLAY` that has none of the local forms.
const MALFORMED_DISPLAY: &str = "DISPLAY is not a local X display such as :0";

/// Turns a `DISPLAY` of the form `:N`, `:N.S`, `unix:N` or `unix:N.S` into `unix/:N` or
/// `unix/:N.S`. `x11rb` reaches that form over the Unix socket of display `N` only, while
/// it falls back to TCP on `localhost` for `:N` when the socket cannot be reached, and
/// reads `unix:N` as the path of a socket file `N`. Any other value is refused with a
/// reason that does not contain the value.
pub fn local_display(value: &OsStr) -> Result<String, &'static str> {
    let value = value.to_str().ok_or(MALFORMED_DISPLAY)?;
    let (host, rest) = value.rsplit_once(':').ok_or(MALFORMED_DISPLAY)?;
    if !host.is_empty() && host != "unix" {
        // `proto/host`: a host after the protocol means TCP. A protocol without a host
        // (`unix/:0`) and a socket path (`/tmp/x:0`) are not one of the local forms.
        let named_host = host.rsplit('/').next().unwrap_or_default();
        return Err(if named_host.is_empty() || host.starts_with('/') {
            MALFORMED_DISPLAY
        } else {
            REMOTE_DISPLAY
        });
    }
    let number = |digits: &str| -> Result<u16, &'static str> {
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(MALFORMED_DISPLAY);
        }
        digits.parse().map_err(|_| MALFORMED_DISPLAY)
    };
    match rest.split_once('.') {
        None => Ok(format!("unix/:{}", number(rest)?)),
        Some((display, screen)) => Ok(format!("unix/:{}.{}", number(display)?, number(screen)?)),
    }
}

/// Chooses the backend from the platform and the environment.
pub fn detect(env: EnvLookup<'_>) -> Backend {
    if !cfg!(target_os = "linux") {
        return Backend::Unsupported(NOT_LINUX);
    }
    let set = |name: &str| env(name).is_some_and(|value| !value.is_empty());
    if set("WAYLAND_DISPLAY") {
        return Backend::Unsupported("Wayland sessions are not supported yet");
    }
    match env("DISPLAY").filter(|value| !value.is_empty()) {
        None => Backend::Unsupported(NO_DISPLAY),
        Some(value) => match local_display(&value) {
            Ok(display) => Backend::X11(display),
            Err(reason) => Backend::Unsupported(reason),
        },
    }
}

/// Starts the display backend, which sends its events on `events`. With a `tray` state
/// it also shows the tray icon, which follows that state.
pub fn start(
    events: Sender<Event>,
    settings: &SessionConfig,
    tray: Option<Arc<TrayState>>,
) -> anyhow::Result<()> {
    match detect(&|name| std::env::var_os(name)) {
        Backend::Unsupported(reason) => anyhow::bail!("session mode is not available: {reason}"),
        Backend::X11(display) => start_x11(&display, events, settings, tray),
    }
}

/// Starts the watcher and then the tray icon on `display`. The icon is an indicator: if it
/// cannot be started, session mode runs without it.
#[cfg(target_os = "linux")]
fn start_x11(
    display: &str,
    events: Sender<Event>,
    settings: &SessionConfig,
    tray: Option<Arc<TrayState>>,
) -> anyhow::Result<()> {
    super::x11::start(display, events.clone(), settings)?;
    if let Some(state) = tray
        && let Err(e) = super::x11_tray::start(display, events, state)
    {
        eprintln!("{}", tray_warning(&e));
    }
    Ok(())
}

/// The line that `run` writes to standard error when the tray icon cannot be started.
/// The reason names what failed, never clipboard content.
#[cfg(target_os = "linux")]
fn tray_warning(error: &anyhow::Error) -> String {
    format!("sagiri-session: the tray icon is not available: {error:#}")
}

/// Never called: off Linux, `detect` always answers `Unsupported`. It exists so that
/// `start` compiles everywhere, and fails with the same reason `detect` gives.
#[cfg(not(target_os = "linux"))]
fn start_x11(
    _display: &str,
    _events: Sender<Event>,
    _settings: &SessionConfig,
    _tray: Option<Arc<TrayState>>,
) -> anyhow::Result<()> {
    anyhow::bail!("session mode is not available: {NOT_LINUX}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::OsString;

    fn detect_in(vars: &[(&str, &str)]) -> Backend {
        let map: HashMap<String, OsString> = vars
            .iter()
            .map(|(k, v)| ((*k).to_string(), OsString::from(v)))
            .collect();
        detect(&|name| map.get(name).cloned())
    }

    fn display(value: &str) -> Result<String, &'static str> {
        local_display(OsStr::new(value))
    }

    #[test]
    fn display_forms() {
        // The four local forms, each turned into the form without TCP fallback.
        assert_eq!(display(":0"), Ok("unix/:0".into()));
        assert_eq!(display(":1.2"), Ok("unix/:1.2".into()));
        assert_eq!(display("unix:0"), Ok("unix/:0".into()));
        assert_eq!(display("unix:10.1"), Ok("unix/:10.1".into()));
        // A host part: reached over the network.
        for remote in [
            "localhost:10.0",
            "host:0",
            "tcp/host:0",
            "192.0.2.7:0",
            "unix/host:0",
        ] {
            assert_eq!(display(remote), Err(REMOTE_DISPLAY), "{remote}");
        }
        // Not one of the local forms, including a protocol without a host and a path.
        for malformed in [
            "", "0", ":", ":x", ":0.", ":.0", ":+1", ":0.0.0", ":70000", "unix:", "unix/:0",
            "tcp/:0", "/tmp/x:0",
        ] {
            assert_eq!(display(malformed), Err(MALFORMED_DISPLAY), "{malformed}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn display_not_unicode_is_refused() {
        use std::os::unix::ffi::OsStrExt;
        assert_eq!(
            local_display(OsStr::from_bytes(b":\xff")),
            Err(MALFORMED_DISPLAY)
        );
    }

    /// The parser of `x11rb` resolves the converted forms to a Unix socket only.
    #[cfg(target_os = "linux")]
    #[test]
    fn converted_forms_have_no_tcp_fallback() {
        use x11rb::reexports::x11rb_protocol::parse_display::{ConnectAddress, parse_display};
        for (value, socket, screen) in [
            (":0", "/tmp/.X11-unix/X0", 0),
            (":3.1", "/tmp/.X11-unix/X3", 1),
            ("unix:5", "/tmp/.X11-unix/X5", 0),
            ("unix:7.2", "/tmp/.X11-unix/X7", 2),
        ] {
            let parsed = parse_display(Some(&display(value).unwrap())).unwrap();
            assert_eq!(parsed.screen, screen, "{value}");
            let addresses: Vec<_> = parsed.connect_instruction().collect();
            assert_eq!(
                addresses,
                [ConnectAddress::Socket(socket.into())],
                "{value}"
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn tray_warning_names_the_reason() {
        let error = anyhow::anyhow!("no such display").context("cannot connect to the X server");
        assert_eq!(
            tray_warning(&error),
            "sagiri-session: the tray icon is not available: \
             cannot connect to the X server: no such display"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn detect_x11_when_display_set() {
        assert_eq!(
            detect_in(&[("DISPLAY", ":0")]),
            Backend::X11("unix/:0".into())
        );
        // An empty WAYLAND_DISPLAY does not count as a Wayland session.
        assert_eq!(
            detect_in(&[("DISPLAY", ":1"), ("WAYLAND_DISPLAY", "")]),
            Backend::X11("unix/:1".into())
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn detect_refuses_display_with_host() {
        assert_eq!(
            detect_in(&[("DISPLAY", "localhost:10.0")]),
            Backend::Unsupported(REMOTE_DISPLAY)
        );
        assert_eq!(
            detect_in(&[("DISPLAY", "zero")]),
            Backend::Unsupported(MALFORMED_DISPLAY)
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn detect_refuses_wayland_session() {
        let wayland = Backend::Unsupported("Wayland sessions are not supported yet");
        assert_eq!(detect_in(&[("WAYLAND_DISPLAY", "wayland-0")]), wayland);
        assert_eq!(
            detect_in(&[("WAYLAND_DISPLAY", "wayland-0"), ("DISPLAY", ":0")]),
            wayland
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn detect_refuses_without_display() {
        let none = Backend::Unsupported("no X display: DISPLAY is not set");
        assert_eq!(detect_in(&[]), none);
        assert_eq!(detect_in(&[("DISPLAY", "")]), none);
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn detect_is_unsupported() {
        let unsupported = Backend::Unsupported("session mode needs Linux with X11");
        assert_eq!(detect_in(&[]), unsupported);
        assert_eq!(detect_in(&[("DISPLAY", ":0")]), unsupported);
        assert_eq!(detect_in(&[("WAYLAND_DISPLAY", "wayland-0")]), unsupported);
    }
}
