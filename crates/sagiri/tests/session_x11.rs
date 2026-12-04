//! Drives the real `sagiri-session` binary against an X server. Every test is ignored,
//! because the quality gate runs without a display; `scripts/x11-test.sh` runs them under
//! Xvfb, one at a time, since they share one X server and one clipboard.
//!
//! The test process is the application that copies: it sets and reads the clipboard
//! with `arboard`.
//!
//! The tests refuse to run unless `SAGIRI_X11_TEST` is set, which only the script does,
//! so that `--ignored` on a desktop never touches the real clipboard or keyboard.

#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;

/// A temporary directory with mode 0700, as the control socket needs.
fn private_dir() -> TempDir {
    use std::os::unix::fs::PermissionsExt as _;
    tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap()
}

const SAMPLE: &str = "server 198.51.100.7 is down";
const SAMPLE_IP: &str = "198.51.100.7";

/// Longest wait for something that should happen.
const DEADLINE: Duration = Duration::from_secs(5);
/// How often a condition is checked while waiting.
const POLL: Duration = Duration::from_millis(20);
/// Waiting time for checks that nothing happens. A replacement takes a few milliseconds.
const QUIET: Duration = Duration::from_millis(500);

const BIN: &str = env!("CARGO_BIN_EXE_sagiri-session");

/// Polls `check` until it returns a value, and panics with `what` after `DEADLINE`.
fn wait_for<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + DEADLINE;
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(POLL);
    }
}

/// Waits for `child` to exit, and kills it after `DEADLINE`. Returns its exit code, or
/// `None` if it had to be killed or was ended by a signal.
fn wait_exit(child: &mut Child) -> Option<i32> {
    let deadline = Instant::now() + DEADLINE;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code(),
            Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Panics unless `SAGIRI_X11_TEST` is set. Everything that takes over the clipboard or
/// the keyboard calls this first.
fn require_x11_test() {
    assert!(
        std::env::var_os("SAGIRI_X11_TEST").is_some(),
        "these tests take over the clipboard and send keys to the X display; \
         run them with scripts/x11-test.sh"
    );
}

/// The clipboard as an application sees it.
struct Clipboard(arboard::Clipboard);

impl Clipboard {
    fn new() -> Self {
        require_x11_test();
        assert!(
            std::env::var_os("WAYLAND_DISPLAY").is_none(),
            "WAYLAND_DISPLAY is set; run scripts/x11-test.sh"
        );
        Clipboard(arboard::Clipboard::new().expect("cannot open the X11 clipboard"))
    }

    fn copy(&mut self, text: &str) {
        self.0.set_text(text).expect("cannot set the clipboard");
    }

    /// The text on the clipboard, or `None` if it cannot be read right now.
    fn text(&mut self) -> Option<String> {
        self.0.get_text().ok()
    }

    /// Waits until the clipboard holds a text other than `original`, and returns it.
    fn replaced(&mut self, original: &str) -> String {
        wait_for("the clipboard to be replaced", || {
            self.text().filter(|t| t != original)
        })
    }
}

/// A running `sagiri-session run` with its own key, config and socket. Dropping it
/// sends `quit` and waits for the process to end; a process that does not end is killed.
struct Session {
    dir: TempDir,
    child: Option<Child>,
}

impl Session {
    /// Starts a session process with `[session]` set to `notify = false` plus `extra`,
    /// and waits until it answers on its socket.
    fn start(extra: &str) -> Self {
        require_x11_test();
        let dir = private_dir();
        std::fs::write(
            dir.path().join("config.toml"),
            format!("[session]\nnotify = false\n{extra}"),
        )
        .unwrap();
        let mut session = Session { dir, child: None };
        session.child = Some(
            session
                .run_command()
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(session.log()).unwrap())
                .spawn()
                .expect("cannot start sagiri-session"),
        );
        wait_for("the session to answer", || {
            if let Some(child) = session.child.as_mut()
                && let Ok(Some(status)) = child.try_wait()
            {
                panic!("sagiri-session run ended early: {status}");
            }
            session.status()
        });
        session
    }

    /// Where the stderr of `run` goes. It is printed only if the test fails.
    fn log(&self) -> PathBuf {
        self.dir.path().join("stderr.log")
    }

    fn socket(&self) -> PathBuf {
        self.dir.path().join("s.sock")
    }

    /// `sagiri-session` with this session's socket, and without the user's key, config
    /// or Wayland display.
    fn command(&self) -> Command {
        let mut cmd = Command::new(BIN);
        cmd.env_remove("SAGIRI_KEY_FILE")
            .env_remove("SAGIRI_CONFIG")
            .env_remove("WAYLAND_DISPLAY")
            .arg("--socket")
            .arg(self.socket())
            .stdin(Stdio::null());
        cmd
    }

    /// `sagiri-session run` with this session's socket, key file and config.
    fn run_command(&self) -> Command {
        let mut cmd = self.command();
        cmd.arg("run")
            .arg("--key-file")
            .arg(self.dir.path().join("key"))
            .arg("--config")
            .arg(self.dir.path().join("config.toml"));
        cmd
    }

    fn client(&self, command: &str) -> Output {
        self.command()
            .arg(command)
            .output()
            .expect("cannot run sagiri-session")
    }

    /// What `status` prints, or `None` if the session does not answer.
    fn status(&self) -> Option<String> {
        let out = self.client("status");
        out.status
            .success()
            .then(|| String::from_utf8(out.stdout).unwrap().trim().to_string())
    }

    /// Sends `command` and returns the reply line.
    fn send(&self, command: &str) -> String {
        let out = self.client(command);
        assert!(out.status.success(), "sagiri-session {command} failed");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = self.client("quit");
            let code = wait_exit(&mut child);
            if thread::panicking() {
                let log = std::fs::read_to_string(self.log()).unwrap_or_default();
                eprintln!("stderr of sagiri-session run:\n{log}");
            } else {
                assert_eq!(code, Some(0), "sagiri-session run did not end cleanly");
            }
        }
    }
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_replaces_copied_text() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let mut clipboard = Clipboard::new();
    clipboard.copy(SAMPLE);
    let replaced = clipboard.replaced(SAMPLE);
    assert!(!replaced.contains(SAMPLE_IP));
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_same_text_twice_gets_same_replacement() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let mut clipboard = Clipboard::new();
    clipboard.copy(SAMPLE);
    let first = clipboard.replaced(SAMPLE);
    clipboard.copy(SAMPLE);
    let second = clipboard.replaced(SAMPLE);
    assert_eq!(first, second);
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_does_not_loop() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let mut clipboard = Clipboard::new();
    clipboard.copy(SAMPLE);
    let replaced = clipboard.replaced(SAMPLE);
    thread::sleep(QUIET);
    assert_eq!(clipboard.text().as_deref(), Some(replaced.as_str()));
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_inactive_session_leaves_text_alone() {
    let session = Session::start("");
    assert_eq!(session.status().as_deref(), Some("inactive"));
    let mut clipboard = Clipboard::new();
    clipboard.copy(SAMPLE);
    thread::sleep(QUIET);
    assert_eq!(clipboard.text().as_deref(), Some(SAMPLE));
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_stop_ends_replacement() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let mut clipboard = Clipboard::new();
    clipboard.copy(SAMPLE);
    clipboard.replaced(SAMPLE);
    assert_eq!(session.send("stop"), "inactive");
    clipboard.copy(SAMPLE);
    thread::sleep(QUIET);
    assert_eq!(clipboard.text().as_deref(), Some(SAMPLE));
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_second_instance_refused() {
    let session = Session::start("");
    let mut second = session
        .run_command()
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("cannot start sagiri-session");
    assert_eq!(wait_exit(&mut second), Some(1));
    // The first instance still serves its socket.
    assert_eq!(session.status().as_deref(), Some("inactive"));
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_hotkey_toggles() {
    let session = Session::start("hotkey = \"ctrl+alt+o\"\n");
    assert_eq!(session.status().as_deref(), Some("inactive"));
    let press = || {
        let status = Command::new("xdotool")
            .args(["key", "ctrl+alt+o"])
            .status()
            .expect("cannot run xdotool");
        assert!(status.success(), "xdotool failed");
    };
    press();
    wait_for("status active", || {
        session.status().filter(|s| s == "active")
    });
    // Presses closer together than 300 ms count as one; this gap keeps the second press
    // apart from the first. The result is still decided by polling below.
    thread::sleep(Duration::from_millis(400));
    press();
    wait_for("status inactive", || {
        session.status().filter(|s| s == "inactive")
    });
}

/// A 1x1 grey PNG.
const PNG: [u8; 67] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x00, 0x00, 0x00, 0x00, 0x3a, 0x7e, 0x9b,
    0x55, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x60, 0x00, 0x00, 0x00,
    0x02, 0x00, 0x01, 0x48, 0xaf, 0xa4, 0x71, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

/// Runs `xclip -o` on the clipboard with `args` and returns its stdout, or `None` if it
/// fails.
fn xclip_out(args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("xclip")
        .args(["-selection", "clipboard", "-o"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .expect("cannot run xclip");
    out.status.success().then_some(out.stdout)
}

/// Another program that owns the clipboard. It runs in the foreground and is killed when
/// dropped.
struct Owner(Child);

impl Owner {
    /// Starts `program` with `args`, writes `content` to its stdin and waits until the
    /// clipboard lists `target`.
    fn start(program: &str, args: &[&str], content: &[u8], target: &str) -> Self {
        use std::io::Write as _;
        require_x11_test();
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|_| panic!("cannot run {program}"));
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(content).unwrap();
        drop(stdin);
        let owner = Owner(child);
        wait_for("the clipboard to list the target", || {
            let targets = String::from_utf8(xclip_out(&["-t", "TARGETS"])?).ok()?;
            targets.lines().any(|t| t == target).then_some(())
        });
        owner
    }

    /// `xclip` serving `content` as `target`. It answers every request with `content`,
    /// whatever target is asked for.
    fn xclip(target: &str, content: &[u8]) -> Self {
        let args = ["-selection", "clipboard", "-t", target, "-i", "-quiet"];
        Self::start("xclip", &args, content, target)
    }

    /// `xsel` serving `text`.
    fn xsel(text: &str) -> Self {
        let args = ["--clipboard", "--input", "--nodetach"];
        Self::start("xsel", &args, text.as_bytes(), "UTF8_STRING")
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// How `text_owner` handles a `TARGETS` request.
#[derive(Clone, Copy)]
enum TargetsReply {
    /// Answers with property `None`, as for a target it does not offer.
    Refuse,
    /// Sends no answer at all.
    Ignore,
    /// Lists `TARGETS` and `UTF8_STRING`.
    ListText,
}

/// The time-out of an `arboard` read that the owner does not answer, 4 s, with a margin.
const READ_TIMEOUT: Duration = Duration::from_secs(8);

/// A clipboard owner that serves `text` as `UTF8_STRING`, or never answers a request for
/// `UTF8_STRING` if `text` is `None`. It refuses every other target and handles `TARGETS`
/// as `reply` says. Returns once it owns the clipboard. Its thread returns `true` when
/// another program takes the clipboard over or clears it, and `false` after `DEADLINE`
/// plus `READ_TIMEOUT`.
fn text_owner(text: Option<&'static str>, reply: TargetsReply) -> thread::JoinHandle<bool> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{
        AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT,
        SelectionNotifyEvent, WindowClass,
    };
    use x11rb::wrapper::ConnectionExt as _;

    require_x11_test();
    let (conn, screen) = x11rb::connect(None).expect("cannot connect to the X server");
    let atom = |name: &[u8]| conn.intern_atom(false, name).unwrap().reply().unwrap().atom;
    let (clipboard, utf8, targets) = (atom(b"CLIPBOARD"), atom(b"UTF8_STRING"), atom(b"TARGETS"));
    let window = conn.generate_id().unwrap();
    let root = conn.setup().roots[screen].root;
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_OUTPUT,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )
    .unwrap();
    conn.set_selection_owner(window, clipboard, x11rb::CURRENT_TIME)
        .unwrap();
    let owner = conn
        .get_selection_owner(clipboard)
        .unwrap()
        .reply()
        .unwrap();
    assert_eq!(owner.owner, window, "cannot take the clipboard");

    thread::spawn(move || {
        let deadline = Instant::now() + DEADLINE + READ_TIMEOUT;
        while Instant::now() < deadline {
            let event = match conn.poll_for_event().unwrap() {
                Some(event) => event,
                None => {
                    thread::sleep(Duration::from_millis(1));
                    continue;
                }
            };
            let request = match event {
                Event::SelectionRequest(request) => request,
                Event::SelectionClear(_) => return true,
                _ => continue,
            };
            let property = if request.target == utf8 {
                let Some(text) = text else { continue };
                conn.change_property8(
                    PropMode::REPLACE,
                    request.requestor,
                    request.property,
                    utf8,
                    text.as_bytes(),
                )
                .unwrap();
                request.property
            } else if request.target == targets && matches!(reply, TargetsReply::Ignore) {
                continue;
            } else if request.target == targets && matches!(reply, TargetsReply::ListText) {
                conn.change_property32(
                    PropMode::REPLACE,
                    request.requestor,
                    request.property,
                    AtomEnum::ATOM,
                    &[targets, utf8],
                )
                .unwrap();
                request.property
            } else {
                x11rb::NONE
            };
            let notify = SelectionNotifyEvent {
                response_type: SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: request.time,
                requestor: request.requestor,
                selection: request.selection,
                target: request.target,
                property,
            };
            conn.send_event(false, request.requestor, EventMask::NO_EVENT, notify)
                .unwrap();
            conn.flush().unwrap();
        }
        false
    })
}

/// An owner that refuses `TARGETS` counts as offering text: its text is replaced.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_replaces_text_from_owner_refusing_targets() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let owner = text_owner(Some(SAMPLE), TargetsReply::Refuse);
    let replaced = Clipboard::new().replaced(SAMPLE);
    assert!(!replaced.contains(SAMPLE_IP));
    owner.join().unwrap();
}

/// An owner that never answers `TARGETS` counts as offering text: its text is replaced
/// once the query has timed out.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_replaces_text_from_owner_ignoring_targets() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let owner = text_owner(Some(SAMPLE), TargetsReply::Ignore);
    let replaced = Clipboard::new().replaced(SAMPLE);
    assert!(!replaced.contains(SAMPLE_IP));
    owner.join().unwrap();
}

/// The owner of the clipboard, or `None` if it has none.
fn clipboard_owner() -> Option<u32> {
    use x11rb::protocol::xproto::ConnectionExt as _;

    let (conn, _) = x11rb::connect(None).expect("cannot connect to the X server");
    let clipboard = conn
        .intern_atom(false, b"CLIPBOARD")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let owner = conn
        .get_selection_owner(clipboard)
        .unwrap()
        .reply()
        .unwrap()
        .owner;
    (owner != x11rb::NONE).then_some(owner)
}

/// Leaves the clipboard without an owner.
fn disown_clipboard() {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::ConnectionExt as _;

    require_x11_test();
    let (conn, _) = x11rb::connect(None).expect("cannot connect to the X server");
    let clipboard = conn
        .intern_atom(false, b"CLIPBOARD")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    conn.set_selection_owner(x11rb::NONE, clipboard, x11rb::CURRENT_TIME)
        .unwrap();
    conn.flush().unwrap();
    wait_for("the clipboard to have no owner", || {
        clipboard_owner().is_none().then_some(())
    });
}

/// An empty clipboard, as at login, holds no text: starting a session on it clears
/// nothing and shows no notice.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_start_on_unowned_clipboard_is_quiet() {
    disown_clipboard();
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    thread::sleep(QUIET);
    let log = std::fs::read_to_string(session.log()).unwrap();
    assert_eq!(log.trim(), "sagiri-session: session started", "{log}");
    assert_eq!(clipboard_owner(), None, "the session wrote the clipboard");
}

