//! The tray icon on X11: a thread that embeds a small window in the system tray
//! (freedesktop System Tray Protocol, which builds on XEmbed), draws the state of the
//! session into it and reports a click with button 1 as `Event::Toggle`. A click with
//! button 3 opens a menu that shows the version; the next press anywhere closes it.
//!
//! Without a tray manager the thread waits for one, and it docks again when the manager
//! is replaced. It has its own connection and never reads or writes a selection. When
//! the connection ends the thread ends silently: the watcher reports the lost display.

use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread;

use anyhow::Context as _;
use x11rb::connection::Connection;
use x11rb::errors::{ConnectionError, ReplyError, ReplyOrIdError};
use x11rb::protocol::Event as XEvent;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, BackPixmap, ButtonPressEvent, ChangeGCAux, ChangeWindowAttributesAux, Char2b,
    ClientMessageEvent, Colormap, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _,
    CreateGCAux, CreateWindowAux, EventMask, Font, Gcontext, GrabMode, GrabStatus, PropMode,
    Rectangle, Screen, StackMode, Visualid, Visualtype, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

use super::core::Event;
use super::tray::{self, Rgb, TrayState};

/// The side of the icon window before the tray manager gives it a size.
const INITIAL_SIDE: u16 = 24;

/// The mouse button that toggles the session.
const TOGGLE_BUTTON: u8 = 1;

/// The mouse button that opens the menu.
const MENU_BUTTON: u8 = 3;

/// The border of the menu, in pixels.
const MENU_BORDER_WIDTH: u16 = 1;

/// The window name and the instance and class names of the icon window.
const NAME: &[u8] = b"Sagiri";
const CLASS: &[u8] = b"sagiri-session\0Sagiri\0";

/// The atoms the thread needs.
#[derive(Clone, Copy)]
struct Atoms {
    /// `_NET_SYSTEM_TRAY_S<screen>`, owned by the tray manager.
    selection: Atom,
    opcode: Atom,
    visual: Atom,
    manager: Atom,
    xembed_info: Atom,
    net_wm_name: Atom,
    utf8_string: Atom,
    net_wm_window_type: Atom,
    popup_menu: Atom,
    /// The type of the message that the waker of `TrayState` sends.
    wake: Atom,
}

impl Atoms {
    fn intern(conn: &RustConnection, screen: usize) -> anyhow::Result<Self> {
        let atom = |name: &str| -> anyhow::Result<Atom> {
            Ok(conn
                .intern_atom(false, name.as_bytes())
                .context("cannot look up an atom of the tray protocol")?
                .reply()
                .context("cannot look up an atom of the tray protocol")?
                .atom)
        };
        Ok(Self {
            selection: atom(&tray::selection_name(screen))?,
            opcode: atom("_NET_SYSTEM_TRAY_OPCODE")?,
            visual: atom("_NET_SYSTEM_TRAY_VISUAL")?,
            manager: atom("MANAGER")?,
            xembed_info: atom("_XEMBED_INFO")?,
            net_wm_name: atom("_NET_WM_NAME")?,
            utf8_string: atom("UTF8_STRING")?,
            net_wm_window_type: atom("_NET_WM_WINDOW_TYPE")?,
            popup_menu: atom("_NET_WM_WINDOW_TYPE_POPUP_MENU")?,
            wake: atom("_SAGIRI_TRAY_WAKE")?,
        })
    }
}

