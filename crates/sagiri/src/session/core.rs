//! The session state machine: which clipboard changes are replaced, what happens on
//! failure, and how Sagiri avoids processing its own output. Driven by `Event`s, with no
//! knowledge of sockets, signals or the display.
//!
//! Nothing here prints or logs, and no type here has a `Debug` that could show clipboard
//! text.

use std::hash::{BuildHasher as _, RandomState};
use std::sync::LazyLock;
use std::sync::mpsc::{Receiver, Sender};

use sagiri_core::config::PrimaryMode;
use sagiri_core::engine::Engine;

use super::notify::{Notice, Notifier};
use crate::clipboard::{Content, Owner, Rich, Selection, SelectionClipboard};

/// A request from the control socket.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Start,
    Stop,
    Toggle,
    Status,
    Quit,
}

/// Something the session loop reacts to.
pub enum Event {
    /// The selection has a new owner.
    Changed(Selection),
    /// A request from the control socket. The reply is the state after the command.
    Command {
        command: Command,
        reply: Sender<bool>,
    },
    /// The hotkey was pressed.
    Toggle,
    BackendLost,
    /// SIGINT or SIGTERM.
    Shutdown,
}

/// What `Session::on_change` did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The session is inactive; the selection was not touched.
    Inactive,
    /// The text was obfuscated and written back, or it was one of this session's
    /// recent outputs offered by another owner and was written back unchanged.
    Replaced,
    /// The text is what this session last wrote to the selection, and the selection is
    /// still held by the owner it had right after that write. Where the owner cannot be
    /// determined, the text alone decides. Also a recent output that other owners have
    /// offered back `MAX_TAKEOVERS` times in a row with the same rich data, or
    /// `HARD_TAKEOVERS` times in a row with any.
    Own,
    /// Files or other content without text; nothing was written.
    Skipped,
    /// Reading or writing failed; the selection was cleared if possible.
    Failed,
}

/// Why `run_loop` ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit {
    Quit,
    Shutdown,
    BackendLost,
}

/// How many outputs per selection count as Sagiri's own, whoever offers them.
const RECENT_OUTPUTS: usize = 4;

/// How often another owner may offer one of Sagiri's recent outputs back with the same
/// rich data before the session stops writing it again. See `Session::on_change`.
const MAX_TAKEOVERS: u32 = 3;

/// How often in a row another owner may offer one of Sagiri's recent outputs back, with
/// any rich data, before the session stops writing it again: the backstop for offers
/// whose rich data cannot be read or differs every time. See `Session::on_change`.
const HARD_TAKEOVERS: u32 = 16;

/// The key of `text_hash`, random per process.
static TEXT_HASH: LazyLock<RandomState> = LazyLock::new(RandomState::new);

/// A keyed hash of a text the session read, so that the next text can be compared with it
/// without keeping the text, which may be an original.
fn text_hash(text: &str) -> u64 {
    TEXT_HASH.hash_one(text)
}

/// How often another owner offered one output back and the session wrote it again.
#[derive(Clone, Copy, Default)]
struct Takeovers {
    /// In a row, with the same rich data.
    same_rich: u32,
    /// In a row, with any rich data.
    any_rich: u32,
    /// The fingerprint of the rich data of the last such offer; `None` before the first
    /// one and where it could not be read.
    rich: Option<u64>,
}

/// One recent output of this session to a selection.
struct Output {
    /// Sagiri's own output, never an original. It lives in memory only.
    text: String,
    takeovers: Takeovers,
}

/// The recent writes of this session to one selection.
#[derive(Default)]
struct History {
    /// Oldest first; the last entry is the last write.
    outputs: std::collections::VecDeque<Output>,
    /// Who owned the selection right after the last write; `None` if that was not known.
    owner: Option<Owner>,
    /// `text_hash` of the last text read from the selection.
    seen: Option<u64>,
}

impl History {
    fn last(&self) -> Option<&Output> {
        self.outputs.back()
    }

    fn find(&self, text: &str) -> Option<&Output> {
        self.outputs.iter().find(|o| o.text == text)
    }

    /// Notes that `text` was read. A text other than the last one read resets the counts.
    fn see(&mut self, text: &str) {
        let hash = text_hash(text);
        if self.seen != Some(hash) {
            self.reset_takeovers();
        }
        self.seen = Some(hash);
    }

    /// Records a write of `text` with the owner it left. An equal older entry is
    /// replaced, so every text appears once.
    fn record(&mut self, text: String, takeovers: Takeovers, owner: Option<Owner>) {
        self.outputs.retain(|o| o.text != text);
        if self.outputs.len() == RECENT_OUTPUTS {
            self.outputs.pop_front();
        }
        self.outputs.push_back(Output { text, takeovers });
        self.owner = owner;
    }

    fn reset_takeovers(&mut self) {
        for output in &mut self.outputs {
            output.takeovers = Takeovers::default();
        }
    }
}

/// The recent writes of this session to each selection.
#[derive(Default)]
struct LastWritten {
    clipboard: History,
    primary: History,
}

impl LastWritten {
    fn slot(&mut self, selection: Selection) -> &mut History {
        match selection {
            Selection::Clipboard => &mut self.clipboard,
            Selection::Primary => &mut self.primary,
        }
    }
}

/// An obfuscating session. Owns the clipboard and is used from one thread only.
pub struct Session {
    engine: Engine,
    clipboard: Box<dyn SelectionClipboard>,
    notifier: Box<dyn Notifier>,
    active: bool,
    primary: PrimaryMode,
    last_written: LastWritten,
}

impl Session {
    /// A new session. It starts inactive.
    pub fn new(
        engine: Engine,
        clipboard: Box<dyn SelectionClipboard>,
        notifier: Box<dyn Notifier>,
    ) -> Self {
        Self {
            engine,
            clipboard,
            notifier,
            active: false,
            primary: PrimaryMode::Off,
            last_written: LastWritten::default(),
        }
    }