/// An owner that lists text and never delivers it: the read times out, and the session
/// clears the clipboard and says so instead of leaving the selection alone.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn silent_text_owner_is_cleared() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let owner = text_owner(None, TargetsReply::ListText);
    let cleared = "sagiri-session: the clipboard could not be replaced and was cleared";
    let deadline = Instant::now() + READ_TIMEOUT;
    let log = loop {
        let log = std::fs::read_to_string(session.log()).unwrap();
        if log.lines().any(|line| line == cleared) {
            break log;
        }
        assert!(Instant::now() < deadline, "not cleared: {log}");
        thread::sleep(POLL);
    };
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        ["sagiri-session: session started", cleared],
        "{log}"
    );
    assert!(owner.join().unwrap(), "the owner kept the clipboard");
    assert!(
        clipboard_owner().is_none() || Clipboard::new().text().is_none(),
        "the clipboard still holds text"
    );
}

/// Copies `SAMPLE` as plain text and waits until the session replaces it. A test that
/// checks that a selection was left alone calls this afterwards, so that "skipped" cannot
/// pass for a session that never noticed the selection.
fn assert_still_watching() {
    let mut clipboard = Clipboard::new();
    clipboard.copy(SAMPLE);
    let replaced = clipboard.replaced(SAMPLE);
    assert!(
        !replaced.contains(SAMPLE_IP),
        "the plain text was not replaced"
    );
}

/// `xclip -t image/png` answers a text request with the PNG; the session must still treat
/// the clipboard as holding no text and leave it alone.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_image_from_xclip_left_alone() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let _owner = Owner::xclip("image/png", &PNG);
    thread::sleep(QUIET);
    assert_eq!(
        xclip_out(&["-t", "image/png"]).as_deref(),
        Some(&PNG[..]),
        "the image is no longer served"
    );
    let log = std::fs::read_to_string(session.log()).unwrap();
    assert_eq!(log.trim(), "sagiri-session: session started", "{log}");
    assert_still_watching();
}

/// Pins a documented limit (README, session mode, "Rules and limits"): an owner that
/// offers text only as `text/html`, with no plain-text target, holds "no text" for the
/// session. The selection is left as it is, with its finding, and no failure is reported.
/// If such a selection is cleared one day, this test changes with that decision.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn rich_only_selection_is_left_alone() {
    let html = format!("<p>{SAMPLE}</p>");
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let _owner = Owner::xclip("text/html", html.as_bytes());
    thread::sleep(QUIET);
    assert_eq!(
        xclip_out(&["-t", "text/html"]).as_deref(),
        Some(html.as_bytes()),
        "the HTML is no longer served"
    );
    let log = std::fs::read_to_string(session.log()).unwrap();
    assert_eq!(log.trim(), "sagiri-session: session started", "{log}");
    assert_still_watching();
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_cli_reads_image_from_xclip_as_no_text() {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("config.toml"), "").unwrap();
    let _owner = Owner::xclip("image/png", &PNG);
    let out = Command::new(env!("CARGO_BIN_EXE_sagiri-cli"))
        .env_remove("SAGIRI_KEY_FILE")
        .env_remove("SAGIRI_CONFIG")
        .env_remove("WAYLAND_DISPLAY")
        .arg("--key-file")
        .arg(dir.path().join("key"))
        .arg("--config")
        .arg(dir.path().join("config.toml"))
        .args(["--in", "clipboard"])
        .stdin(Stdio::null())
        .output()
        .expect("cannot run sagiri-cli");
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "sagiri-cli: the clipboard holds no text\n"
    );
    assert_eq!(xclip_out(&["-t", "image/png"]).as_deref(), Some(&PNG[..]));
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_replaces_text_from_xclip() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let _owner = Owner::xclip("UTF8_STRING", SAMPLE.as_bytes());
    let replaced = Clipboard::new().replaced(SAMPLE);
    assert!(!replaced.contains(SAMPLE_IP));
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_replaces_text_from_xsel() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let _owner = Owner::xsel(SAMPLE);
    let replaced = Clipboard::new().replaced(SAMPLE);
    assert!(!replaced.contains(SAMPLE_IP));
}