/// Connects to the X server and starts the tray thread. From then on a change of `state`
/// redraws the icon. Errors in the set-up are returned before the thread runs; a missing
/// tray manager is not an error. `display` has the form `unix/:N` of
/// `backend::local_display`, so the connection is a Unix socket.
pub fn start(display: &str, events: Sender<Event>, state: Arc<TrayState>) -> anyhow::Result<()> {
    let (conn, screen) =
        RustConnection::connect(Some(display)).context("cannot connect to the X server")?;
    let conn = Arc::new(conn);
    let atoms = Atoms::intern(&conn, screen)?;
    let root = conn.setup().roots[screen].root;

    // Never mapped. It exists so that the waker has a window of this connection to send
    // its message to.
    let wake_window = conn
        .generate_id()
        .context("cannot create the tray's helper window")?;
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        wake_window,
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
    .context("cannot create the tray's helper window")?
    .check()
    .context("cannot create the tray's helper window")?;
    // A new tray manager announces itself with a client message to the root window.
    conn.change_window_attributes(
        root,
        &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
    )
    .context("cannot watch for a tray manager")?
    .check()
    .context("cannot watch for a tray manager")?;

    // The waker is in place before `start` returns, so that a change right after it, such
    // as `--active`, reaches the icon. The guard moves into the thread and removes the
    // waker when the thread ends, which releases the waker's hold on the connection.
    let waker_conn = Arc::clone(&conn);
    state.set_waker(move || {
        // With an empty event mask the message goes to the client that created the
        // window, which is the tray thread. Failures mean that the connection is gone.
        let message = ClientMessageEvent::new(32, wake_window, atoms.wake, [0u32; 5]);
        if let Ok(cookie) = waker_conn.send_event(false, wake_window, EventMask::NO_EVENT, message)
        {
            cookie.ignore_error();
        }
        let _ = waker_conn.flush();
    });
    let guard = ClearWaker(Arc::clone(&state));
    let on_failure = Arc::clone(&state);

    let spawned = thread::Builder::new().name("tray".into()).spawn(move || {
        let _guard = guard;
        Tray {
            conn: &conn,
            events: &events,
            state: &state,
            atoms,
            screen,
            root,
            dock: None,
            style: None,
            menu: None,
        }
        .run();
    });
    if let Err(e) = spawned {
        // Whether the closure, and with it the guard, is dropped on this path is up to
        // the standard library. No waker may stay behind either way.
        on_failure.set_waker(|| {});
        return Err(e).context("cannot start the tray thread");
    }
    Ok(())
}

/// Removes the waker of a `TrayState` when dropped. `set_active` holds the waker's lock
/// while the waker runs, and the waker never touches the state, so the replacement waits
/// for a running waker at most and cannot deadlock.
struct ClearWaker(Arc<TrayState>);

impl Drop for ClearWaker {
    fn drop(&mut self) {
        self.0.set_waker(|| {});
    }
}

/// The tray thread ends: the connection is gone, or nobody listens for events any more.
struct Stop;

impl From<ConnectionError> for Stop {
    fn from(_: ConnectionError) -> Self {
        Stop
    }
}

/// The icon window in a tray, and what belongs to it.
struct Dock {
    /// The tray manager the window was offered to.
    manager: Window,
    window: Window,
    gc: Gcontext,
    /// A colour map made for the manager's visual. `None` with the root visual.
    colormap: Option<Colormap>,
    width: u16,
    height: u16,
    /// Pixel values of the two icon colours on the window's visual.
    inactive: u32,
    active: u32,
}

/// What every menu is drawn with. It lives as long as the thread.
struct MenuStyle {
    font: Font,
    /// For windows of the root depth: the font, `MENU_TEXT` on `MENU_BACKGROUND`.
    gc: Gcontext,
    background: u32,
    border: u32,
}

/// The open menu.
struct Menu {
    window: Window,
    /// The text of every entry, one byte per character.
    texts: Vec<Vec<u8>>,
    layout: tray::MenuLayout,
}

/// The texts of the entries of a menu, one byte per character, and its layout.
type Measured = (Vec<Vec<u8>>, tray::MenuLayout);

/// The state of the tray thread.
struct Tray<'a> {
    conn: &'a RustConnection,
    events: &'a Sender<Event>,
    state: &'a TrayState,
    atoms: Atoms,
    screen: usize,
    root: Window,
    dock: Option<Dock>,
    /// `None` if the font of the menu cannot be opened: then there is no menu.
    style: Option<MenuStyle>,
    /// At most one menu is open.
    menu: Option<Menu>,
}

