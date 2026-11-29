//! Asks the owner of an X11 selection which targets it offers (the ICCCM `TARGETS`
//! request), so that an owner without text can be told apart from one whose text read
//! fails. Some owners, such as `xclip -t image/png`, answer a text request with data of
//! another type; arboard reports that as an error, not as missing content.
//!
//! The query uses its own connection and window, and reads only the list of targets,
//! never the content of the selection.
//!
//! `owner` tells which window owns a selection, so that the session can tell its own
//! write from another program's copy of the same text.
//!
//! `rich` is the one exception to "never the content": it reads the data of every target
//! other than text, only to hash it, so that the session can tell a copy with new rich
//! data from one that a program offers back unchanged. The data and the hash stay in
//! memory. If the selection changes hands during the read, the hash can mix the data of
//! two owners; it then matches no earlier one and counts as different, which is harmless.

use std::ffi::OsStr;
use std::hash::{BuildHasher as _, Hasher as _, RandomState};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, GetPropertyReply, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

use super::{Offer, Owned, Owner, Rich, Selection};
use crate::session::backend::local_display;

/// The targets arboard asks for when it reads text. An owner that lists one of them
/// offers text.
const TEXT_TARGETS: [&[u8]; 6] = [
    b"UTF8_STRING",
    b"text/plain;charset=utf-8",
    b"text/plain;charset=UTF-8",
    b"STRING",
    b"TEXT",
    b"text/plain",
];

/// The property on the query window that receives the list of targets.
const PROPERTY: &[u8] = b"SAGIRI_TARGETS";

/// Targets that describe or act on the selection instead of holding its data (ICCCM).
/// `rich` leaves them out, together with `TEXT_TARGETS`.
const META_TARGETS: [&[u8]; 7] = [
    b"TARGETS",
    b"TIMESTAMP",
    b"MULTIPLE",
    b"SAVE_TARGETS",
    b"DELETE",
    b"INSERT_SELECTION",
    b"INSERT_PROPERTY",
];

/// More targets than this make the rich data unknown.
const MAX_RICH_TARGETS: usize = 64;

/// The most data read for one target, in 4-byte units; more makes the rich data unknown.
const MAX_RICH_WORDS: u32 = 1 << 18;

/// The key of the rich data hash, random per process.
static RICH_HASH: LazyLock<RandomState> = LazyLock::new(RandomState::new);

/// How long the owner has to answer. An owner that does not answer in time counts as one
/// that does not answer `TARGETS` at all.
const TIMEOUT: Duration = Duration::from_secs(1);

/// How long `rich` may take as a whole, the list of targets and all their data together.
/// After that the rich data is unknown, so that a slow owner cannot hold up the session.
const RICH_TIMEOUT: Duration = Duration::from_secs(1);

/// What the owner of `selection` offers. `Offer::Text` or `Offer::NoText` if the owner
/// lists its targets. Otherwise `Offer::Unknown` with:
///
/// - `Owned::NotKnown` if `WAYLAND_DISPLAY` is set, since arboard then tries Wayland (even
///   when it is empty), if `DISPLAY` is not a local display (see `connect`), and if the
///   connection, an atom lookup or the owner request fails;
/// - `Owned::No` if the selection has no owner;
/// - `Owned::Yes` if it has an owner that refuses `TARGETS`, does not answer in time, or
///   answers in a way that is not understood.
pub fn offer(selection: Selection) -> Offer {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return Offer::Unknown(Owned::NotKnown);
    }
    query(selection)
}

/// The window that owns `selection`. `None` if `WAYLAND_DISPLAY` is set (as for `offer`),
/// if a request fails and if the selection has no owner.
pub fn owner(selection: Selection) -> Option<Owner> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return None;
    }
    let (conn, _) = connect()?;
    let selection_atom = selection_atom(&conn, selection)?;
    owner_window(&conn, selection_atom)?.map(Owner)
}

/// A fingerprint of the data of every target that the owner of `selection` lists, except
/// `TEXT_TARGETS` and `META_TARGETS`. `Rich::Unknown` if `WAYLAND_DISPLAY` is set, if the
/// selection has no owner, if a request fails or times out, if the owner refuses
/// `TARGETS`, lists more than `MAX_RICH_TARGETS` targets, or sends a target's data
/// incrementally or larger than `MAX_RICH_WORDS`, or if the whole read takes longer than
/// `RICH_TIMEOUT`. A target the owner refuses counts as one without data. If the
/// selection changes hands during the read, the fingerprint can mix the data of two
/// owners; it then counts as different from every earlier one.
pub fn rich(selection: Selection) -> Rich {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return Rich::Unknown;
    }
    read_rich(selection).map_or(Rich::Unknown, Rich::Known)
}