/// The visible text of `RICH_HTML`. It holds no finding.
const RICH_TEXT: &str = "Dashboard";
/// A link whose target is the original that must not survive.
const RICH_HTML: &str = r#"<a href="https://grafana.db1.example.com/d/7f3a">Dashboard</a>"#;

/// A program that copies `RICH_TEXT` as `UTF8_STRING` together with `RICH_HTML` as
/// `text/html`, as a browser copies a link. It keeps one window for all its copies.
struct RichOwner {
    copy: std::sync::mpsc::Sender<String>,
    lost: std::sync::mpsc::Receiver<()>,
    thread: Option<thread::JoinHandle<()>>,
}

/// How long a `RichOwner` waits before it answers a request for one of its slow targets.
const SLOW_ANSWER: Duration = Duration::from_millis(300);

impl RichOwner {
    /// Creates the window. It does not own the clipboard until `copy`.
    fn new() -> Self {
        Self::with_slow_targets(0)
    }

    /// Like `new`, and also offers `slow` more targets, each answered only after
    /// `SLOW_ANSWER`.
    fn with_slow_targets(slow: usize) -> Self {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::Event;
        use x11rb::protocol::xproto::{
            AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode,
            SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, WindowClass,
        };
        use x11rb::wrapper::ConnectionExt as _;

        require_x11_test();
        let (conn, screen) = x11rb::connect(None).expect("cannot connect to the X server");
        let atom = |name: &[u8]| conn.intern_atom(false, name).unwrap().reply().unwrap().atom;
        let clipboard = atom(b"CLIPBOARD");
        let (utf8, html, targets) = (atom(b"UTF8_STRING"), atom(b"text/html"), atom(b"TARGETS"));
        let slow_targets: Vec<u32> = (0..slow)
            .map(|n| atom(format!("application/x-sagiri-test-slow-{n}").as_bytes()))
            .collect();
        let window = conn.generate_id().unwrap();
        let root = conn.setup().roots[screen].root;
        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new(),
        )
        .unwrap();
        conn.flush().unwrap();

        let (copy, copy_rx) = std::sync::mpsc::channel::<String>();
        let (lost_tx, lost) = std::sync::mpsc::channel::<()>();
        let thread = thread::spawn(move || {
            let mut rich = RICH_HTML.to_string();
            // Ends when the test drops the sender, or at the latest after this.
            let deadline = Instant::now() + 4 * DEADLINE;
            while Instant::now() < deadline {
                match copy_rx.try_recv() {
                    Ok(html) => {
                        rich = html;
                        conn.set_selection_owner(window, clipboard, x11rb::CURRENT_TIME)
                            .unwrap();
                        let owner = conn
                            .get_selection_owner(clipboard)
                            .unwrap()
                            .reply()
                            .unwrap();
                        assert_eq!(owner.owner, window, "cannot take the clipboard");
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                }
                let event = match conn.poll_for_event().unwrap() {
                    Some(event) => event,
                    None => {
                        thread::sleep(Duration::from_millis(1));
                        continue;
                    }
                };
                let request = match event {
                    Event::SelectionRequest(request) => request,
                    Event::SelectionClear(_) => {
                        let _ = lost_tx.send(());
                        continue;
                    }
                    _ => continue,
                };
                let (requestor, property) = (request.requestor, request.property);
                let stored = if request.target == utf8 {
                    conn.change_property8(
                        PropMode::REPLACE,
                        requestor,
                        property,
                        utf8,
                        RICH_TEXT.as_bytes(),
                    )
                    .unwrap();
                    property
                } else if request.target == html {
                    conn.change_property8(
                        PropMode::REPLACE,
                        requestor,
                        property,
                        html,
                        rich.as_bytes(),
                    )
                    .unwrap();
                    property
                } else if slow_targets.contains(&request.target) {
                    thread::sleep(SLOW_ANSWER);
                    conn.change_property8(
                        PropMode::REPLACE,
                        requestor,
                        property,
                        request.target,
                        b"slow",
                    )
                    .unwrap();
                    property
                } else if request.target == targets {
                    let mut offer = vec![targets, utf8, html];
                    offer.extend(&slow_targets);
                    conn.change_property32(
                        PropMode::REPLACE,
                        requestor,
                        property,
                        AtomEnum::ATOM,
                        &offer,
                    )
                    .unwrap();
                    property
                } else {
                    x11rb::NONE
                };
                let notify = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: request.time,
                    requestor,
                    selection: request.selection,
                    target: request.target,
                    property: stored,
                };
                conn.send_event(false, requestor, EventMask::NO_EVENT, notify)
                    .unwrap();
                conn.flush().unwrap();
            }
        });
        RichOwner {
            copy,
            lost,
            thread: Some(thread),
        }
    }

    /// Takes the clipboard over, and returns whether another program took it from this
    /// one within `DEADLINE`.
    fn copy_and_wait_for_takeover(&self) -> bool {
        self.copy_html_and_wait_for_takeover(RICH_HTML)
    }

    /// Like `copy_and_wait_for_takeover`, with `html` as `text/html` instead of
    /// `RICH_HTML`.
    fn copy_html_and_wait_for_takeover(&self, html: &str) -> bool {
        self.copy.send(html.to_string()).unwrap();
        self.lost.recv_timeout(DEADLINE).is_ok()
    }
}

impl Drop for RichOwner {
    fn drop(&mut self) {
        let (copy, _) = std::sync::mpsc::channel();
        drop(std::mem::replace(&mut self.copy, copy));
        if let Some(thread) = self.thread.take() {
            let result = thread.join();
            if !thread::panicking() {
                result.unwrap();
            }
        }
    }
}

/// The targets the clipboard lists right now, or `None` if it cannot be asked.
fn clipboard_targets() -> Option<Vec<String>> {
    let listed = String::from_utf8(xclip_out(&["-t", "TARGETS"])?).ok()?;
    Some(listed.lines().map(str::to_string).collect())
}

/// The same plain text copied a second time comes from another owner than Sagiri's last
/// write, and must be replaced again, so that its `text/html` does not survive.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn repeated_rich_copy_loses_html() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let owner = RichOwner::new();
    for copy in ["first", "second"] {
        assert!(
            owner.copy_and_wait_for_takeover(),
            "the session did not take the {copy} copy over"
        );
        let targets = wait_for("the clipboard to list its targets", clipboard_targets);
        assert!(
            !targets.iter().any(|t| t == "text/html"),
            "text/html survived the {copy} copy: {targets:?}"
        );
        assert_eq!(Clipboard::new().text().as_deref(), Some(RICH_TEXT));
    }
}

/// Links with the same label and different targets, copied one after the other, are each
/// a new copy: the session takes every one of them over, also after more copies than the
/// bound of takeovers, and no `text/html` survives.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_same_label_with_new_link_is_always_cleaned() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let owner = RichOwner::new();
    for board in 1..=2 * TAKEOVER_BOUND {
        let html = format!(r#"<a href="https://grafana.db1.example.com/d/{board}">Dashboard</a>"#);
        assert!(
            owner.copy_html_and_wait_for_takeover(&html),
            "the session did not take copy {board} over"
        );
        let targets = wait_for("the clipboard to list its targets", clipboard_targets);
        assert!(
            !targets.iter().any(|t| t == "text/html"),
            "text/html survived copy {board}: {targets:?}"
        );
        assert_eq!(Clipboard::new().text().as_deref(), Some(RICH_TEXT));
    }
}

/// An owner that answers slowly for many targets cannot hold up the session: the read of
/// the rich data ends after one second in all, and the copy-back is taken over.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_slow_rich_owner_is_taken_over_in_time() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    // Twelve slow targets take 3.6 s to read one after the other.
    let owner = RichOwner::with_slow_targets(12);
    assert!(
        owner.copy_and_wait_for_takeover(),
        "the session did not take the first copy over"
    );
    let started = Instant::now();
    assert!(
        owner.copy_and_wait_for_takeover(),
        "the session did not take the copy-back over"
    );
    let took = started.elapsed();
    assert!(
        took < Duration::from_millis(2500),
        "the takeover took {took:?}"
    );
    let targets = wait_for("the clipboard to list its targets", clipboard_targets);
    assert!(
        !targets.iter().any(|t| t == "text/html"),
        "text/html survived: {targets:?}"
    );
}

