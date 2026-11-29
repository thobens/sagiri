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

use std::ffi::OsStr;
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

use super::{Offer, Owned, Owner, Selection};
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

/// How long the owner has to answer. An owner that does not answer in time counts as one
/// that does not answer `TARGETS` at all.
const TIMEOUT: Duration = Duration::from_secs(1);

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
    let root = conn.setup().roots.get(screen)?.root;
    let targets = intern(conn, b"TARGETS")?;
    let property = intern(conn, PROPERTY)?;
    let text = TEXT_TARGETS
        .iter()
        .map(|name| intern(conn, name))
        .collect::<Option<Vec<Atom>>>()?;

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
    conn.convert_selection(window, selection_atom, targets, property, CURRENT_TIME)
        .ok()?;
    conn.flush().ok()?;

    if !answered(conn, window, selection_atom, targets)? {
        return None;
    }
    let reply = conn
        .get_property(true, window, property, AtomEnum::ANY, 0, u32::MAX / 4)
        .ok()?
        .reply()
        .ok()?;
    // A list of targets has the type `ATOM`; some owners use `TARGETS` instead. Anything
    // else, such as an incremental transfer, is not understood here.
    let atom_type: Atom = AtomEnum::ATOM.into();
    if reply.type_ != atom_type && reply.type_ != targets {
        return None;
    }
    let listed: Vec<Atom> = reply.value32()?.collect();
    Some(decide(&listed, &text))
}

/// Waits for the owner's `SelectionNotify`. `Some(true)` if it stored the list of
/// targets, `Some(false)` if it refused, `None` on a connection error or a time-out.
fn answered(conn: &RustConnection, window: Window, selection: Atom, targets: Atom) -> Option<bool> {
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        match conn.poll_for_event().ok()? {
            Some(Event::SelectionNotify(event))
                if event.requestor == window
                    && event.selection == selection
                    && event.target == targets =>
            {
                return Some(event.property != NONE);
            }
            Some(_) => {}
            None => thread::sleep(Duration::from_millis(1)),
        }
    }
    None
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