    /// Sets how PRIMARY is treated. The default is `PrimaryMode::Off`. With
    /// `PrimaryMode::Mirror`, every text written to the clipboard is written to PRIMARY
    /// as well. With `PrimaryMode::Watch`, starting the session processes PRIMARY too.
    pub fn with_primary(mut self, mode: PrimaryMode) -> Self {
        self.primary = mode;
        self
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Starts or stops the session. Starting also processes what the clipboard holds, and
    /// with `PrimaryMode::Watch` what PRIMARY holds. Setting the current state again does
    /// nothing.
    pub fn set_active(&mut self, active: bool) {
        if active == self.active {
            return;
        }
        self.active = active;
        if active {
            self.notifier.notify(Notice::Started);
            self.on_change(Selection::Clipboard);
            if self.primary == PrimaryMode::Watch {
                self.on_change(Selection::Primary);
            }
        } else {
            self.notifier.notify(Notice::Stopped);
        }
    }

    /// Reacts to a change of `selection`.
    ///
    /// A text that is not one of the last few outputs of this session to `selection` is
    /// obfuscated and written back. A text that is one of them, offered by another owner
    /// than the one the last write left, is Sagiri's output copied back: it is written
    /// again unchanged, so that the other owner's rich formats such as `text/html` do not
    /// survive, and it is not obfuscated a second time, so that it does not drift into
    /// the replacement of the replacement. A program that takes the selection back after
    /// every change of owner would make that go on without end; therefore each output is
    /// written again at most `MAX_TAKEOVERS` (3) times in a row for offers with the same
    /// rich data, after that it counts as own and the other program's offer, with its
    /// formats, stays. An offer whose rich data differs from the last one seen for that
    /// output, or whose rich data cannot be read, is a new copy and starts the count
    /// again, so a new link with the same label is always cleaned. As a backstop for
    /// offers whose rich data cannot be read or differs every time, an output is written
    /// again at most `HARD_TAKEOVERS` (16) times in a row, whatever the rich data. A text
    /// other than the last one read from `selection` resets all counts; files and other
    /// content without text do not.
    pub fn on_change(&mut self, selection: Selection) -> Outcome {
        if !self.active {
            return Outcome::Inactive;
        }
        let text = match self.clipboard.read(selection) {
            Ok(Content::Text(t)) => t,
            Ok(Content::Files | Content::Other) => return Outcome::Skipped,
            Err(_) => return self.fail(selection),
        };
        self.last_written.slot(selection).see(&text);
        if self.is_own(selection, &text) {
            return Outcome::Own;
        }
        let history = self.last_written.slot(selection);
        let (out, takeovers, new_text) = match history.find(&text) {
            Some(output) => {
                let before = output.takeovers;
                if before.any_rich >= HARD_TAKEOVERS {
                    return Outcome::Own;
                }
                let rich = match self.clipboard.rich(selection) {
                    Rich::Known(hash) => Some(hash),
                    Rich::Unknown => None,
                };
                let same = rich.is_some() && rich == before.rich;
                if same && before.same_rich >= MAX_TAKEOVERS {
                    return Outcome::Own;
                }
                let takeovers = Takeovers {
                    same_rich: if same { before.same_rich + 1 } else { 1 },
                    any_rich: before.any_rich + 1,
                    rich,
                };
                (text, takeovers, false)
            }
            None => (self.engine.obfuscate(&text), Takeovers::default(), true),
        };
        let before = self.clipboard.owner(selection);
        if self.clipboard.write_text(selection, &out).is_err() {
            return self.fail(selection);
        }
        // The owner is read right after the write, before anything else happens.
        self.remember(selection, out.clone(), takeovers, before);
        if new_text && selection == Selection::Clipboard && self.primary == PrimaryMode::Mirror {
            self.mirror(&out);
        }
        Outcome::Replaced
    }

    /// Whether `text` in `selection` is this session's last write there: the same text,
    /// and the owner that held the selection right after the write still holds it. Another
    /// program that copies the same text is a new owner, and its other formats, such as
    /// `text/html`, must not survive. Where either owner is unknown, the text decides:
    /// writing again would cause a change of its own, and so on without end.
    fn is_own(&mut self, selection: Selection, text: &str) -> bool {
        let history = self.last_written.slot(selection);
        if history.last().is_none_or(|last| last.text != text) {
            return false;
        }
        let Some(after_write) = history.owner else {
            return true;
        };
        match self.clipboard.owner(selection) {
            Some(now) => now == after_write,
            None => true,
        }
    }

    /// Records a successful write of `out` to `selection`, with the owner it left.
    /// `before` is the owner read just before the write. The query runs on a connection
    /// of its own, which the X server need not order after the write: an owner that is
    /// still `before` may be the previous program, not Sagiri. Then no owner is stored,
    /// and the text alone decides, so that Sagiri never takes its own output for another
    /// program's copy and writes it again.
    fn remember(
        &mut self,
        selection: Selection,
        out: String,
        takeovers: Takeovers,
        before: Option<Owner>,
    ) {
        let owner = self
            .clipboard
            .owner(selection)
            .filter(|&o| Some(o) != before);
        self.last_written
            .slot(selection)
            .record(out, takeovers, owner);
    }

    /// Writes the clipboard's new text to PRIMARY too. A failure is reported but does not
    /// undo the clipboard replacement, which is already correct.
    fn mirror(&mut self, out: &str) {
        let before = self.clipboard.owner(Selection::Primary);
        if self.clipboard.write_text(Selection::Primary, out).is_ok() {
            self.remember(
                Selection::Primary,
                out.to_string(),
                Takeovers::default(),
                before,
            );
        } else {
            self.notifier.notify(Notice::PrimaryNotUpdated);
        }
    }

    /// Fails closed: clears the selection and tells the user.
    fn fail(&mut self, selection: Selection) -> Outcome {
        let notice = match self.clipboard.clear(selection) {
            Ok(()) => Notice::ClipboardCleared,
            Err(_) => Notice::OriginalStillOnClipboard,
        };
        self.notifier.notify(notice);
        Outcome::Failed
    }

    /// Ends the session because the display connection is gone. Only `BackendLost` is
    /// sent, no `Stopped`, and it is sent whether or not the session was active.
    fn backend_lost(&mut self) {
        self.active = false;
        self.notifier.notify(Notice::BackendLost);
    }
}

/// Handles events until one ends the loop. A closed channel counts as `Shutdown`.
pub fn run_loop(session: &mut Session, events: &Receiver<Event>) -> Exit {
    loop {
        let Ok(event) = events.recv() else {
            session.set_active(false);
            return Exit::Shutdown;
        };
        match event {
            Event::Changed(selection) => {
                session.on_change(selection);
            }
            Event::Command { command, reply } => {
                let exit = match command {
                    Command::Start => {
                        session.set_active(true);
                        None
                    }
                    Command::Stop => {
                        session.set_active(false);
                        None
                    }
                    Command::Toggle => {
                        session.set_active(!session.is_active());
                        None
                    }
                    Command::Status => None,
                    Command::Quit => {
                        session.set_active(false);
                        Some(Exit::Quit)
                    }
                };
                // A client that went away does not need an answer.
                let _ = reply.send(session.is_active());
                if let Some(exit) = exit {
                    return exit;
                }
            }
            Event::Toggle => session.set_active(!session.is_active()),
            Event::BackendLost => {
                session.backend_lost();
                return Exit::BackendLost;
            }
            Event::Shutdown => {
                session.set_active(false);
                return Exit::Shutdown;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{FakeSelections, Rich};
    use crate::session::notify::FakeNotifier;
    use Selection::{Clipboard as Clip, Primary};
    use sagiri_core::key::Key;
    use sagiri_core::pseudo::Pseudonymizer;
    use sagiri_core::rules::default_rules;
    use std::array;
    use std::sync::mpsc;

    const SAMPLE: &str = "server 198.51.100.7 is down";

    fn engine() -> Engine {
        let bytes: [u8; 32] = array::from_fn(|i| i as u8);
        Engine::new(Pseudonymizer::new(&Key::from_bytes(bytes)), default_rules())
    }

    fn obfuscated(text: &str) -> String {
        engine().obfuscate(text)
    }

    fn text(s: &str) -> Content {
        Content::Text(s.to_string())
    }

    fn session() -> (Session, FakeSelections, FakeNotifier) {
        let sel = FakeSelections::default();
        let notes = FakeNotifier::default();
        let s = Session::new(engine(), Box::new(sel.clone()), Box::new(notes.clone()));
        (s, sel, notes)
    }

    /// An active session whose activation saw an empty clipboard. The notice record is
    /// left with `Started` only.
    fn active() -> (Session, FakeSelections, FakeNotifier) {
        let (mut s, sel, notes) = session();
        s.set_active(true);
        assert_eq!(notes.notices(), [Notice::Started]);
        (s, sel, notes)
    }

    fn counters(sel: &FakeSelections, selection: Selection) -> (usize, usize, usize) {
        (
            sel.reads(selection),
            sel.writes(selection),
            sel.clears(selection),
        )
    }

    fn run(session: &mut Session, events: Vec<Event>) -> Exit {
        let (tx, rx) = mpsc::channel();
        for e in events {
            tx.send(e).unwrap();
        }
        drop(tx);
        run_loop(session, &rx)
    }

    #[test]
    fn sample_has_a_finding() {
        assert_ne!(obfuscated(SAMPLE), SAMPLE);
    }

    #[test]
    fn inactive_session_never_touches_clipboard() {
        let (mut s, sel, notes) = session();
        sel.set(Clip, text(SAMPLE));
        sel.set(Primary, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Inactive);
        assert_eq!(s.on_change(Primary), Outcome::Inactive);
        s.set_active(false);
        assert!(!s.is_active());
        assert_eq!(counters(&sel, Clip), (0, 0, 0));
        assert_eq!(counters(&sel, Primary), (0, 0, 0));
        assert_eq!(sel.get(Clip), text(SAMPLE));
        assert!(notes.notices().is_empty());
    }

    #[test]
    fn active_session_replaces_text() {
        let (mut s, sel, _) = active();
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.get(Clip), text(&obfuscated(SAMPLE)));
    }

    #[test]
    fn text_without_findings_is_still_written() {
        let (mut s, sel, _) = active();
        sel.set(Clip, text("nothing to see"));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.writes(Clip), 1);
        assert_eq!(sel.get(Clip), text("nothing to see"));
    }

    #[test]
    fn own_write_is_not_reprocessed() {
        let (mut s, sel, _) = active();
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(s.on_change(Clip), Outcome::Own);
        assert_eq!(sel.writes(Clip), 1);
        assert_eq!(sel.get(Clip), text(&obfuscated(SAMPLE)));
    }

    /// Another program that copies Sagiri's output is a new owner, whose other formats
    /// must not survive: the text is replaced again.
    #[test]
    fn recopied_output_is_replaced_again() {
        let (mut s, sel, _) = active();
        let out = obfuscated(SAMPLE);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        sel.set(Clip, text("something else"));
        sel.set(Clip, text(&out));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.writes(Clip), 2);
        // Written again unchanged, not obfuscated a second time.
        assert_eq!(sel.get(Clip), text(&out));
        // The second write is own again.
        assert_eq!(s.on_change(Clip), Outcome::Own);
        assert_eq!(sel.writes(Clip), 2);
    }

    /// Calls `on_change` until it answers `Own`, at most `limit` times, and returns the
    /// outcomes.
    fn until_own(s: &mut Session, selection: Selection, limit: usize) -> Vec<Outcome> {
        let mut outcomes = Vec::new();
        while outcomes.len() < limit {
            let outcome = s.on_change(selection);
            outcomes.push(outcome);
            if outcome == Outcome::Own {
                break;
            }
        }
        outcomes
    }

    /// The writes that a program re-owning after every write gets: the first one plus
    /// `MAX_TAKEOVERS` more.
    const BOUND: usize = 1 + MAX_TAKEOVERS as usize;

    /// A program that takes the selection back with the same text after every write
    /// gets a bounded number of writes, then its copy counts as own.
    #[test]
    fn reowning_owner_ends_after_bound() {
        for (selection, mode) in [(Clip, PrimaryMode::Off), (Primary, PrimaryMode::Watch)] {
            for input in [SAMPLE, "nothing to see"] {
                let (mut s, sel, _) = active_with(mode);
                sel.reown_after_write(selection, true);
                sel.set(selection, text(input));
                let outcomes = until_own(&mut s, selection, 20);
                assert_eq!(outcomes.len(), BOUND + 1, "{selection:?} {input}");
                assert!(outcomes[..BOUND].iter().all(|&o| o == Outcome::Replaced));
                assert_eq!(sel.writes(selection), BOUND, "{selection:?} {input}");
                assert_eq!(sel.get(selection), text(&obfuscated(input)));
                // Further takeovers by the same program are not answered.
                sel.new_owner(selection);
                assert_eq!(s.on_change(selection), Outcome::Own);
                assert_eq!(sel.writes(selection), BOUND);
            }
        }
    }

    /// The bound counts per selection: takeovers on PRIMARY do not use up those of the
    /// clipboard.
    #[test]
    fn takeover_bound_is_per_selection() {
        let (mut s, sel, _) = active_with(PrimaryMode::Watch);
        sel.reown_after_write(Primary, true);
        sel.set(Primary, text(SAMPLE));
        assert_eq!(until_own(&mut s, Primary, 20).len(), BOUND + 1);
        sel.reown_after_write(Clip, true);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(until_own(&mut s, Clip, 20).len(), BOUND + 1);
        assert_eq!(sel.writes(Clip), BOUND);
        assert_eq!(sel.get(Clip), text(&obfuscated(SAMPLE)));
    }

    #[test]
    fn output_copied_back_once_is_taken_over_once() {
        let (mut s, sel, _) = active();
        let out = obfuscated(SAMPLE);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(s.on_change(Clip), Outcome::Own);
        // A person copies the output again in an editor.
        sel.set(Clip, text(&out));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.writes(Clip), 2);
        assert_eq!(sel.get(Clip), text(&out));
        assert_eq!(s.on_change(Clip), Outcome::Own);
        assert_eq!(sel.writes(Clip), 2);
    }