/// The same link copied again and again keeps its `text/html` once the bound is reached:
/// the accepted limit of G6 for a person who copies identical rich data more than
/// `MAX_TAKEOVERS` times in a row.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_same_link_copied_again_reaches_bound() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let owner = RichOwner::new();
    // The first copy is obfuscated, the next `MAX_TAKEOVERS` are written again.
    for copy in 0..TAKEOVER_BOUND {
        assert!(
            owner.copy_and_wait_for_takeover(),
            "the session did not take copy {copy} over"
        );
    }
    assert!(
        !owner.copy_and_wait_for_takeover(),
        "the session took a copy beyond the bound over"
    );
    let targets = wait_for("the clipboard to list its targets", clipboard_targets);
    assert!(targets.iter().any(|t| t == "text/html"), "{targets:?}");
}

/// The writes that a program re-owning the clipboard after every change of owner gets
/// from the session: the first one and `MAX_TAKEOVERS` (3) more, as
/// `src/session/core.rs` defines them.
const TAKEOVER_BOUND: usize = 4;

/// How `Reowner` builds its offer after it lost the clipboard.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reoffer {
    /// The targets it read from the new owner, as a clipboard manager or a selection
    /// synchroniser copies them.
    WhatItRead,
    /// The text it read from the new owner, plus its own `RICH_HTML` as `text/html`.
    OwnHtml,
}

/// What a `Reowner` saw, shared with its thread.
#[derive(Default)]
struct ReownerLog {
    /// How often another program took the clipboard from it.
    losses: usize,
    /// The `UTF8_STRING` text it read after each loss.
    texts: Vec<String>,
    /// When it last lost the clipboard.
    last_loss: Option<Instant>,
}

/// A program that copies `SAMPLE` as `UTF8_STRING` with `RICH_HTML` as `text/html`, and
/// takes the clipboard back each time another program takes it, offering what `reoffer`
/// says.
struct Reowner {
    log: std::sync::Arc<std::sync::Mutex<ReownerLog>>,
    stop: Option<std::sync::mpsc::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Reowner {
    /// Starts the program; it owns the clipboard when this returns.
    fn start(reoffer: Reoffer) -> Self {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::Event;
        use x11rb::protocol::xproto::{
            AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode,
            SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, WindowClass,
        };
        use x11rb::wrapper::ConnectionExt as _;

        require_x11_test();
        let (conn, screen) = x11rb::connect(None).expect("cannot connect to the X server");
        let atom = |name: &[u8]| conn.intern_atom(false, name).unwrap().reply().unwrap().atom;
        let clipboard = atom(b"CLIPBOARD");
        let (utf8, html, targets) = (atom(b"UTF8_STRING"), atom(b"text/html"), atom(b"TARGETS"));
        let incoming = atom(b"SAGIRI_TEST_REOWNER");
        let window = conn.generate_id().unwrap();
        let root = conn.setup().roots[screen].root;
        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new(),
        )
        .unwrap();
        let own = move |conn: &x11rb::rust_connection::RustConnection| {
            conn.set_selection_owner(window, clipboard, x11rb::CURRENT_TIME)
                .unwrap();
            let owner = conn
                .get_selection_owner(clipboard)
                .unwrap()
                .reply()
                .unwrap();
            assert_eq!(owner.owner, window, "cannot take the clipboard");
        };
        own(&conn);

        // Asks the current owner for `target` and returns what it stored, or `None`.
        let fetch = move |conn: &x11rb::rust_connection::RustConnection, target: u32| {
            conn.convert_selection(window, clipboard, target, incoming, x11rb::CURRENT_TIME)
                .unwrap();
            conn.flush().unwrap();
            let deadline = Instant::now() + DEADLINE;
            loop {
                assert!(Instant::now() < deadline, "the new owner did not answer");
                match conn.poll_for_event().unwrap() {
                    Some(Event::SelectionNotify(n)) if n.target == target => {
                        if n.property == x11rb::NONE {
                            return None;
                        }
                        let reply = conn
                            .get_property(true, window, incoming, AtomEnum::ANY, 0, u32::MAX)
                            .unwrap()
                            .reply()
                            .unwrap();
                        return Some(reply);
                    }
                    Some(_) => {}
                    None => thread::sleep(Duration::from_millis(1)),
                }
            }
        };

        let log = std::sync::Arc::new(std::sync::Mutex::new(ReownerLog::default()));
        let shared = log.clone();
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let thread = thread::spawn(move || {
            let mut text = SAMPLE.as_bytes().to_vec();
            let mut rich = Some(RICH_HTML.as_bytes().to_vec());
            // Ends when the test drops the sender, or at the latest after this.
            let deadline = Instant::now() + 4 * DEADLINE;
            while Instant::now() < deadline {
                if !matches!(
                    stopped.try_recv(),
                    Err(std::sync::mpsc::TryRecvError::Empty)
                ) {
                    return;
                }
                let event = match conn.poll_for_event().unwrap() {
                    Some(event) => event,
                    None => {
                        thread::sleep(Duration::from_millis(1));
                        continue;
                    }
                };
                let request = match event {
                    Event::SelectionRequest(request) => request,
                    Event::SelectionClear(_) => {
                        let listed = fetch(&conn, targets)
                            .and_then(|r| r.value32().map(|v| v.collect::<Vec<u32>>()))
                            .unwrap_or_default();
                        if let Some(read) = fetch(&conn, utf8) {
                            text = read.value;
                        }
                        if reoffer == Reoffer::WhatItRead {
                            rich = if listed.contains(&html) {
                                fetch(&conn, html).map(|r| r.value)
                            } else {
                                None
                            };
                        }
                        {
                            let mut log = shared.lock().unwrap();
                            log.losses += 1;
                            log.texts.push(String::from_utf8_lossy(&text).into_owned());
                            log.last_loss = Some(Instant::now());
                        }
                        own(&conn);
                        conn.flush().unwrap();
                        continue;
                    }
                    _ => continue,
                };
                let (requestor, property) = (request.requestor, request.property);
                let stored = if request.target == utf8 {
                    conn.change_property8(PropMode::REPLACE, requestor, property, utf8, &text)
                        .unwrap();
                    property
                } else if request.target == html
                    && let Some(rich) = &rich
                {
                    conn.change_property8(PropMode::REPLACE, requestor, property, html, rich)
                        .unwrap();
                    property
                } else if request.target == targets {
                    let mut offer = vec![targets, utf8];
                    offer.extend(rich.is_some().then_some(html));
                    conn.change_property32(
                        PropMode::REPLACE,
                        requestor,
                        property,
                        AtomEnum::ATOM,
                        &offer,
                    )
                    .unwrap();
                    property
                } else {
                    x11rb::NONE
                };
                let notify = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: request.time,
                    requestor,
                    selection: request.selection,
                    target: request.target,
                    property: stored,
                };
                conn.send_event(false, requestor, EventMask::NO_EVENT, notify)
                    .unwrap();
                conn.flush().unwrap();
            }
        });
        Reowner {
            log,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    /// Waits until the clipboard was taken from this program at least once and then not
    /// for `QUIET`, and returns how often it was taken and the texts it read.
    fn settled(&self) -> (usize, Vec<String>) {
        wait_for("the takeovers to end", || {
            let log = self.log.lock().unwrap();
            let quiet = log.last_loss?.elapsed() >= QUIET;
            quiet.then(|| (log.losses, log.texts.clone()))
        })
    }
}

impl Drop for Reowner {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let result = thread.join();
            if !thread::panicking() {
                result.unwrap();
            }
        }
    }
}

/// A clipboard manager that takes the clipboard back after every change of owner, with
/// the targets it read, gets a bounded number of writes. Its copies of Sagiri's output
/// are not obfuscated again, and no `text/html` is left.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_reowning_copier_ends_without_html() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let owner = Reowner::start(Reoffer::WhatItRead);
    let (losses, texts) = owner.settled();
    // At least the first write and one takeover. If the owner read right after a write
    // still shows the previous owner (the race of ticket 0040, "A write whose owner reads
    // unchanged" in guarantees.md), no owner is recorded and the next copy-back counts as
    // own by its text alone, so the cycle can end before the bound.
    assert!((2..=TAKEOVER_BOUND).contains(&losses), "{losses} takeovers");
    let first = &texts[0];
    assert!(
        !first.contains(SAMPLE_IP),
        "the first write kept the original"
    );
    assert!(texts.iter().all(|t| t == first), "the output drifted");
    let targets = wait_for("the clipboard to list its targets", clipboard_targets);
    assert!(
        !targets.iter().any(|t| t == "text/html"),
        "text/html survived: {targets:?}"
    );
    assert_eq!(Clipboard::new().text().as_deref(), Some(first.as_str()));
}

/// A program that takes the clipboard back after every change of owner and always adds
/// its own `text/html` gets at most the bounded number of writes. Its `text/html` stays
/// afterwards: the accepted limit of G6.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_reowning_rich_owner_gets_bounded_writes() {
    let session = Session::start("");
    assert_eq!(session.send("start"), "active");
    let owner = Reowner::start(Reoffer::OwnHtml);
    let (losses, texts) = owner.settled();
    // At least the first write and one takeover. If the owner read right after a write
    // still shows the previous owner (the race of ticket 0040, "A write whose owner reads
    // unchanged" in guarantees.md), no owner is recorded and the next copy-back counts as
    // own by its text alone, so the cycle can end before the bound.
    assert!((2..=TAKEOVER_BOUND).contains(&losses), "{losses} takeovers");
    let first = &texts[0];
    assert!(
        !first.contains(SAMPLE_IP),
        "the first write kept the original"
    );
    assert!(texts.iter().all(|t| t == first), "the output drifted");
    let targets = wait_for("the clipboard to list its targets", clipboard_targets);
    assert!(targets.iter().any(|t| t == "text/html"), "{targets:?}");
}