fn read_rich(selection: Selection) -> Option<u64> {
    let deadline = Instant::now() + RICH_TIMEOUT;
    let (conn, screen) = connect()?;
    let selection_atom = selection_atom(&conn, selection)?;
    owner_window(&conn, selection_atom)??;
    let targets = intern(&conn, b"TARGETS")?;
    let skip = TEXT_TARGETS
        .iter()
        .chain(&META_TARGETS)
        .map(|name| intern(&conn, name))
        .collect::<Option<Vec<Atom>>>()?;
    let query = Query::new(&conn, screen, selection_atom, deadline)?;
    let mut listed = query.target_list(targets)??;
    listed.sort_unstable();
    listed.dedup();
    listed.retain(|atom| *atom != NONE && !skip.contains(atom));
    if listed.len() > MAX_RICH_TARGETS {
        return None;
    }
    let mut hasher = RICH_HASH.build_hasher();
    for target in listed {
        hasher.write_u32(target);
        match query.fetch(target, MAX_RICH_WORDS)? {
            None => hasher.write_u8(0),
            Some(reply) => {
                hasher.write_u8(1);
                hasher.write_u32(reply.type_);
                hasher.write_u8(reply.format);
                hasher.write_usize(reply.value.len());
                hasher.write(&reply.value);
            }
        }
    }
    Some(hasher.finish())
}

/// The display to connect to for a `DISPLAY` of `value`, in the form that `x11rb` reaches
/// over the Unix socket only. `None` without `DISPLAY` and if it is not one of the local
/// forms (a display with a host part is reached over the network).
fn target_display(value: Option<&OsStr>) -> Option<String> {
    local_display(value?).ok()
}

/// A connection to the display of `DISPLAY` over its Unix socket only, and the screen.
/// `None` if `target_display` refuses `DISPLAY` and if the connection fails.
fn connect() -> Option<(RustConnection, usize)> {
    let display = target_display(std::env::var_os("DISPLAY").as_deref())?;
    RustConnection::connect(Some(&display)).ok()
}

/// `Offer::Text` if `listed` contains one of `text`, otherwise `Offer::NoText`.
fn decide(listed: &[Atom], text: &[Atom]) -> Offer {
    if listed
        .iter()
        .any(|atom| *atom != NONE && text.contains(atom))
    {
        Offer::Text
    } else {
        Offer::NoText
    }
}

fn intern(conn: &RustConnection, name: &[u8]) -> Option<Atom> {
    Some(conn.intern_atom(false, name).ok()?.reply().ok()?.atom)
}

fn selection_atom(conn: &RustConnection, selection: Selection) -> Option<Atom> {
    match selection {
        Selection::Clipboard => intern(conn, b"CLIPBOARD"),
        Selection::Primary => Some(AtomEnum::PRIMARY.into()),
    }
}

/// The owner of `selection`: `Some(None)` if there is none, `None` if the request fails.
fn owner_window(conn: &RustConnection, selection: Atom) -> Option<Option<Window>> {
    let owner = conn
        .get_selection_owner(selection)
        .ok()?
        .reply()
        .ok()?
        .owner;
    Some((owner != NONE).then_some(owner))
}

/// Asks for the owner, then for its targets. Once the selection is known to have an
/// owner, every failure is `Offer::Unknown(Owned::Yes)`.
fn query(selection: Selection) -> Offer {
    let Some((conn, screen)) = connect() else {
        return Offer::Unknown(Owned::NotKnown);
    };
    let Some(selection_atom) = selection_atom(&conn, selection) else {
        return Offer::Unknown(Owned::NotKnown);
    };
    match owner_window(&conn, selection_atom) {
        None => Offer::Unknown(Owned::NotKnown),
        Some(None) => Offer::Unknown(Owned::No),
        Some(Some(_)) => {
            list_targets(&conn, screen, selection_atom).unwrap_or(Offer::Unknown(Owned::Yes))
        }
    }
}

/// What the owner of `selection_atom` lists. `None` if a request fails, the owner refuses
/// or does not answer, or its answer is not understood.
fn list_targets(conn: &RustConnection, screen: usize, selection_atom: Atom) -> Option<Offer> {
    let targets = intern(conn, b"TARGETS")?;
    let text = TEXT_TARGETS
        .iter()
        .map(|name| intern(conn, name))
        .collect::<Option<Vec<Atom>>>()?;
    let query = Query::new(conn, screen, selection_atom, Instant::now() + TIMEOUT)?;
    let listed = query.target_list(targets)??;
    Some(decide(&listed, &text))
}