    /// A program that copies back every text it sees: each round offers Sagiri's
    /// output, which is written back unchanged, never the replacement of the
    /// replacement.
    #[test]
    fn output_with_finding_does_not_drift() {
        let (mut s, sel, _) = active();
        let out = obfuscated(SAMPLE);
        assert_ne!(
            obfuscated(&out),
            out,
            "the output must have a finding of its own"
        );
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        for _ in 0..10 {
            let now = sel.get(Clip);
            sel.set(Clip, now);
            s.on_change(Clip);
            assert_eq!(sel.get(Clip), text(&out));
        }
        assert_eq!(sel.writes(Clip), BOUND);
    }

    /// An older output that comes back is not obfuscated again either.
    #[test]
    fn older_output_does_not_drift() {
        let (mut s, sel, _) = active();
        let first = obfuscated(SAMPLE);
        sel.set(Clip, text(SAMPLE));
        s.on_change(Clip);
        sel.set(Clip, text("mail 192.0.2.7 now"));
        s.on_change(Clip);
        sel.set(Clip, text(&first));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.get(Clip), text(&first));
    }

    #[test]
    fn new_text_from_reowning_owner_is_obfuscated() {
        let (mut s, sel, _) = active();
        sel.reown_after_write(Clip, true);
        sel.set(Clip, text(SAMPLE));
        until_own(&mut s, Clip, 20);
        let writes = sel.writes(Clip);
        // The same program now offers a new text.
        let other = "mail 192.0.2.7 now";
        sel.set(Clip, text(other));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.get(Clip), text(&obfuscated(other)));
        assert_eq!(sel.writes(Clip), writes + 1);
    }

    /// A text that is not an output resets the counts: a person who copies the output
    /// again later is taken over again.
    #[test]
    fn new_text_resets_the_takeover_count() {
        let (mut s, sel, _) = active();
        let out = obfuscated(SAMPLE);
        sel.reown_after_write(Clip, true);
        sel.set(Clip, text(SAMPLE));
        until_own(&mut s, Clip, 20);
        sel.reown_after_write(Clip, false);
        sel.set(Clip, text("something else"));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        sel.set(Clip, text(&out));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.get(Clip), text(&out));
    }

    /// Brings `out`, already written once, to the bound with offers by another owner
    /// whose rich data is `rich`, and checks that the next such offer is own.
    fn reach_bound(s: &mut Session, sel: &FakeSelections, out: &str, rich: Rich) {
        sel.set_rich(Clip, rich);
        for round in 0..MAX_TAKEOVERS {
            sel.set(Clip, text(out));
            assert_eq!(s.on_change(Clip), Outcome::Replaced, "round {round}");
        }
        sel.set(Clip, text(out));
        assert_eq!(s.on_change(Clip), Outcome::Own);
    }

    /// Text without a finding is an output too, and reaches the bound like any other.
    #[test]
    fn output_without_finding_reaches_bound() {
        let (mut s, sel, _) = active();
        let plain = "nothing to see";
        sel.set(Clip, text(plain));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        reach_bound(&mut s, &sel, plain, Rich::Known(7));
        assert_eq!(sel.writes(Clip), BOUND);
    }

    /// Another text resets the counts, also when it is another recent output.
    #[test]
    fn different_text_resets_the_counts() {
        let (mut s, sel, _) = active();
        let first = obfuscated(SAMPLE);
        let second = obfuscated("mail 192.0.2.7 now");
        sel.set(Clip, text("mail 192.0.2.7 now"));
        s.on_change(Clip);
        sel.set(Clip, text(SAMPLE));
        s.on_change(Clip);
        reach_bound(&mut s, &sel, &first, Rich::Known(7));
        // Another recent output, offered back by another program.
        sel.set(Clip, text(&second));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.get(Clip), text(&second));
        // The first output is taken over again, up to the bound.
        reach_bound(&mut s, &sel, &first, Rich::Known(7));
    }

    /// A copy-back with other rich data is a new copy, such as a new link with the same
    /// label: it is always written again, never left with its formats.
    #[test]
    fn different_rich_data_resets_the_count() {
        let (mut s, sel, _) = active();
        let plain = "Dashboard";
        sel.set(Clip, text(plain));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        for link in 0..10 {
            sel.set_rich(Clip, Rich::Known(100 + link));
            sel.set(Clip, text(plain));
            assert_eq!(s.on_change(Clip), Outcome::Replaced, "link {link}");
        }
        assert_eq!(sel.writes(Clip), 11);
        // Back to one that was seen before, but not the last one: a new copy too.
        sel.set_rich(Clip, Rich::Known(100));
        sel.set(Clip, text(plain));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
    }

    /// The same rich data offered back again and again reaches the bound.
    #[test]
    fn identical_rich_data_reaches_bound() {
        let (mut s, sel, _) = active();
        let out = obfuscated(SAMPLE);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        reach_bound(&mut s, &sel, &out, Rich::Known(42));
        assert_eq!(sel.writes(Clip), BOUND);
        // New rich data for the same output starts the count again.
        reach_bound(&mut s, &sel, &out, Rich::Known(43));
        assert_eq!(sel.writes(Clip), 2 * BOUND - 1);
    }

    /// Rich data that cannot be read counts as different: the copy is always cleaned.
    #[test]
    fn unknown_rich_data_counts_as_different() {
        let (mut s, sel, _) = active();
        let out = obfuscated(SAMPLE);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        sel.set_rich(Clip, Rich::Unknown);
        for round in 0..10 {
            sel.set(Clip, text(&out));
            assert_eq!(s.on_change(Clip), Outcome::Replaced, "round {round}");
        }
        assert_eq!(sel.get(Clip), text(&out));
    }

    /// A program whose rich data cannot be read, or differs in every round, gets
    /// `HARD_TAKEOVERS` rewrites in a row and no more; another text starts again.
    #[test]
    fn takeovers_end_at_backstop() {
        for unknown in [true, false] {
            let (mut s, sel, _) = active();
            let out = obfuscated(SAMPLE);
            sel.set(Clip, text(SAMPLE));
            assert_eq!(s.on_change(Clip), Outcome::Replaced);
            let mut outcomes = Vec::new();
            for round in 0..40 {
                sel.set_rich(
                    Clip,
                    if unknown {
                        Rich::Unknown
                    } else {
                        Rich::Known(1000 + round)
                    },
                );
                sel.set(Clip, text(&out));
                outcomes.push(s.on_change(Clip));
            }
            let hard = HARD_TAKEOVERS as usize;
            assert!(outcomes[..hard].iter().all(|&o| o == Outcome::Replaced));
            assert!(outcomes[hard..].iter().all(|&o| o == Outcome::Own));
            assert_eq!(sel.writes(Clip), 1 + hard, "unknown {unknown}");
            // Another text in between starts the count again.
            sel.set(Clip, text("something else"));
            assert_eq!(s.on_change(Clip), Outcome::Replaced);
            sel.set(Clip, text(&out));
            assert_eq!(s.on_change(Clip), Outcome::Replaced);
        }
    }

    /// Writing an output again unchanged does not touch PRIMARY: it already holds that
    /// output from the first write.
    #[test]
    fn takeover_is_not_mirrored() {
        let (mut s, sel, _) = active_with(PrimaryMode::Mirror);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        sel.set(Clip, text(&obfuscated(SAMPLE)));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.writes(Clip), 2);
        assert_eq!(sel.writes(Primary), 1);
    }

    #[test]
    fn same_text_from_another_owner_is_written_again() {
        let (mut s, sel, _) = active();
        sel.set(Clip, text("nothing to see"));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        sel.set(Clip, text("nothing to see"));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.writes(Clip), 2);
        assert_eq!(sel.get(Clip), text("nothing to see"));
        assert_eq!(s.on_change(Clip), Outcome::Own);
        assert_eq!(sel.writes(Clip), 2);
    }

    #[test]
    fn unknown_owner_falls_back_to_text() {
        let (mut s, sel, _) = active();
        sel.owners_unknown(true);
        sel.set(Clip, text("nothing to see"));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        sel.set(Clip, text("nothing to see"));
        assert_eq!(s.on_change(Clip), Outcome::Own);
        assert_eq!(sel.writes(Clip), 1);
    }

    /// The owner query after a write can run before the X server has handled the write's
    /// change of owner, and see the previous program. The text then decides, and Sagiri's
    /// own output is not obfuscated a second time.
    #[test]
    fn owner_unchanged_by_write_falls_back_to_text() {
        let (mut s, sel, _) = active();
        sel.set(Clip, text(SAMPLE));
        sel.owner_lags(true);
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        // Sagiri's ownership arrives late, and so does its change event.
        sel.new_owner(Clip);
        assert_eq!(s.on_change(Clip), Outcome::Own);
        assert_eq!(sel.writes(Clip), 1);
        assert_eq!(sel.get(Clip), text(&obfuscated(SAMPLE)));
    }

    /// The same for the PRIMARY mirror.
    #[test]
    fn mirror_owner_unchanged_by_write_falls_back_to_text() {
        let (mut s, sel, _) = active_with(PrimaryMode::Mirror);
        sel.set(Clip, text(SAMPLE));
        sel.set(Primary, text(SAMPLE));
        sel.owner_lags(true);
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        sel.new_owner(Primary);
        assert_eq!(s.on_change(Primary), Outcome::Own);
        assert_eq!(sel.writes(Primary), 1);
    }

    /// An owner that was known after the write but cannot be determined now: the text
    /// decides, as without any owner.
    #[test]
    fn owner_lost_after_write_falls_back_to_text() {
        let (mut s, sel, _) = active();
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        sel.set(Clip, text(&obfuscated(SAMPLE)));
        sel.owners_unknown(true);
        assert_eq!(s.on_change(Clip), Outcome::Own);
        assert_eq!(sel.writes(Clip), 1);
    }

    #[test]
    fn same_primary_text_from_another_owner_is_replaced() {
        let (mut s, sel, _) = active_with(PrimaryMode::Watch);
        sel.set(Primary, text("nothing to see"));
        assert_eq!(s.on_change(Primary), Outcome::Replaced);
        sel.set(Primary, text("nothing to see"));
        assert_eq!(s.on_change(Primary), Outcome::Replaced);
        assert_eq!(sel.writes(Primary), 2);
    }

    #[test]
    fn files_are_left_untouched() {
        let (mut s, sel, notes) = active();
        sel.set(Clip, Content::Files);
        assert_eq!(s.on_change(Clip), Outcome::Skipped);
        assert_eq!((sel.writes(Clip), sel.clears(Clip)), (0, 0));
        assert_eq!(sel.get(Clip), Content::Files);
        assert_eq!(notes.notices(), [Notice::Started]);
    }

    #[test]
    fn non_text_is_left_untouched() {
        let (mut s, sel, notes) = active();
        sel.set(Primary, Content::Other);
        assert_eq!(s.on_change(Primary), Outcome::Skipped);
        assert_eq!((sel.writes(Primary), sel.clears(Primary)), (0, 0));
        assert_eq!(notes.notices(), [Notice::Started]);
    }

    #[test]
    fn selections_are_tracked_separately() {
        let (mut s, sel, _) = active();
        let out = obfuscated(SAMPLE);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        sel.set(Primary, text(&out));
        assert_eq!(s.on_change(Primary), Outcome::Replaced);
        assert_eq!(sel.writes(Primary), 1);
        assert_eq!(sel.get(Primary), text(&obfuscated(&out)));
        // The primary write does not disturb what counts as own on the clipboard.
        assert_eq!(s.on_change(Clip), Outcome::Own);
    }

    #[test]
    fn activation_processes_current_clipboard() {
        let (mut s, sel, notes) = session();
        sel.set(Clip, text(SAMPLE));
        s.set_active(true);
        assert!(s.is_active());
        assert_eq!(sel.get(Clip), text(&obfuscated(SAMPLE)));
        assert_eq!(notes.notices(), [Notice::Started]);
        assert_eq!(counters(&sel, Primary), (0, 0, 0));
    }

    #[test]
    fn activating_twice_is_a_no_op() {
        let (mut s, sel, notes) = session();
        sel.set(Clip, text(SAMPLE));
        s.set_active(true);
        s.set_active(true);
        assert_eq!(notes.notices(), [Notice::Started]);
        assert_eq!(sel.writes(Clip), 1);
        assert_eq!(sel.reads(Clip), 1);
    }

    #[test]
    fn last_written_survives_stop_and_start() {
        let (mut s, sel, notes) = session();
        sel.set(Clip, text(SAMPLE));
        s.set_active(true);
        s.set_active(false);
        s.set_active(true);
        assert_eq!(sel.writes(Clip), 1);
        assert_eq!(sel.get(Clip), text(&obfuscated(SAMPLE)));
        assert_eq!(
            notes.notices(),
            [Notice::Started, Notice::Stopped, Notice::Started]
        );
    }

    #[test]
    fn write_failure_clears_and_notifies() {
        let (mut s, sel, notes) = active();
        sel.set(Clip, text(SAMPLE));
        sel.fail_write(Clip, true);
        assert_eq!(s.on_change(Clip), Outcome::Failed);
        assert_eq!(sel.clears(Clip), 1);
        assert_eq!(sel.get(Clip), Content::Other);
        assert_eq!(notes.notices(), [Notice::Started, Notice::ClipboardCleared]);
        // The clear shows up as a change too, and is skipped.
        assert_eq!(s.on_change(Clip), Outcome::Skipped);
    }

    #[test]
    fn read_failure_clears_and_notifies() {
        let (mut s, sel, notes) = active();
        sel.set(Primary, text(SAMPLE));
        sel.fail_read(Primary, true);
        assert_eq!(s.on_change(Primary), Outcome::Failed);
        assert_eq!(counters(&sel, Primary), (1, 0, 1));
        assert_eq!(sel.get(Primary), Content::Other);
        assert_eq!(notes.notices(), [Notice::Started, Notice::ClipboardCleared]);
    }

    #[test]
    fn write_and_clear_failure_notifies_original_kept() {
        let (mut s, sel, notes) = active();
        sel.set(Clip, text(SAMPLE));
        sel.fail_write(Clip, true);
        sel.fail_clear(Clip, true);
        assert_eq!(s.on_change(Clip), Outcome::Failed);
        assert_eq!(sel.get(Clip), text(SAMPLE));
        assert_eq!(
            notes.notices(),
            [Notice::Started, Notice::OriginalStillOnClipboard]
        );
    }

    #[test]
    fn failed_write_is_not_remembered() {
        let (mut s, sel, _) = active();
        let out = obfuscated(SAMPLE);
        sel.set(Clip, text(SAMPLE));
        sel.fail_write(Clip, true);
        sel.fail_clear(Clip, true);
        assert_eq!(s.on_change(Clip), Outcome::Failed);
        sel.fail_write(Clip, false);
        sel.set(Clip, text(&out));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
    }

    fn session_with(mode: PrimaryMode) -> (Session, FakeSelections, FakeNotifier) {
        let (s, sel, notes) = session();
        (s.with_primary(mode), sel, notes)
    }

    /// Like `active`, with the given PRIMARY mode.
    fn active_with(mode: PrimaryMode) -> (Session, FakeSelections, FakeNotifier) {
        let (mut s, sel, notes) = session_with(mode);
        s.set_active(true);
        assert_eq!(notes.notices(), [Notice::Started]);
        (s, sel, notes)
    }

    #[test]
    fn mirror_writes_primary_after_replacement() {
        let (mut s, sel, notes) = active_with(PrimaryMode::Mirror);
        sel.set(Clip, text(SAMPLE));
        sel.set(Primary, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        let out = text(&obfuscated(SAMPLE));
        assert_eq!(sel.get(Clip), out);
        assert_eq!(sel.get(Primary), out);
        assert_eq!(sel.writes(Primary), 1);
        // The mirror never reads PRIMARY.
        assert_eq!(sel.reads(Primary), 0);
        assert_eq!(notes.notices(), [Notice::Started]);
    }

    #[test]
    fn off_never_touches_primary() {
        let (mut s, sel, _) = active();
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(counters(&sel, Primary), (0, 0, 0));

        let (mut s, sel, _) = active_with(PrimaryMode::Off);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(counters(&sel, Primary), (0, 0, 0));
    }

    #[test]
    fn watch_mode_does_not_mirror() {
        let (mut s, sel, notes) = active_with(PrimaryMode::Watch);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.get(Clip), text(&obfuscated(SAMPLE)));
        // The one read is the activation looking at PRIMARY, which held no text.
        assert_eq!(counters(&sel, Primary), (1, 0, 0));
        assert_eq!(notes.notices(), [Notice::Started]);
    }

    #[test]
    fn watch_replaces_primary_text() {
        let (mut s, sel, notes) = active_with(PrimaryMode::Watch);
        sel.set(Primary, text(SAMPLE));
        assert_eq!(s.on_change(Primary), Outcome::Replaced);
        assert_eq!(sel.get(Primary), text(&obfuscated(SAMPLE)));
        assert_eq!(sel.writes(Primary), 1);
        // Only PRIMARY is touched; nothing goes to the clipboard.
        assert_eq!(sel.writes(Clip), 0);
        assert_eq!(notes.notices(), [Notice::Started]);
    }

    #[test]
    fn own_primary_write_is_not_reprocessed() {
        let (mut s, sel, _) = active_with(PrimaryMode::Watch);
        sel.set(Primary, text(SAMPLE));
        assert_eq!(s.on_change(Primary), Outcome::Replaced);
        // Sagiri's own write produces a notification of its own.
        assert_eq!(s.on_change(Primary), Outcome::Own);
        assert_eq!(sel.writes(Primary), 1);
        assert_eq!(sel.get(Primary), text(&obfuscated(SAMPLE)));
    }

    #[test]
    fn watch_activation_processes_both_selections() {
        let (mut s, sel, notes) = session_with(PrimaryMode::Watch);
        sel.set(Clip, text(SAMPLE));
        sel.set(Primary, text("mail 192.0.2.7 now"));
        s.set_active(true);
        assert_eq!(sel.get(Clip), text(&obfuscated(SAMPLE)));
        assert_eq!(sel.get(Primary), text(&obfuscated("mail 192.0.2.7 now")));
        assert_eq!(counters(&sel, Clip), (1, 1, 0));
        assert_eq!(counters(&sel, Primary), (1, 1, 0));
        assert_eq!(notes.notices(), [Notice::Started]);

        // Other modes leave PRIMARY alone on activation.
        for mode in [PrimaryMode::Off, PrimaryMode::Mirror] {
            let (mut s, sel, _) = session_with(mode);
            sel.set(Primary, text(SAMPLE));
            s.set_active(true);
            assert_eq!(sel.reads(Primary), 0, "{mode:?}");
            assert_eq!(sel.get(Primary), text(SAMPLE), "{mode:?}");
        }
    }

    #[test]
    fn watch_failure_clears_primary_only() {
        let (mut s, sel, notes) = active_with(PrimaryMode::Watch);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        let clip = sel.get(Clip);
        let clip_counters = counters(&sel, Clip);
        sel.set(Primary, text(SAMPLE));
        sel.fail_write(Primary, true);
        assert_eq!(s.on_change(Primary), Outcome::Failed);
        assert_eq!(sel.clears(Primary), 1);
        assert_eq!(sel.get(Primary), Content::Other);
        assert_eq!(counters(&sel, Clip), clip_counters);
        assert_eq!(sel.clears(Clip), 0);
        assert_eq!(sel.get(Clip), clip);
        assert_eq!(notes.notices(), [Notice::Started, Notice::ClipboardCleared]);
    }

    #[test]
    fn mirror_skips_own_and_skipped_outcomes() {
        let (mut s, sel, _) = active_with(PrimaryMode::Mirror);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.writes(Primary), 1);
        // A repeated event for the same clipboard content.
        assert_eq!(s.on_change(Clip), Outcome::Own);
        assert_eq!(sel.writes(Primary), 1);
        // A file copy.
        sel.set(Clip, Content::Files);
        assert_eq!(s.on_change(Clip), Outcome::Skipped);
        assert_eq!(sel.writes(Primary), 1);
        assert_eq!(sel.get(Primary), text(&obfuscated(SAMPLE)));
    }

    #[test]
    fn mirror_skips_failed_and_inactive_outcomes() {
        let (mut s, sel, _) = active_with(PrimaryMode::Mirror);
        sel.set(Clip, text(SAMPLE));
        sel.fail_write(Clip, true);
        assert_eq!(s.on_change(Clip), Outcome::Failed);
        assert_eq!(counters(&sel, Primary), (0, 0, 0));

        let (mut s, sel, _) = session_with(PrimaryMode::Mirror);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Inactive);
        assert_eq!(counters(&sel, Primary), (0, 0, 0));
    }

    #[test]
    fn mirror_failure_keeps_clipboard_replacement() {
        let (mut s, sel, notes) = active_with(PrimaryMode::Mirror);
        sel.set(Clip, text(SAMPLE));
        sel.set(Primary, text(SAMPLE));
        sel.fail_write(Primary, true);
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(sel.get(Clip), text(&obfuscated(SAMPLE)));
        assert_eq!(sel.clears(Clip), 0);
        assert_eq!(sel.clears(Primary), 0);
        assert_eq!(
            notes.notices(),
            [Notice::Started, Notice::PrimaryNotUpdated]
        );
        // The clipboard write is still remembered as own.
        assert_eq!(s.on_change(Clip), Outcome::Own);
    }

    #[test]
    fn failed_mirror_is_not_remembered() {
        let (mut s, sel, _) = active_with(PrimaryMode::Mirror);
        let out = obfuscated(SAMPLE);
        sel.set(Clip, text(SAMPLE));
        sel.fail_write(Primary, true);
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        sel.fail_write(Primary, false);
        sel.set(Primary, text(&out));
        assert_eq!(s.on_change(Primary), Outcome::Replaced);
    }

    #[test]
    fn mirrored_text_counts_as_own_write() {
        let (mut s, sel, _) = active_with(PrimaryMode::Mirror);
        sel.set(Clip, text(SAMPLE));
        assert_eq!(s.on_change(Clip), Outcome::Replaced);
        assert_eq!(s.on_change(Primary), Outcome::Own);
        assert_eq!(sel.writes(Primary), 1);
    }

    #[test]
    fn activation_mirrors_too() {
        let (mut s, sel, notes) = session_with(PrimaryMode::Mirror);
        sel.set(Clip, text(SAMPLE));
        s.set_active(true);
        let out = text(&obfuscated(SAMPLE));
        assert_eq!(sel.get(Clip), out);
        assert_eq!(sel.get(Primary), out);
        assert_eq!(notes.notices(), [Notice::Started]);
    }

    #[test]
    fn commands_reply_with_state() {
        use Command::*;
        // (command, active before, reply, exit)
        let table = [
            (Start, false, true, Exit::Shutdown),
            (Start, true, true, Exit::Shutdown),
            (Stop, false, false, Exit::Shutdown),
            (Stop, true, false, Exit::Shutdown),
            (Toggle, false, true, Exit::Shutdown),
            (Toggle, true, false, Exit::Shutdown),
            (Status, false, false, Exit::Shutdown),
            (Status, true, true, Exit::Shutdown),
            (Quit, false, false, Exit::Quit),
            (Quit, true, false, Exit::Quit),
        ];
        for (command, before, expected, exit) in table {
            let (mut s, _, _) = session();
            s.set_active(before);
            let (reply_tx, reply_rx) = mpsc::channel();
            let (tx, rx) = mpsc::channel();
            tx.send(Event::Command {
                command,
                reply: reply_tx,
            })
            .unwrap();
            if command != Quit {
                // Read the state the command left, before the loop ends.
                let (status_tx, status_rx) = mpsc::channel();
                tx.send(Event::Command {
                    command: Status,
                    reply: status_tx,
                })
                .unwrap();
                drop(tx);
                assert_eq!(run_loop(&mut s, &rx), exit, "{command:?} from {before}");
                assert_eq!(status_rx.recv(), Ok(expected), "{command:?} from {before}");
            } else {
                drop(tx);
                assert_eq!(run_loop(&mut s, &rx), exit, "{command:?} from {before}");
            }
            assert_eq!(reply_rx.recv(), Ok(expected), "{command:?} from {before}");
            assert_eq!(reply_rx.try_recv().ok(), None, "one reply per command");
        }
    }

    #[test]
    fn toggle_event_flips_state() {
        let (mut s, sel, notes) = session();
        sel.set(Clip, text(SAMPLE));
        let (status_tx, status_rx) = mpsc::channel();
        let events = vec![
            Event::Toggle,
            Event::Command {
                command: Command::Status,
                reply: status_tx.clone(),
            },
            Event::Toggle,
            Event::Command {
                command: Command::Status,
                reply: status_tx,
            },
        ];
        assert_eq!(run(&mut s, events), Exit::Shutdown);
        assert_eq!(status_rx.iter().collect::<Vec<_>>(), [true, false]);
        assert_eq!(sel.get(Clip), text(&obfuscated(SAMPLE)));
        assert_eq!(notes.notices(), [Notice::Started, Notice::Stopped]);
    }

    #[test]
    fn changed_event_runs_on_change() {
        let (mut s, sel, _) = active();
        sel.set(Primary, text(SAMPLE));
        assert_eq!(run(&mut s, vec![Event::Changed(Primary)]), Exit::Shutdown);
        assert_eq!(sel.get(Primary), text(&obfuscated(SAMPLE)));
    }

    #[test]
    fn quit_and_shutdown_stop_an_active_session() {
        for (event, exit) in [
            (
                Event::Command {
                    command: Command::Quit,
                    reply: mpsc::channel().0,
                },
                Exit::Quit,
            ),
            (Event::Shutdown, Exit::Shutdown),
        ] {
            let (mut s, _, notes) = active();
            let (tx, rx) = mpsc::channel();
            tx.send(event).unwrap();
            // Still open: the loop must end on the event itself.
            assert_eq!(run_loop(&mut s, &rx), exit);
            assert!(!s.is_active());
            assert_eq!(notes.notices(), [Notice::Started, Notice::Stopped]);
            drop(tx);
        }
    }

    #[test]
    fn events_after_the_ending_one_are_not_handled() {
        let (mut s, sel, _) = session();
        sel.set(Clip, text(SAMPLE));
        assert_eq!(
            run(&mut s, vec![Event::Shutdown, Event::Toggle]),
            Exit::Shutdown
        );
        assert!(!s.is_active());
        assert_eq!(counters(&sel, Clip), (0, 0, 0));
    }

    #[test]
    fn backend_lost_notifies_and_exits() {
        let (mut s, _, notes) = active();
        let (tx, rx) = mpsc::channel();
        tx.send(Event::BackendLost).unwrap();
        assert_eq!(run_loop(&mut s, &rx), Exit::BackendLost);
        assert!(!s.is_active());
        assert_eq!(notes.notices(), [Notice::Started, Notice::BackendLost]);
        drop(tx);
    }

    #[test]
    fn backend_lost_notifies_an_inactive_session_too() {
        let (mut s, sel, notes) = session();
        let (tx, rx) = mpsc::channel();
        tx.send(Event::BackendLost).unwrap();
        assert_eq!(run_loop(&mut s, &rx), Exit::BackendLost);
        assert!(!s.is_active());
        assert_eq!(notes.notices(), [Notice::BackendLost]);
        assert_eq!(counters(&sel, Clip), (0, 0, 0));
        drop(tx);
    }

    #[test]
    fn closed_channel_ends_the_loop() {
        let (mut s, _, notes) = session();
        assert_eq!(run(&mut s, vec![]), Exit::Shutdown);
        assert!(notes.notices().is_empty());

        let (mut s, _, notes) = active();
        assert_eq!(run(&mut s, vec![]), Exit::Shutdown);
        assert!(!s.is_active());
        assert_eq!(notes.notices(), [Notice::Started, Notice::Stopped]);
    }

    #[test]
    fn dropped_reply_receiver_is_ignored() {
        let (mut s, _, _) = session();
        let (gone_tx, gone_rx) = mpsc::channel();
        drop(gone_rx);
        let (status_tx, status_rx) = mpsc::channel();
        let events = vec![
            Event::Command {
                command: Command::Start,
                reply: gone_tx,
            },
            Event::Command {
                command: Command::Status,
                reply: status_tx,
            },
        ];
        assert_eq!(run(&mut s, events), Exit::Shutdown);
        assert_eq!(status_rx.recv(), Ok(true));
    }
}