/// The colours of the tray icon, as `src/session/tray.rs` defines them.
const TRAY_ACTIVE: (u8, u8, u8) = (0x2f, 0xb3, 0x44);
const TRAY_INACTIVE: (u8, u8, u8) = (0x90, 0x90, 0x90);

/// The side that the test tray gives an icon.
const TRAY_SIDE: u16 = 24;

/// The background of the test tray's window. Not 0, so that a transparent icon
/// background and one that shows the tray differ.
const TRAY_BACKGROUND: (u8, u8, u8) = (0x20, 0x40, 0x60);

/// A minimal system tray: it owns `_NET_SYSTEM_TRAY_S<screen>`, announces itself and
/// embeds an icon window in its own window, which covers the top left corner of the
/// screen. Dropping it closes its connection, which ends the tray like a crash would.
struct TrayManager {
    conn: x11rb::rust_connection::RustConnection,
    screen: usize,
    root: u32,
    /// The selection owner and the parent of embedded icons.
    window: u32,
    selection: u32,
    opcode: u32,
    xembed_info: u32,
    /// The pixel value of `TRAY_BACKGROUND` on `visual`.
    background: u32,
    /// The visual of `window` and of the icons, and its depth.
    visual: u32,
    depth: u8,
    colormap: u32,
}

impl TrayManager {
    /// A tray on the root visual that does not name a visual, as old trays do.
    fn start() -> Self {
        Self::start_on(false)
    }

    /// With `argb`, a tray on the screen's 32-bit visual that names it in
    /// `_NET_SYSTEM_TRAY_VISUAL`, as trays with a translucent bar do.
    fn start_on(argb: bool) -> Self {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{
            AtomEnum, ColormapAlloc, ConnectionExt as _, CreateWindowAux, PropMode, VisualClass,
            WindowClass,
        };
        use x11rb::wrapper::ConnectionExt as _;

        require_x11_test();
        let (conn, screen) = x11rb::connect(None).expect("cannot connect to the X server");
        let atom = |name: &str| {
            conn.intern_atom(false, name.as_bytes())
                .unwrap()
                .reply()
                .unwrap()
                .atom
        };
        let selection = atom(&format!("_NET_SYSTEM_TRAY_S{screen}"));
        let (opcode, xembed_info) = (atom("_NET_SYSTEM_TRAY_OPCODE"), atom("_XEMBED_INFO"));
        let root = &conn.setup().roots[screen];
        let root_window = root.root;
        let (visual, depth, colormap) = if argb {
            let visual = root
                .allowed_depths
                .iter()
                .filter(|d| d.depth == 32)
                .flat_map(|d| &d.visuals)
                .find(|v| v.class == VisualClass::TRUE_COLOR)
                .expect("the X server has no 32-bit visual")
                .visual_id;
            let colormap = conn.generate_id().unwrap();
            conn.create_colormap(ColormapAlloc::NONE, colormap, root.root, visual)
                .unwrap();
            (visual, 32, colormap)
        } else {
            (root.root_visual, root.root_depth, root.default_colormap)
        };
        let wide = |c: u8| u16::from(c) * 257;
        let (red, green, blue) = TRAY_BACKGROUND;
        let background = conn
            .alloc_color(colormap, wide(red), wide(green), wide(blue))
            .unwrap()
            .reply()
            .unwrap()
            .pixel;
        assert_ne!(background, 0);
        let window = conn.generate_id().unwrap();
        conn.create_window(
            depth,
            window,
            root.root,
            0,
            0,
            200,
            40,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixel(background)
                .border_pixel(0)
                .colormap(colormap),
        )
        .unwrap()
        .check()
        .expect("cannot create the tray window");
        if argb {
            conn.change_property32(
                PropMode::REPLACE,
                window,
                atom("_NET_SYSTEM_TRAY_VISUAL"),
                AtomEnum::VISUALID,
                &[visual],
            )
            .unwrap();
        }
        conn.map_window(window).unwrap();
        conn.set_selection_owner(window, selection, x11rb::CURRENT_TIME)
            .unwrap();
        let owner = conn
            .get_selection_owner(selection)
            .unwrap()
            .reply()
            .unwrap();
        assert_eq!(owner.owner, window, "cannot take the tray selection");
        let manager = TrayManager {
            conn,
            screen,
            root: root_window,
            window,
            selection,
            opcode,
            xembed_info,
            background,
            visual,
            depth,
            colormap,
        };
        manager.announce();
        manager
    }

    /// The atom called `name`.
    fn atom(&self, name: &str) -> u32 {
        use x11rb::protocol::xproto::ConnectionExt as _;

        self.conn
            .intern_atom(false, name.as_bytes())
            .unwrap()
            .reply()
            .unwrap()
            .atom
    }

    /// Tells the clients on the root window that this tray owns the selection, with a
    /// `MANAGER` client message, as a tray does when it starts.
    fn announce(&self) {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt as _, EventMask};

        let announcement = ClientMessageEvent::new(
            32,
            self.root,
            self.atom("MANAGER"),
            [x11rb::CURRENT_TIME, self.selection, self.window, 0, 0],
        );
        self.conn
            .send_event(false, self.root, EventMask::STRUCTURE_NOTIFY, announcement)
            .unwrap();
        self.conn.flush().unwrap();
    }

    /// The window of the next dock request, or `None` if none arrives within `patience`.
    fn dock_request(&self, patience: Duration) -> Option<u32> {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::Event;

        let deadline = Instant::now() + patience;
        loop {
            match self.conn.poll_for_event().unwrap() {
                Some(Event::ClientMessage(message))
                    if message.type_ == self.opcode && message.format == 32 =>
                {
                    let data = message.data.as_data32();
                    // Opcode 0 is SYSTEM_TRAY_REQUEST_DOCK.
                    assert_eq!(data[1], 0, "not a dock request");
                    return Some(data[2]);
                }
                Some(_) => {}
                None if Instant::now() < deadline => thread::sleep(POLL),
                None => return None,
            }
        }
    }

    /// The window of the next dock request. Panics if none arrives.
    fn docked(&self) -> u32 {
        self.dock_request(DEADLINE)
            .expect("no dock request arrived")
    }

    /// Puts `icon` into the tray window at its top left corner, as a tray does. With
    /// `keep`, the icon also survives the end of the tray, as with i3bar.
    fn embed(&self, icon: u32, keep: bool) {
        self.embed_sized(icon, keep, TRAY_SIDE, TRAY_SIDE);
    }

    /// Like `embed`, with the icon `width` by `height` pixels large.
    fn embed_sized(&self, icon: u32, keep: bool, width: u16, height: u16) {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{ConnectionExt as _, SetMode};

        if keep {
            self.conn.change_save_set(SetMode::INSERT, icon).unwrap();
        }
        self.conn
            .reparent_window(icon, self.window, 0, 0)
            .unwrap()
            .check()
            .expect("cannot reparent the icon");
        self.resize(icon, width, height);
        self.conn
            .map_window(icon)
            .unwrap()
            .check()
            .expect("cannot map the icon");
        self.conn.flush().unwrap();
    }

    /// Gives `icon` a new size, as a tray does when its bar changes.
    fn resize(&self, icon: u32, width: u16, height: u16) {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _};

        self.conn
            .configure_window(
                icon,
                &ConfigureWindowAux::new()
                    .width(u32::from(width))
                    .height(u32::from(height)),
            )
            .unwrap()
            .check()
            .expect("cannot resize the icon");
        self.conn.flush().unwrap();
    }

    /// Lets go of `icon` without destroying it: hands it back to the root window, as a
    /// tray does that drops an icon.
    fn release(&self, icon: u32) {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::ConnectionExt as _;

        self.conn
            .reparent_window(icon, self.root, 0, 0)
            .unwrap()
            .check()
            .expect("cannot hand the icon back to the root window");
        self.conn.flush().unwrap();
    }

    /// The type and the bytes of the 8-bit property `name` of `window`.
    fn property8(&self, window: u32, name: &str) -> (u32, Vec<u8>) {
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

        let reply = self
            .conn
            .get_property(false, window, self.atom(name), AtomEnum::ANY, 0, 64)
            .unwrap()
            .reply()
            .unwrap();
        assert_eq!(reply.format, 8, "{name} is not an 8-bit property");
        (reply.type_, reply.value)
    }

    /// Whether `window` is override-redirect.
    fn override_redirect(&self, window: u32) -> bool {
        use x11rb::protocol::xproto::ConnectionExt as _;

        self.conn
            .get_window_attributes(window)
            .unwrap()
            .reply()
            .unwrap()
            .override_redirect
    }

    /// The pixel value that the background of an icon in this tray should have:
    /// transparent on a 32-bit visual, the tray's own background (`ParentRelative`)
    /// otherwise.
    fn icon_background(&self) -> u32 {
        if self.depth == 32 { 0 } else { self.background }
    }

    /// The value of `_XEMBED_INFO` on `icon`.
    fn xembed_info(&self, icon: u32) -> Vec<u32> {
        use x11rb::protocol::xproto::ConnectionExt as _;

        self.conn
            .get_property(false, icon, self.xembed_info, self.xembed_info, 0, 2)
            .unwrap()
            .reply()
            .unwrap()
            .value32()
            .map(Iterator::collect)
            .unwrap_or_default()
    }

    /// Whether `window` still exists.
    fn exists(&self, window: u32) -> bool {
        use x11rb::protocol::xproto::ConnectionExt as _;

        self.conn
            .get_window_attributes(window)
            .unwrap()
            .reply()
            .is_ok()
    }

    /// The depth and the visual of `window`.
    fn depth_and_visual(&self, window: u32) -> (u8, u32) {
        use x11rb::protocol::xproto::ConnectionExt as _;

        let depth = self
            .conn
            .get_geometry(window)
            .unwrap()
            .reply()
            .unwrap()
            .depth;
        let attributes = self
            .conn
            .get_window_attributes(window)
            .unwrap()
            .reply()
            .unwrap();
        (depth, attributes.visual)
    }

    /// The pixel value that the icon uses for `color`: what the server allocates, with
    /// the opacity bits of a 32-bit visual set.
    fn pixel(&self, color: (u8, u8, u8)) -> u32 {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::ConnectionExt as _;

        let wide = |c: u8| u16::from(c) * 257;
        let pixel = self
            .conn
            .alloc_color(self.colormap, wide(color.0), wide(color.1), wide(color.2))
            .unwrap()
            .reply()
            .unwrap()
            .pixel;
        let alpha = if self.depth == 32 {
            let visual = self.conn.setup().roots[self.screen]
                .allowed_depths
                .iter()
                .flat_map(|d| &d.visuals)
                .find(|v| v.visual_id == self.visual)
                .unwrap();
            !(visual.red_mask | visual.green_mask | visual.blue_mask)
        } else {
            0
        };
        pixel | alpha
    }

    /// How many pixels of the embedded `icon` have the value `pixel`, for an icon of the
    /// size that `embed` gives.
    fn count(&self, icon: u32, pixel: u32) -> usize {
        self.count_in(icon, TRAY_SIDE, TRAY_SIDE, pixel)
    }

    /// How many pixels of the embedded `icon`, which is `width` by `height` pixels large,
    /// have the value `pixel`.
    fn count_in(&self, icon: u32, width: u16, height: u16, pixel: u32) -> usize {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat, ImageOrder};

        let setup = self.conn.setup();
        let image = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, icon, 0, 0, width, height, !0)
            .unwrap()
            .reply()
            .expect("cannot read the icon window");
        let format = setup
            .pixmap_formats
            .iter()
            .find(|f| f.depth == image.depth)
            .unwrap();
        let bytes = usize::from(format.bits_per_pixel) / 8;
        let pad = usize::from(format.scanline_pad);
        let row = (usize::from(width) * usize::from(format.bits_per_pixel)).div_ceil(pad) * pad / 8;
        let lsb_first = setup.image_byte_order == ImageOrder::LSB_FIRST;
        image
            .data
            .chunks(row)
            .flat_map(|line| line.chunks(bytes).take(usize::from(width)))
            .filter(|raw| {
                let value = raw.iter().enumerate().fold(0u32, |value, (i, &byte)| {
                    let shift = if lsb_first { i } else { bytes - 1 - i };
                    value | (u32::from(byte) << (8 * shift))
                });
                value == pixel
            })
            .count()
    }
}

