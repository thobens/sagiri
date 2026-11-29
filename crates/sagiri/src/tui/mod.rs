//! The terminal UI: paste, obfuscate, copy.

pub mod app;
pub mod ui;

use std::io::{Write, stdout};
use std::panic::PanicHookInfo;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Context as _;
use crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste};
use crossterm::execute;
use ratatui::layout::Rect;
use sagiri_core::engine::Engine;

use crate::clipboard::SystemClipboard;
use app::{App, action_for};

static RESTORED: AtomicBool = AtomicBool::new(false);

/// Puts the terminal back to normal. Runs at most once: leaving the alternate screen twice
/// can make some terminals restore a saved cursor position a second time, which would move
/// the cursor above a message printed in between (the panic report).
fn restore_terminal() {
    if RESTORED.swap(true, Ordering::SeqCst) {
        return;
    }
    // Errors cannot be handled usefully while tearing down.
    let _ = execute!(stdout(), DisableBracketedPaste);
    ratatui::restore();
}

/// Restores the terminal when dropped, on every exit path.
struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

/// Writes the report of a panic to `out`: the location, never the message. The message
/// could quote text from the buffer (a slicing error does), and pasted text must never be
/// printed.
fn report_panic(info: &PanicHookInfo<'_>, out: &mut impl Write) {
    // Errors cannot be handled usefully while panicking.
    let _ = match info.location() {
        Some(l) => writeln!(
            out,
            "sagiri: internal error at {}:{} (message withheld)",
            l.file(),
            l.line()
        ),
        None => writeln!(out, "sagiri: internal error (message withheld)"),
    };
}

/// Restores the terminal first, so the report stays visible, then reports the panic on
/// stderr (see `report_panic`).
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        restore_terminal();
        report_panic(info, &mut std::io::stderr());
    }));
}

/// Runs the interactive UI until the user quits.
pub fn run(engine: Engine) -> anyhow::Result<()> {
    let mut app = App::new(engine, Box::new(SystemClipboard::new()));
    // The guard comes first so that a failed init (raw mode on, alternate screen not
    // entered) is also cleaned up.
    let _guard = TerminalGuard;
    let mut terminal = ratatui::try_init().context("cannot start the terminal UI")?;
    install_panic_hook();
    execute!(stdout(), EnableBracketedPaste).context("cannot enable bracketed paste")?;

    while !app.should_quit() {
        let size = terminal.size().context("cannot read the terminal size")?;
        let area = Rect::new(0, 0, size.width, size.height);
        app.set_page_size(ui::page_size(area, app.entries().len()));
        app.set_pane_width(ui::pane_width(area, app.entries().len()));
        terminal
            .draw(|frame| ui::draw(&app, frame))
            .context("cannot draw the screen")?;
        let event = event::read().context("cannot read terminal input")?;
        if let Some(action) = action_for(&event) {
            app.update(action);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn panic_report_withholds_the_message() {
        // The hook is process-wide: panics of other test threads go to the previous hook.
        let previous = Arc::new(std::panic::take_hook());
        let report = Arc::new(Mutex::new(Vec::new()));
        let me = std::thread::current().id();
        {
            let previous = Arc::clone(&previous);
            let report = Arc::clone(&report);
            std::panic::set_hook(Box::new(move |info| {
                if std::thread::current().id() == me {
                    report_panic(info, &mut *report.lock().unwrap());
                } else {
                    previous(info);
                }
            }));
        }
        let line = line!() + 1;
        let result = std::panic::catch_unwind(|| panic!("CANARY-7f3a"));
        drop(std::panic::take_hook());
        if let Ok(previous) = Arc::try_unwrap(previous) {
            std::panic::set_hook(previous);
        }
        assert!(result.is_err());
        let text = String::from_utf8(report.lock().unwrap().clone()).unwrap();
        assert!(!text.contains("CANARY"), "{text}");
        assert!(text.contains(&format!("{}:{line}", file!())), "{text}");
        assert!(text.contains("message withheld"), "{text}");
    }
}