impl Tray<'_> {
    fn run(mut self) {
        match self.menu_style() {
            Ok(style) => self.style = style,
            Err(Stop) => return,
        }
        if self.find_manager(None).is_err() {
            return;
        }
        loop {
            let Ok(event) = self.conn.wait_for_event() else {
                return;
            };
            if self.handle(event).is_err() {
                return;
            }
        }
    }

    fn handle(&mut self, event: XEvent) -> Result<(), Stop> {
        match event {
            // While the menu is open every press closes it and does nothing else. With the
            // grab they all arrive on the menu window, wherever they happen.
            XEvent::ButtonPress(_) if self.menu.is_some() => self.close_menu(),
            XEvent::Expose(expose) if self.is_menu(expose.window) && expose.count == 0 => {
                self.draw_menu()
            }
            XEvent::ClientMessage(message) if message.format == 32 => {
                if message.type_ == self.atoms.wake {
                    self.draw()
                } else if message.type_ == self.atoms.manager
                    && let Some(manager) =
                        tray::announced_manager(message.data.as_data32(), self.atoms.selection)
                {
                    self.dock_with(manager)
                } else {
                    Ok(())
                }
            }
            XEvent::Expose(expose) if self.is_icon(expose.window) && expose.count == 0 => {
                self.draw()
            }
            XEvent::ConfigureNotify(configure) if self.is_icon(configure.window) => {
                let resized = self.dock.as_mut().is_some_and(|dock| {
                    let changed = (dock.width, dock.height) != (configure.width, configure.height);
                    dock.width = configure.width;
                    dock.height = configure.height;
                    changed
                });
                if resized { self.draw() } else { Ok(()) }
            }
            XEvent::ButtonPress(press)
                if self.is_icon(press.event) && press.detail == TOGGLE_BUTTON =>
            {
                self.events.send(Event::Toggle).map_err(|_| Stop)
            }
            XEvent::ButtonPress(press)
                if self.is_icon(press.event) && press.detail == MENU_BUTTON =>
            {
                self.open_menu(&press)
            }
            // The manager let go of the window without destroying it.
            XEvent::ReparentNotify(reparent)
                if self.is_icon(reparent.window) && reparent.parent == self.root =>
            {
                let left = self.undock()?;
                self.find_manager(left)
            }
            XEvent::DestroyNotify(destroy) => {
                let gone = destroy.window;
                if self.is_icon(gone) || self.dock.as_ref().is_some_and(|d| d.manager == gone) {
                    let left = self.undock()?;
                    self.find_manager(left)
                } else {
                    Ok(())
                }
            }
            // Everything else, including errors of requests on windows that are gone.
            _ => Ok(()),
        }
    }

    fn is_icon(&self, window: Window) -> bool {
        self.dock.as_ref().is_some_and(|dock| dock.window == window)
    }

    fn is_menu(&self, window: Window) -> bool {
        self.menu.as_ref().is_some_and(|menu| menu.window == window)
    }

    /// Opens the font of the menu and makes what draws with it. `None`, after one warning
    /// on standard error, if the X server has no such font.
    fn menu_style(&self) -> Result<Option<MenuStyle>, Stop> {
        let conn = self.conn;
        let colors = conn.setup().roots[self.screen].default_colormap;
        let font = conn.generate_id().map_err(stop)?;
        match conn.open_font(font, tray::MENU_FONT.as_bytes())?.check() {
            Ok(()) => {}
            Err(ReplyError::X11Error(_)) => {
                eprintln!("{}", tray::menu_warning());
                return Ok(None);
            }
            Err(ReplyError::ConnectionError(_)) => return Err(Stop),
        }
        let background = self.pixel(colors, tray::MENU_BACKGROUND)?;
        let text = self.pixel(colors, tray::MENU_TEXT)?;
        let border = self.pixel(colors, tray::MENU_BORDER)?;
        let gc = conn.generate_id().map_err(stop)?;
        conn.create_gc(
            gc,
            self.root,
            &CreateGCAux::new()
                .font(font)
                .foreground(text)
                .background(background)
                .graphics_exposures(0),
        )?
        .ignore_error();
        Ok(Some(MenuStyle {
            font,
            gc,
            background,
            border,
        }))
    }

    /// The text of every entry and the layout of the menu, from the text widths that the
    /// server reports. `None` if the server cannot measure the text.
    fn measure_menu(&self, font: Font) -> Result<Option<Measured>, Stop> {
        let texts: Vec<Vec<u8>> = tray::menu(tray::MENU_VERSION)
            .iter()
            .map(|entry| latin1(entry.text()))
            .collect();
        let mut metrics = tray::MenuFont {
            ascent: 0,
            descent: 0,
        };
        let mut widths = Vec::with_capacity(texts.len());
        for text in &texts {
            let chars: Vec<Char2b> = text
                .iter()
                .map(|&byte| Char2b {
                    byte1: 0,
                    byte2: byte,
                })
                .collect();
            let extents = match self.conn.query_text_extents(font, &chars)?.reply() {
                Ok(extents) => extents,
                Err(ReplyError::X11Error(_)) => return Ok(None),
                Err(ReplyError::ConnectionError(_)) => return Err(Stop),
            };
            let positive = |value: i16| u16::try_from(value).unwrap_or(0);
            metrics.ascent = metrics.ascent.max(positive(extents.font_ascent));
            metrics.descent = metrics.descent.max(positive(extents.font_descent));
            widths.push(u16::try_from(extents.overall_width.max(0)).unwrap_or(u16::MAX));
        }
        Ok(Some((texts, tray::menu_layout(&widths, metrics))))
    }

    /// Opens the menu at the pointer of `press`, unless there is no font for it. If the
    /// pointer cannot be grabbed the menu is destroyed again: no click could close it.
    fn open_menu(&mut self, press: &ButtonPressEvent) -> Result<(), Stop> {
        let Some(style) = &self.style else {
            return Ok(());
        };
        let Some((texts, layout)) = self.measure_menu(style.font)? else {
            return Ok(());
        };
        if layout.width == 0 || layout.height == 0 {
            return Ok(());
        }
        let conn = self.conn;
        let screen = &conn.setup().roots[self.screen];
        let outer = (
            layout.width.saturating_add(2 * MENU_BORDER_WIDTH),
            layout.height.saturating_add(2 * MENU_BORDER_WIDTH),
        );
        let (x, y) = tray::menu_position(
            (press.root_x, press.root_y),
            outer,
            (screen.width_in_pixels, screen.height_in_pixels),
        );

        // Opaque and a top-level window of its own: the root visual and the default
        // colour map, in which the colours of the style are allocated.
        let window = conn.generate_id().map_err(stop)?;
        conn.create_window(
            screen.root_depth,
            window,
            self.root,
            x,
            y,
            layout.width,
            layout.height,
            MENU_BORDER_WIDTH,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixel(style.background)
                .border_pixel(style.border)
                .event_mask(EventMask::EXPOSURE),
        )?
        .ignore_error();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            NAME,
        )?
        .ignore_error();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            self.atoms.net_wm_name,
            self.atoms.utf8_string,
            NAME,
        )?
        .ignore_error();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            CLASS,
        )?
        .ignore_error();
        conn.change_property32(
            PropMode::REPLACE,
            window,
            self.atoms.net_wm_window_type,
            AtomEnum::ATOM,
            &[self.atoms.popup_menu],
        )?
        .ignore_error();
        conn.map_window(window)?.ignore_error();
        conn.configure_window(
            window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        )?
        .ignore_error();
        // Button presses only: the thread learns that a button was pressed and where,
        // never a key. Without the grab no click outside the menu would reach it.
        let grabbed = match conn
            .grab_pointer(
                false,
                window,
                EventMask::BUTTON_PRESS,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
                x11rb::NONE,
                x11rb::NONE,
                press.time,
            )?
            .reply()
        {
            Ok(reply) => reply.status == GrabStatus::SUCCESS,
            Err(ReplyError::X11Error(_)) => false,
            Err(ReplyError::ConnectionError(_)) => return Err(Stop),
        };
        if !grabbed {
            conn.destroy_window(window)?.ignore_error();
            conn.flush()?;
            return Ok(());
        }
        conn.flush()?;
        self.menu = Some(Menu {
            window,
            texts,
            layout,
        });
        Ok(())
    }

    /// Closes the menu, if one is open: releases the grab and destroys the window.
    fn close_menu(&mut self) -> Result<(), Stop> {
        let Some(menu) = self.menu.take() else {
            return Ok(());
        };
        let conn = self.conn;
        conn.ungrab_pointer(x11rb::CURRENT_TIME)?.ignore_error();
        conn.destroy_window(menu.window)?.ignore_error();
        conn.flush()?;
        Ok(())
    }

    /// Draws the text of every entry of the open menu.
    fn draw_menu(&self) -> Result<(), Stop> {
        let (Some(menu), Some(style)) = (&self.menu, &self.style) else {
            return Ok(());
        };
        let conn = self.conn;
        for (text, &baseline) in menu.texts.iter().zip(&menu.layout.baselines) {
            conn.image_text8(menu.window, style.gc, menu.layout.text_x, baseline, text)?
                .ignore_error();
        }
        conn.flush()?;
        Ok(())
    }

    /// Docks with the owner of the tray selection, if there is one. `left` is a manager
    /// that just let go of the icon: it is not asked again until it announces itself.
    fn find_manager(&mut self, left: Option<Window>) -> Result<(), Stop> {
        let owner = match self.conn.get_selection_owner(self.atoms.selection)?.reply() {
            Ok(reply) => reply.owner,
            Err(ReplyError::X11Error(_)) => x11rb::NONE,
            Err(ReplyError::ConnectionError(_)) => return Err(Stop),
        };
        if owner == x11rb::NONE || Some(owner) == left {
            return Ok(());
        }
        self.dock_with(owner)
    }

    /// Creates the icon window for `manager` and asks to be embedded. Does nothing if the
    /// icon is already offered to that manager.
    fn dock_with(&mut self, manager: Window) -> Result<(), Stop> {
        if self.dock.as_ref().is_some_and(|d| d.manager == manager) {
            return Ok(());
        }
        self.undock()?;

        let conn = self.conn;
        let screen = &conn.setup().roots[self.screen];
        let (depth, visual) = self.visual_of(manager, screen)?;
        let alpha = tray::alpha_bits(depth, visual.red_mask, visual.green_mask, visual.blue_mask);
        let colormap = if visual.visual_id == screen.root_visual {
            None
        } else {
            let id = conn.generate_id().map_err(stop)?;
            conn.create_colormap(ColormapAlloc::NONE, id, self.root, visual.visual_id)?
                .ignore_error();
            Some(id)
        };
        let colors = colormap.unwrap_or(screen.default_colormap);

        // Override-redirect, so that no window manager takes the window while it is not
        // embedded. A colour map and a border pixel are required with a visual other than
        // the parent's.
        let attributes = CreateWindowAux::new()
            .override_redirect(1)
            .border_pixel(0)
            .colormap(colors)
            .event_mask(
                EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::STRUCTURE_NOTIFY,
            );
        // `ParentRelative` shows the bar behind the icon, but needs the depth of the
        // parent. A 32-bit visual gets a transparent background instead.
        let attributes = if depth == screen.root_depth && depth != 32 {
            attributes.background_pixmap(u32::from(BackPixmap::PARENT_RELATIVE))
        } else {
            attributes.background_pixel(0)
        };
        let window = conn.generate_id().map_err(stop)?;
        conn.create_window(
            depth,
            window,
            self.root,
            0,
            0,
            INITIAL_SIDE,
            INITIAL_SIDE,
            0,
            WindowClass::INPUT_OUTPUT,
            visual.visual_id,
            &attributes,
        )?
        .ignore_error();
        conn.change_property32(
            PropMode::REPLACE,
            window,
            self.atoms.xembed_info,
            self.atoms.xembed_info,
            &tray::XEMBED_INFO,
        )?
        .ignore_error();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            NAME,
        )?
        .ignore_error();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            self.atoms.net_wm_name,
            self.atoms.utf8_string,
            NAME,
        )?
        .ignore_error();
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            CLASS,
        )?
        .ignore_error();
        let gc = conn.generate_id().map_err(stop)?;
        conn.create_gc(gc, window, &CreateGCAux::new().graphics_exposures(0))?
            .ignore_error();
        let inactive = self.pixel(colors, tray::INACTIVE)? | alpha;
        let active = self.pixel(colors, tray::ACTIVE)? | alpha;

        // To learn when the manager goes away.
        conn.change_window_attributes(
            manager,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
        )?
        .ignore_error();
        let request =
            ClientMessageEvent::new(32, manager, self.atoms.opcode, tray::dock_request(window));
        conn.send_event(false, manager, EventMask::NO_EVENT, request)?
            .ignore_error();
        conn.flush()?;

        self.dock = Some(Dock {
            manager,
            window,
            gc,
            colormap,
            width: INITIAL_SIDE,
            height: INITIAL_SIDE,
            inactive,
            active,
        });
        Ok(())
    }

    /// The depth and visual for an icon in the tray of `manager`: what the manager names
    /// in `_NET_SYSTEM_TRAY_VISUAL`, or else the root visual.
    fn visual_of<'s>(
        &self,
        manager: Window,
        screen: &'s Screen,
    ) -> Result<(u8, &'s Visualtype), Stop> {
        let wanted = match self
            .conn
            .get_property(false, manager, self.atoms.visual, AtomEnum::VISUALID, 0, 1)?
            .reply()
        {
            Ok(reply) => reply.value32().and_then(|mut values| values.next()),
            Err(ReplyError::X11Error(_)) => None,
            Err(ReplyError::ConnectionError(_)) => return Err(Stop),
        };
        wanted
            .and_then(|id| find_visual(screen, id))
            .or_else(|| find_visual(screen, screen.root_visual))
            // A screen always lists its root visual.
            .ok_or(Stop)
    }

    /// The pixel value of `color` in `colormap`, without opacity bits. All bits set, which
    /// is white on common visuals, if the colour cannot be allocated.
    fn pixel(&self, colormap: Colormap, color: Rgb) -> Result<u32, Stop> {
        let (red, green, blue) = color.channels16();
        match self.conn.alloc_color(colormap, red, green, blue)?.reply() {
            Ok(reply) => Ok(reply.pixel),
            Err(ReplyError::X11Error(_)) => Ok(u32::MAX),
            Err(ReplyError::ConnectionError(_)) => Err(Stop),
        }
    }

    /// Destroys the icon window and what belongs to it. Returns the manager it was
    /// offered to.
    fn undock(&mut self) -> Result<Option<Window>, Stop> {
        // The menu belongs to the icon.
        self.close_menu()?;
        let Some(dock) = self.dock.take() else {
            return Ok(None);
        };
        let conn = self.conn;
        // The window and the manager may be gone already; those errors mean nothing.
        conn.destroy_window(dock.window)?.ignore_error();
        conn.free_gc(dock.gc)?.ignore_error();
        if let Some(colormap) = dock.colormap {
            conn.free_colormap(colormap)?.ignore_error();
        }
        conn.change_window_attributes(
            dock.manager,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
        )?
        .ignore_error();
        conn.flush()?;
        Ok(Some(dock.manager))
    }

    /// Draws the icon for the current state and window size.
    fn draw(&self) -> Result<(), Stop> {
        let Some(dock) = &self.dock else {
            return Ok(());
        };
        let active = self.state.is_active();
        let icon = tray::icon(dock.width, dock.height, active);
        let bars: Vec<Rectangle> = icon
            .bars
            .iter()
            .map(|bar| Rectangle {
                x: bar.x,
                y: bar.y,
                width: bar.width,
                height: bar.height,
            })
            .collect();
        let conn = self.conn;
        // Width and height 0 mean the whole window.
        conn.clear_area(false, dock.window, 0, 0, 0, 0)?
            .ignore_error();
        if !bars.is_empty() {
            let pixel = if active { dock.active } else { dock.inactive };
            conn.change_gc(dock.gc, &ChangeGCAux::new().foreground(pixel))?
                .ignore_error();
            conn.poly_fill_rectangle(dock.window, dock.gc, &bars)?
                .ignore_error();
        }
        conn.flush()?;
        Ok(())
    }
}

/// The text of a menu entry for the core font requests, which take one byte per character
/// (Latin-1) and at most 255 of them. Other characters become `?`.
fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .take(255)
        .collect()
}

/// For `generate_id`, which fails when the connection is gone or has no ids left.
fn stop(_: ReplyOrIdError) -> Stop {
    Stop
}

/// The visual `id` of `screen` with its depth.
fn find_visual(screen: &Screen, id: Visualid) -> Option<(u8, &Visualtype)> {
    screen.allowed_depths.iter().find_map(|depth| {
        depth
            .visuals
            .iter()
            .find(|visual| visual.visual_id == id)
            .map(|visual| (depth.depth, visual))
    })
}