/// How many pixels the bars of the icon cover in a window of `width` by `height`.
fn bar_area(width: u16, height: u16, active: bool) -> usize {
    sagiri::session::tray::icon(width, height, active)
        .bars
        .iter()
        .map(|bar| usize::from(bar.width) * usize::from(bar.height))
        .sum()
}

/// Clicks with mouse `button` in the middle of an icon embedded by `TrayManager`.
fn click_icon(button: u8) {
    let middle = (TRAY_SIDE / 2).to_string();
    let status = Command::new("xdotool")
        .args(["mousemove", &middle, &middle, "click", &button.to_string()])
        .status()
        .expect("cannot run xdotool");
    assert!(status.success(), "xdotool failed");
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_docks_with_running_manager() {
    let manager = TrayManager::start();
    let _session = Session::start("");
    let icon = manager.docked();
    // Protocol version 0 and the flag XEMBED_MAPPED.
    assert_eq!(manager.xembed_info(icon), [0, 1]);
    // Without `_NET_SYSTEM_TRAY_VISUAL` the icon uses the root visual.
    assert_eq!(
        manager.depth_and_visual(icon),
        (manager.depth, manager.visual)
    );
    // No window manager may take the window while it is not embedded.
    assert!(manager.override_redirect(icon));
    let string = u32::from(x11rb::protocol::xproto::AtomEnum::STRING);
    let utf8 = manager.atom("UTF8_STRING");
    assert_eq!(
        manager.property8(icon, "WM_NAME"),
        (string, b"Sagiri".to_vec())
    );
    assert_eq!(
        manager.property8(icon, "_NET_WM_NAME"),
        (utf8, b"Sagiri".to_vec())
    );
    // Instance, then class.
    assert_eq!(
        manager.property8(icon, "WM_CLASS"),
        (string, b"sagiri-session\0Sagiri\0".to_vec())
    );
    // One icon, one request.
    assert_eq!(manager.dock_request(QUIET), None);
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_docks_with_later_manager() {
    let _session = Session::start("");
    thread::sleep(QUIET);
    let manager = TrayManager::start();
    let icon = manager.docked();
    assert_eq!(manager.xembed_info(icon), [0, 1]);
    assert_eq!(manager.dock_request(QUIET), None);
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_click_toggles() {
    let manager = TrayManager::start();
    let session = Session::start("");
    manager.embed(manager.docked(), false);
    assert_eq!(session.status().as_deref(), Some("inactive"));
    click_icon(1);
    wait_for("status active", || {
        session.status().filter(|s| s == "active")
    });
    // Other buttons leave the state alone. Checked after each click, since two toggles
    // would cancel out.
    let observer = Observer::new();
    for button in [3, 2] {
        click_icon(button);
        thread::sleep(QUIET);
        assert_eq!(
            session.status().as_deref(),
            Some("active"),
            "button {button}"
        );
        // Button 3 opens the menu, which would swallow the next click.
        if button == 3 {
            let menu = observer.menu();
            click_at(ELSEWHERE, 1);
            observer.gone(menu);
        }
    }
    assert!(observer.menus().is_empty());
    click_icon(1);
    wait_for("status inactive", || {
        session.status().filter(|s| s == "inactive")
    });
}

/// Starts a session next to `manager`, embeds its icon and checks that the icon follows
/// the state of the session.
fn icon_follows_state(manager: &TrayManager) {
    let session = Session::start("");
    let icon = manager.docked();
    manager.embed(icon, false);
    let (on, off) = (manager.pixel(TRAY_ACTIVE), manager.pixel(TRAY_INACTIVE));
    assert_ne!(on, off);

    let side = usize::from(TRAY_SIDE);
    let background = manager.icon_background();
    assert!(background != on && background != off);

    let thin = wait_for("the inactive icon", || {
        Some(manager.count(icon, off)).filter(|&n| n > 0)
    });
    assert_eq!(thin, bar_area(TRAY_SIDE, TRAY_SIDE, false));
    assert_eq!(manager.count(icon, on), 0);
    // Around the bars the tray shows through, or the icon is transparent.
    assert_eq!(manager.count(icon, background), side * side - thin);

    assert_eq!(session.send("start"), "active");
    let thick = wait_for("the active icon", || {
        Some(manager.count(icon, on)).filter(|&n| n > 0)
    });
    assert_eq!(thick, bar_area(TRAY_SIDE, TRAY_SIDE, true));
    assert_eq!(manager.count(icon, off), 0);
    // The states differ in shape too: the active bars are thicker.
    assert!(thick > thin, "{thick} active pixels, {thin} inactive ones");
    assert!(thick < side * side / 2, "{thick} of {} pixels", side * side);
    assert_eq!(manager.count(icon, background), side * side - thick);

    assert_eq!(session.send("stop"), "inactive");
    wait_for("the inactive icon again", || {
        (manager.count(icon, on) == 0 && manager.count(icon, off) == thin).then_some(())
    });
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_icon_shows_state() {
    icon_follows_state(&TrayManager::start());
}

/// A tray with a translucent bar names a 32-bit visual. The icon must use it, with
/// opaque bars on a transparent background.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_icon_uses_the_manager_visual() {
    let manager = TrayManager::start_on(true);
    let session = Session::start("");
    let icon = manager.docked();
    assert_eq!(manager.depth_and_visual(icon), (32, manager.visual));
    drop(session);
    icon_follows_state(&manager);
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_redocks_after_manager_restart() {
    for keep in [false, true] {
        let first = TrayManager::start();
        let session = Session::start("");
        let icon = first.docked();
        first.embed(icon, keep);
        // The tray ends. Without `keep` the icon window goes with it; with `keep` the
        // server hands it back to the root window and maps it there.
        drop(first);

        let second = TrayManager::start();
        let again = second.docked();
        assert_ne!(again, icon, "keep: {keep}");
        // The old window is not left behind on the screen.
        wait_for("the old icon window to go", || {
            (!second.exists(icon)).then_some(())
        });
        second.embed(again, false);
        click_icon(1);
        wait_for("status active", || {
            session.status().filter(|s| s == "active")
        });
    }
}

/// A tray that drops the icon hands it back to the root window and keeps running.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_redocks_after_release() {
    let manager = TrayManager::start();
    let session = Session::start("");
    let icon = manager.docked();
    manager.embed(icon, false);
    manager.release(icon);
    wait_for("the released icon window to go", || {
        (!manager.exists(icon)).then_some(())
    });
    // The tray that let go is not asked again until it announces itself.
    assert_eq!(manager.dock_request(QUIET), None);
    manager.announce();
    let again = manager.docked();
    assert_ne!(again, icon);
    manager.embed(again, false);
    click_icon(1);
    wait_for("status active", || {
        session.status().filter(|s| s == "active")
    });
}

/// The tray decides the size of the icon, and may change it. The picture follows.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_icon_follows_resize() {
    let manager = TrayManager::start();
    let session = Session::start("");
    let icon = manager.docked();
    let (on, off) = (manager.pixel(TRAY_ACTIVE), manager.pixel(TRAY_INACTIVE));
    let background = manager.icon_background();
    // Waits until the icon shows the picture for `width` by `height` in `active`.
    let shows = |width: u16, height: u16, active: bool| {
        let (bars, other) = if active { (on, off) } else { (off, on) };
        let area = bar_area(width, height, active);
        let all = usize::from(width) * usize::from(height);
        wait_for(
            &format!("the icon at {width}x{height}, active {active}"),
            || {
                (manager.count_in(icon, width, height, bars) == area
                    && manager.count_in(icon, width, height, other) == 0
                    && manager.count_in(icon, width, height, background) == all - area)
                    .then_some(())
            },
        );
    };

    // Not the side the icon window starts with.
    manager.embed_sized(icon, false, 40, 40);
    shows(40, 40, false);
    assert_eq!(session.send("start"), "active");
    shows(40, 40, true);
    manager.resize(icon, 48, 30);
    shows(48, 30, true);
    assert_eq!(session.send("stop"), "inactive");
    shows(48, 30, false);
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_off_requests_no_dock() {
    let manager = TrayManager::start();
    let _session = Session::start("tray = false\n");
    assert_eq!(manager.dock_request(QUIET), None);
}

/// The colours of the tray menu, as `src/session/tray.rs` defines them.
const MENU_BACKGROUND: (u8, u8, u8) = (0x26, 0x26, 0x26);
const MENU_TEXT: (u8, u8, u8) = (0xe6, 0xe6, 0xe6);
const MENU_BORDER: (u8, u8, u8) = (0x90, 0x90, 0x90);

/// Where a click lands that is away from the icon and from a menu opened on the icon,
/// and on the 640x480 screen that `xvfb-run` starts by default.
const ELSEWHERE: (i16, i16) = (300, 300);

/// A connection of its own that looks at the windows on the screen, so that it outlives
/// a `TrayManager`.
struct Observer {
    conn: x11rb::rust_connection::RustConnection,
    screen: usize,
    root: u32,
    screen_size: (u16, u16),
    window_type: u32,
    popup_menu: u32,
}

/// Where a window is and how large it is, without its border.
struct Geometry {
    x: i16,
    y: i16,
    width: u16,
    height: u16,
    border: u16,
}

impl Observer {
    fn new() -> Self {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::ConnectionExt as _;

        require_x11_test();
        let (conn, screen) = x11rb::connect(None).expect("cannot connect to the X server");
        let atom = |name: &str| {
            conn.intern_atom(false, name.as_bytes())
                .unwrap()
                .reply()
                .unwrap()
                .atom
        };
        let (window_type, popup_menu) = (
            atom("_NET_WM_WINDOW_TYPE"),
            atom("_NET_WM_WINDOW_TYPE_POPUP_MENU"),
        );
        let setup = &conn.setup().roots[screen];
        let (root, screen_size) = (setup.root, (setup.width_in_pixels, setup.height_in_pixels));
        Observer {
            conn,
            screen,
            root,
            screen_size,
            window_type,
            popup_menu,
        }
    }

    /// The mapped, override-redirect children of the root window with the window type
    /// `_NET_WM_WINDOW_TYPE_POPUP_MENU`.
    fn menus(&self) -> Vec<u32> {
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, MapState};

        let tree = self.conn.query_tree(self.root).unwrap().reply().unwrap();
        tree.children
            .into_iter()
            .filter(|&window| {
                // A window may go while it is looked at.
                let Ok(attributes) = self.conn.get_window_attributes(window).unwrap().reply()
                else {
                    return false;
                };
                if !attributes.override_redirect || attributes.map_state == MapState::UNMAPPED {
                    return false;
                }
                self.conn
                    .get_property(false, window, self.window_type, AtomEnum::ATOM, 0, 4)
                    .unwrap()
                    .reply()
                    .ok()
                    .and_then(|reply| reply.value32().map(Iterator::collect::<Vec<u32>>))
                    .is_some_and(|types| types == [self.popup_menu])
            })
            .collect()
    }

    /// The one open menu. Panics if none opens, and if there is more than one.
    fn menu(&self) -> u32 {
        let menus = wait_for("a menu", || {
            Some(self.menus()).filter(|menus| !menus.is_empty())
        });
        assert_eq!(menus.len(), 1, "{menus:?}");
        menus[0]
    }

    /// Waits until `menu` is destroyed, and checks that no other menu is open.
    fn gone(&self, menu: u32) {
        wait_for("the menu window to go", || {
            (!self.exists(menu)).then_some(())
        });
        assert!(self.menus().is_empty());
    }

    fn geometry(&self, window: u32) -> Geometry {
        use x11rb::protocol::xproto::ConnectionExt as _;

        let reply = self.conn.get_geometry(window).unwrap().reply().unwrap();
        Geometry {
            x: reply.x,
            y: reply.y,
            width: reply.width,
            height: reply.height,
            border: reply.border_width,
        }
    }

    /// Whether `window` still exists.
    fn exists(&self, window: u32) -> bool {
        use x11rb::protocol::xproto::ConnectionExt as _;

        self.conn
            .get_window_attributes(window)
            .unwrap()
            .reply()
            .is_ok()
    }

    /// The pixels of the inside of `window`.
    fn image(&self, window: u32, width: u16, height: u16) -> Vec<u8> {
        use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};

        self.conn
            .get_image(ImageFormat::Z_PIXMAP, window, 0, 0, width, height, !0)
            .unwrap()
            .reply()
            .expect("cannot read a window")
            .data
    }

    /// The pixel value of `color` in the screen's default colour map, which the menu
    /// uses.
    fn pixel(&self, (red, green, blue): (u8, u8, u8)) -> u32 {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::ConnectionExt as _;

        let colors = self.conn.setup().roots[self.screen].default_colormap;
        let wide = |c: u8| u16::from(c) * 257;
        self.conn
            .alloc_color(colors, wide(red), wide(green), wide(blue))
            .unwrap()
            .reply()
            .unwrap()
            .pixel
    }

    /// The pixel values of the rectangle at `x`, `y` of `width` by `height` in `drawable`,
    /// row by row.
    fn pixels(&self, drawable: u32, (x, y): (i16, i16), (width, height): (u16, u16)) -> Vec<u32> {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat, ImageOrder};

        let setup = self.conn.setup();
        let image = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, drawable, x, y, width, height, !0)
            .unwrap()
            .reply()
            .expect("cannot read the pixels");
        let format = setup
            .pixmap_formats
            .iter()
            .find(|f| f.depth == image.depth)
            .unwrap();
        let bits = usize::from(format.bits_per_pixel);
        assert!(bits >= 8, "{bits} bits per pixel");
        let bytes = bits / 8;
        let pad = usize::from(format.scanline_pad);
        let row = (usize::from(width) * bits).div_ceil(pad) * pad / 8;
        let lsb_first = setup.image_byte_order == ImageOrder::LSB_FIRST;
        image
            .data
            .chunks(row)
            .flat_map(|line| line.chunks(bytes).take(usize::from(width)))
            .map(|raw| {
                raw.iter().enumerate().fold(0u32, |value, (i, &byte)| {
                    let shift = if lsb_first { i } else { bytes - 1 - i };
                    value | (u32::from(byte) << (8 * shift))
                })
            })
            .collect()
    }

    /// The width of `text` in the font `fixed`, and the font's ascent and descent.
    fn text_extents(&self, text: &str) -> (u16, sagiri::session::tray::MenuFont) {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{Char2b, ConnectionExt as _};

        let font = self.conn.generate_id().unwrap();
        self.conn
            .open_font(font, b"fixed")
            .unwrap()
            .check()
            .expect("the X server has no font \"fixed\"");
        let chars: Vec<Char2b> = text
            .bytes()
            .map(|byte| Char2b {
                byte1: 0,
                byte2: byte,
            })
            .collect();
        let extents = self
            .conn
            .query_text_extents(font, &chars)
            .unwrap()
            .reply()
            .unwrap();
        self.conn.close_font(font).unwrap();
        (
            u16::try_from(extents.overall_width).unwrap(),
            sagiri::session::tray::MenuFont {
                ascent: u16::try_from(extents.font_ascent).unwrap(),
                descent: u16::try_from(extents.font_descent).unwrap(),
            },
        )
    }

    /// Draws `text` as the menu does, at `origin` in a window of its own at `at` of
    /// `width` by `height` pixels, and returns the pixels of that window.
    fn draw_line(
        &self,
        at: (i16, i16),
        (width, height): (u16, u16),
        text: &str,
        origin: (i16, i16),
    ) -> Vec<u8> {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{
            ConnectionExt as _, CreateGCAux, CreateWindowAux, WindowClass,
        };

        let screen = &self.conn.setup().roots[self.screen];
        let (background, foreground) = (self.pixel(MENU_BACKGROUND), self.pixel(MENU_TEXT));
        let window = self.conn.generate_id().unwrap();
        self.conn
            .create_window(
                screen.root_depth,
                window,
                self.root,
                at.0,
                at.1,
                width,
                height,
                0,
                WindowClass::INPUT_OUTPUT,
                screen.root_visual,
                &CreateWindowAux::new()
                    .override_redirect(1)
                    .background_pixel(background),
            )
            .unwrap()
            .check()
            .expect("cannot create the window of the expected line");
        self.conn.map_window(window).unwrap().check().unwrap();
        let font = self.conn.generate_id().unwrap();
        self.conn.open_font(font, b"fixed").unwrap();
        let gc = self.conn.generate_id().unwrap();
        self.conn
            .create_gc(
                gc,
                window,
                &CreateGCAux::new()
                    .font(font)
                    .foreground(foreground)
                    .background(background)
                    .graphics_exposures(0),
            )
            .unwrap();
        self.conn
            .image_text8(window, gc, origin.0, origin.1, text.as_bytes())
            .unwrap()
            .check()
            .unwrap();
        let image = self.image(window, width, height);
        self.conn.free_gc(gc).unwrap();
        self.conn.close_font(font).unwrap();
        self.conn.destroy_window(window).unwrap();
        self.conn.flush().unwrap();
        image
    }
}