/// Requests to the owner of one selection, answered into a window of its own, all before
/// one deadline.
struct Query<'a> {
    conn: &'a RustConnection,
    window: Window,
    selection: Atom,
    property: Atom,
    incr: Atom,
    deadline: Instant,
}

impl<'a> Query<'a> {
    /// Creates the window that receives the answers. `None` if a request fails.
    fn new(
        conn: &'a RustConnection,
        screen: usize,
        selection: Atom,
        deadline: Instant,
    ) -> Option<Self> {
        let property = intern(conn, PROPERTY)?;
        let incr = intern(conn, b"INCR")?;
        let root = conn.setup().roots.get(screen)?.root;
        let window = conn.generate_id().ok()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            COPY_FROM_PARENT,
            &CreateWindowAux::new(),
        )
        .ok()?;
        Some(Self {
            conn,
            window,
            selection,
            property,
            incr,
            deadline,
        })
    }

    /// The targets that the owner lists: `Some(None)` if it refuses, `None` if a request
    /// fails, it does not answer in time, or its answer is not understood.
    fn target_list(&self, targets: Atom) -> Option<Option<Vec<Atom>>> {
        let Some(reply) = self.fetch(targets, u32::MAX / 4)? else {
            return Some(None);
        };
        // A list of targets has the type `ATOM`; some owners use `TARGETS` instead.
        let atom_type: Atom = AtomEnum::ATOM.into();
        if reply.type_ != atom_type && reply.type_ != targets {
            return None;
        }
        Some(Some(reply.value32()?.collect()))
    }

    /// Asks the owner for `target`, and reads and deletes what it stored, up to `words`
    /// 4-byte units. `Some(None)` if the owner refuses. `None` if a request fails, the
    /// owner does not answer before the deadline, or the data is incremental (`INCR`) or
    /// longer.
    fn fetch(&self, target: Atom, words: u32) -> Option<Option<GetPropertyReply>> {
        let conn = self.conn;
        conn.convert_selection(
            self.window,
            self.selection,
            target,
            self.property,
            CURRENT_TIME,
        )
        .ok()?;
        conn.flush().ok()?;
        if !self.answered(target)? {
            return Some(None);
        }
        let reply = conn
            .get_property(true, self.window, self.property, AtomEnum::ANY, 0, words)
            .ok()?
            .reply()
            .ok()?;
        if reply.type_ == self.incr || reply.bytes_after > 0 {
            return None;
        }
        Some(Some(reply))
    }

    /// Waits for the owner's `SelectionNotify` for `target`. `Some(true)` if it stored
    /// the data, `Some(false)` if it refused, `None` on a connection error or when the
    /// deadline passes.
    fn answered(&self, target: Atom) -> Option<bool> {
        while Instant::now() < self.deadline {
            match self.conn.poll_for_event().ok()? {
                Some(Event::SelectionNotify(event))
                    if event.requestor == self.window
                        && event.selection == self.selection
                        && event.target == target =>
                {
                    return Some(event.property != NONE);
                }
                Some(_) => {}
                None => thread::sleep(Duration::from_millis(1)),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: [Atom; 3] = [31, 40, 41];

    fn target(value: &str) -> Option<String> {
        target_display(Some(OsStr::new(value)))
    }

    #[test]
    fn target_display_is_the_unix_socket_form() {
        assert_eq!(target(":0").as_deref(), Some("unix/:0"));
        assert_eq!(target(":1.2").as_deref(), Some("unix/:1.2"));
        assert_eq!(target("unix:0").as_deref(), Some("unix/:0"));
        assert_eq!(target("unix:3.1").as_deref(), Some("unix/:3.1"));
    }

    /// `target_display` gives `None` for a missing `DISPLAY` and for every form other than
    /// the local ones. On `None`, `connect` returns early and opens no connection.
    #[test]
    fn target_display_refuses_other_forms() {
        assert_eq!(target_display(None), None);
        for value in ["", "localhost:10.0", "192.0.2.7:0", "tcp/host:0", "unix/:0"] {
            assert_eq!(target(value), None, "{value}");
        }
    }

    #[test]
    fn decide_text_target_listed() {
        assert_eq!(decide(&[300, 31], &TEXT), Offer::Text);
        assert_eq!(decide(&[41], &TEXT), Offer::Text);
    }

    #[test]
    fn decide_no_text_target_listed() {
        assert_eq!(decide(&[300, 301], &TEXT), Offer::NoText);
        assert_eq!(decide(&[], &TEXT), Offer::NoText);
    }

    #[test]
    fn decide_ignores_none() {
        assert_eq!(decide(&[NONE], &[NONE, 31]), Offer::NoText);
    }
}