/// Clicks with mouse `button` at `at` on the screen.
fn click_at(at: (i16, i16), button: u8) {
    let status = Command::new("xdotool")
        .args([
            "mousemove",
            &at.0.to_string(),
            &at.1.to_string(),
            "click",
            &button.to_string(),
        ])
        .status()
        .expect("cannot run xdotool");
    assert!(status.success(), "xdotool failed");
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_menu_opens_on_right_click() {
    let observer = Observer::new();
    let manager = TrayManager::start();
    let session = Session::start("");
    let icon = manager.docked();
    manager.embed(icon, false);
    assert!(observer.menus().is_empty());
    click_icon(3);
    let menu = observer.menu();
    assert!(manager.override_redirect(menu));
    let string = u32::from(x11rb::protocol::xproto::AtomEnum::STRING);
    let utf8 = manager.atom("UTF8_STRING");
    assert_eq!(
        manager.property8(menu, "WM_NAME"),
        (string, b"Sagiri".to_vec())
    );
    assert_eq!(
        manager.property8(menu, "_NET_WM_NAME"),
        (utf8, b"Sagiri".to_vec())
    );
    assert_eq!(
        manager.property8(menu, "WM_CLASS"),
        manager.property8(icon, "WM_CLASS")
    );

    let geometry = observer.geometry(menu);
    assert_eq!(geometry.border, 1);
    let outer = (geometry.width + 2, geometry.height + 2);
    // `click_icon` presses in the middle of the icon, which is in the top left corner.
    let middle = i16::try_from(TRAY_SIDE / 2).unwrap();
    assert_eq!(
        sagiri::session::tray::menu_position((middle, middle), outer, observer.screen_size),
        (geometry.x, geometry.y)
    );
    let (screen_width, screen_height) = observer.screen_size;
    assert!(geometry.x >= 0 && geometry.y >= 0);
    assert!(i32::from(geometry.x) + i32::from(outer.0) <= i32::from(screen_width));
    assert!(i32::from(geometry.y) + i32::from(outer.1) <= i32::from(screen_height));

    thread::sleep(QUIET);
    assert_eq!(session.status().as_deref(), Some("inactive"));
    assert_eq!(observer.menus(), [menu]);
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_menu_shows_the_version() {
    let observer = Observer::new();
    let manager = TrayManager::start();
    let _session = Session::start("");
    manager.embed(manager.docked(), false);
    click_icon(3);
    let menu = observer.menu();

    let line = format!("Sagiri {}", env!("CARGO_PKG_VERSION"));
    let (width, font) = observer.text_extents(&line);
    let layout = sagiri::session::tray::menu_layout(&[width], font);
    let geometry = observer.geometry(menu);
    assert_eq!(
        (geometry.width, geometry.height),
        (layout.width, layout.height)
    );

    // Away from the menu, which is near the top left corner.
    let expected = observer.draw_line(
        (400, 400),
        (layout.width, layout.height),
        &line,
        (layout.text_x, layout.baselines[0]),
    );
    wait_for("the menu to show the version", || {
        (observer.image(menu, layout.width, layout.height) == expected).then_some(())
    });
    let (background, text) = (observer.pixel(MENU_BACKGROUND), observer.pixel(MENU_TEXT));
    assert_ne!(background, text);
    let inside = observer.pixels(menu, (0, 0), (layout.width, layout.height));
    assert!(inside.contains(&background));
    assert!(inside.contains(&text));

    // The border, one pixel around the inside, as the screen shows it.
    let border = observer.pixel(MENU_BORDER);
    assert!(border != background && border != text);
    let (outer_width, outer_height) = (layout.width + 2, layout.height + 2);
    let frame = observer.pixels(
        observer.root,
        (geometry.x, geometry.y),
        (outer_width, outer_height),
    );
    let (columns, rows) = (usize::from(outer_width), usize::from(outer_height));
    for (index, &pixel) in frame.iter().enumerate() {
        let (column, row) = (index % columns, index / columns);
        let on_border = column == 0 || row == 0 || column == columns - 1 || row == rows - 1;
        if on_border {
            assert_eq!(pixel, border, "border pixel at {column},{row}");
        } else {
            assert_ne!(pixel, border, "inside pixel at {column},{row}");
        }
    }
}

/// A menu that cannot grab the pointer could not be closed by any click, so it must not
/// stay on the screen.
#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_menu_without_grab_is_not_shown() {
    use x11rb::protocol::xproto::{
        BUTTON_PRESS_EVENT, ButtonPressEvent, ConnectionExt as _, EventMask, GrabMode, GrabStatus,
        KeyButMask,
    };

    let observer = Observer::new();
    let manager = TrayManager::start();
    let session = Session::start("");
    let icon = manager.docked();
    manager.embed(icon, false);

    // Another client holds the pointer, so the tray's grab fails.
    let grab = observer
        .conn
        .grab_pointer(
            false,
            observer.root,
            EventMask::BUTTON_PRESS,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
            x11rb::NONE,
            x11rb::NONE,
            x11rb::CURRENT_TIME,
        )
        .unwrap()
        .reply()
        .unwrap();
    assert_eq!(grab.status, GrabStatus::SUCCESS);
    // With the pointer grabbed no real click reaches the icon; a sent one does.
    let middle = i16::try_from(TRAY_SIDE / 2).unwrap();
    let press = ButtonPressEvent {
        response_type: BUTTON_PRESS_EVENT,
        detail: 3,
        sequence: 0,
        time: x11rb::CURRENT_TIME,
        root: observer.root,
        event: icon,
        child: x11rb::NONE,
        root_x: middle,
        root_y: middle,
        event_x: middle,
        event_y: middle,
        state: KeyButMask::default(),
        same_screen: true,
    };
    observer
        .conn
        .send_event(false, icon, EventMask::BUTTON_PRESS, press)
        .unwrap()
        .check()
        .unwrap();
    // Whatever the tray created for the menu is gone again.
    let deadline = Instant::now() + QUIET;
    while Instant::now() < deadline {
        assert!(
            observer.menus().is_empty(),
            "a menu without a grab is shown"
        );
        thread::sleep(POLL);
    }
    assert_eq!(session.status().as_deref(), Some("inactive"));

    // The tray thread keeps running: once the pointer is free a click opens the menu.
    observer
        .conn
        .ungrab_pointer(x11rb::CURRENT_TIME)
        .unwrap()
        .check()
        .unwrap();
    click_icon(3);
    observer.menu();
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_menu_closes_on_a_press_elsewhere() {
    let observer = Observer::new();
    let manager = TrayManager::start();
    let session = Session::start("");
    manager.embed(manager.docked(), false);
    click_icon(3);
    let menu = observer.menu();
    click_at(ELSEWHERE, 1);
    observer.gone(menu);
    thread::sleep(QUIET);
    assert_eq!(session.status().as_deref(), Some("inactive"));

    click_icon(3);
    assert_ne!(observer.menu(), menu);
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_menu_press_on_the_icon_closes_without_toggle() {
    let observer = Observer::new();
    let manager = TrayManager::start();
    let session = Session::start("");
    manager.embed(manager.docked(), false);
    click_icon(3);
    let menu = observer.menu();
    click_icon(1);
    observer.gone(menu);
    thread::sleep(QUIET);
    assert_eq!(session.status().as_deref(), Some("inactive"));
    click_icon(1);
    wait_for("status active", || {
        session.status().filter(|s| s == "active")
    });
    assert!(observer.menus().is_empty());
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_menu_right_click_closes_an_open_menu() {
    let observer = Observer::new();
    let manager = TrayManager::start();
    let session = Session::start("");
    manager.embed(manager.docked(), false);
    click_icon(3);
    let menu = observer.menu();
    click_icon(3);
    observer.gone(menu);
    // The press that closed the menu opens no new one.
    thread::sleep(QUIET);
    assert!(observer.menus().is_empty());
    assert_eq!(session.status().as_deref(), Some("inactive"));
}

#[test]
#[ignore = "needs an X server; run scripts/x11-test.sh"]
fn x11_tray_menu_closes_when_the_tray_goes() {
    let observer = Observer::new();
    let first = TrayManager::start();
    let session = Session::start("");
    first.embed(first.docked(), false);
    click_icon(3);
    let menu = observer.menu();
    drop(first);
    observer.gone(menu);

    let second = TrayManager::start();
    second.embed(second.docked(), false);
    click_icon(3);
    observer.menu();
    assert_eq!(session.status().as_deref(), Some("inactive"));
}
