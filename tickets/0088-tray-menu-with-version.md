---
id: "0088"
title: Menu on the tray icon that shows the version
status: todo
depends_on: ["0039"]
---

# 0088 — Menu on the tray icon that shows the version

## Why

The tray icon answers a click with the left mouse button and nothing else. A click with
the right button, where every other tray icon opens a menu, does nothing. The icon also
gives no hint which version of Sagiri is running, which is the first question after an
update: the session process is long-running, and the one that is still running may be the
old one.

This ticket gives the icon a menu and its first entry, a line that shows the version. The
entry does nothing when it is clicked. Entries that do something are later tickets; the
menu is built so that they are additions.

## Scope

In `crates/sagiri`. No new binary, no new dependency, no new setting.

### Pure part (`src/session/tray.rs`, every platform)

- `MenuEntry`: one line of the menu. The only variant is `Info(String)`, a line that shows
  text and does nothing.
- `menu(version: &str) -> Vec<MenuEntry>`: the entries from top to bottom. The first entry
  is `Info("Sagiri <version>")`, for example `Sagiri 0.2.1`. It is the only entry.
- `MENU_VERSION: &str`: the version the menu shows, `env!("CARGO_PKG_VERSION")` of the
  crate `sagiri`. It is the version that `sagiri-session --version` prints.
- `MenuFont { ascent, descent }`: what the layout needs to know about the font.
- `menu_layout(text_widths: &[u16], font: MenuFont) -> MenuLayout`: the size of the menu
  without its border, the x position of the text and the baseline of every entry. Every
  line is as high as the font (`ascent + descent`) plus a fixed padding above and below,
  and the menu is as wide as the widest text plus a fixed padding left and right.
- `menu_position(pointer, size, screen) -> (i16, i16)`: where the top left corner of a
  menu of `size` (border included) goes on a screen of `screen` when the pointer is at
  `pointer`. Per axis: the corner is at the pointer if the menu then fits; otherwise the
  menu ends at the pointer; the result is then clamped to the screen, and is 0 if the menu
  is larger than the screen.
- Colours as `Rgb` constants: `MENU_BACKGROUND` `#262626`, `MENU_TEXT` `#e6e6e6`,
  `MENU_BORDER` `#909090`.
- `MENU_FONT: &str = "fixed"`, the core font of the menu.
- `menu_warning() -> String`: the line that is written when the font cannot be opened,
  `sagiri-session: the tray menu is not available: the X server has no font "fixed"`.

### X11 part (`src/session/x11_tray.rs`, Linux)

- **Opening.** A press of mouse button 3 on the icon opens the menu. The tray thread
  - creates an override-redirect window on the root window with the root visual, the
    background `MENU_BACKGROUND` and a border of one pixel in `MENU_BORDER`, sized by
    `menu_layout` from the text widths the server reports (`QueryTextExtents`) and placed
    by `menu_position` from the root coordinates of the press and the size of the screen;
  - sets `WM_NAME` and `_NET_WM_NAME` to `Sagiri`, `WM_CLASS` as on the icon window, and
    `_NET_WM_WINDOW_TYPE` to `_NET_WM_WINDOW_TYPE_POPUP_MENU`;
  - maps and raises the window and grabs the pointer on it, with the time of the press,
    for button presses only.
- **Drawing.** On `Expose` the thread draws every entry with `ImageText8` in the font
  `MENU_FONT`, in `MENU_TEXT` on `MENU_BACKGROUND`, at the positions of `menu_layout`.
- **Closing.** While the menu is open, every button press the thread receives closes it:
  on the menu, on the icon, or anywhere else on the screen. The thread releases the grab
  and destroys the window. A press that closes the menu does nothing else; in particular a
  press of button 1 on the icon does not toggle the session. The next press is handled as
  without a menu.
- The menu is also closed when the icon is undocked: the tray manager is gone or handed
  the icon back.
- At most one menu is open. A press of button 3 while one is open closes it, like every
  other press.
- **Failures.** If the pointer cannot be grabbed, the window is destroyed again and
  nothing is shown: a menu that no click can close must not stay on the screen. If the
  font cannot be opened, the icon works as before without a menu, and `menu_warning()` is
  written to standard error once. Neither failure ends the tray thread or the session.
- A press of button 1 without an open menu sends `Event::Toggle` as before. Button 2 does
  nothing. The thread still sends no event other than `Event::Toggle` and never reads or
  writes a selection.

### Documentation

- `README.md`, "Session mode": the sentence "The icon has no menu." is replaced. A click
  with the right mouse button opens a menu whose first line shows the version of the
  running session process; the next click anywhere closes it. `sagiri-session quit` still
  ends the session process.
- `.claude/skills/sagiri-security-review/references/guarantees.md`: the list of places
  where content never appears names the tray menu next to the tray tooltip.

## Out of scope

- Entries that do something: start, stop, quit. They are backlog.
- Keyboard control of the menu, including closing it with Escape. That needs a keyboard
  grab, which would take the keys of the whole desktop while the menu is open.
- A highlight under the pointer. No entry can be chosen yet.
- A font other than `fixed`, a font size that follows the resolution of the screen, and a
  setting for either.
- Placing the menu by monitor (RandR). The menu is kept inside the X screen.
- A tooltip, an icon state for failures, StatusNotifierItem, a tray icon on macOS.
- A change of `Event`, `Command`, the control protocol or the config file.

## Design notes

- **A window drawn with a core font.** Session mode has no toolkit, and the icon is drawn
  with core X requests already. A menu needs text, and the core protocol can draw it:
  `OpenFont`, `QueryTextExtents`, `ImageText8`. The font `fixed` is built into the X
  server, so nothing has to be installed, on a desktop or under Xvfb. The price is small
  text on a high-resolution screen; that is accepted for a line of version text and
  revisited with the entries that do something.
- **The text is one byte per character.** `ImageText8` takes Latin-1. The version is
  ASCII: it comes from the release tag through `scripts/set-version.sh`.
- **The menu shows fixed text.** Its only input is the version compiled into the binary.
  Nothing from the clipboard, the config or the key can reach it, as with `Notice`.
- **A pointer grab, no keyboard grab.** An override-redirect window gets no click outside
  itself, so without a grab the menu could only be closed by a click on it. The grab asks
  for button presses only: the process learns that a button was pressed and where, never
  a key. This is the first grab of the pointer in Sagiri; the hotkey of ticket 0023 is a
  passive key grab on another connection and keeps working while the menu is open.
- **Every press closes.** With one entry that does nothing there is no press that should
  keep the menu open. A press that closes the menu is swallowed, as in other menus, so
  that closing the menu over the icon does not switch the session by accident.
- **The root visual.** The icon window uses the visual its tray names, for transparency.
  The menu is opaque and its own top-level window, so it takes the root visual and the
  default colour map, and the existing colour allocation is reused.
- **The version of the crate, not of the workspace file.** `CARGO_PKG_VERSION` is what
  the binary was built as. The release workflow sets it from the tag before it builds.
- **Testing.** The pure part has unit tests. The X11 part is tested under Xvfb by
  `scripts/x11-test.sh` with the tray manager of ticket 0039 and `xdotool`. The test
  proves the text by drawing the expected line itself, with the same font and colours in
  a window of its own, and comparing the pixels.

## Acceptance criteria

Unit tests in `tray.rs`:

- [ ] `menu_first_entry_is_the_version`: `menu("1.2.3")` is `[Info("Sagiri 1.2.3")]`.
- [ ] `menu_version_is_the_crate_version`: `MENU_VERSION` equals
      `env!("CARGO_PKG_VERSION")`, and every text of `menu(MENU_VERSION)` is printable
      ASCII and shorter than 256 bytes.
- [ ] `menu_layout_fits_the_text`: for one and for three widths, the menu is wider than
      the widest text by the padding on both sides, as high as its lines, and every
      baseline lies inside its line with room for ascent and descent.
- [ ] `menu_layout_of_no_entries_is_empty`: no baseline and no panic.
- [ ] `menu_position_opens_at_the_pointer`: where the menu fits, the corner is the
      pointer.
- [ ] `menu_position_stays_on_the_screen`: for pointers along all four edges and in all
      four corners of a 1920x1080 screen, the menu lies inside the screen; at the right
      edge it ends at the pointer's x, at the bottom edge at the pointer's y.
- [ ] `menu_position_of_an_oversized_menu_is_the_origin`.
- [ ] `menu_warning_names_the_font`.

Tests in `crates/sagiri/tests/session_x11.rs` (ignored, run by `scripts/x11-test.sh`):

- [ ] `x11_tray_menu_opens_on_right_click`: after a click with button 3 on the embedded
      icon, the root window has exactly one mapped, override-redirect child with the
      window type `_NET_WM_WINDOW_TYPE_POPUP_MENU`, the name `Sagiri` and the `WM_CLASS`
      of the icon. Its top left corner is where `menu_position` puts it for the pointer,
      and it lies inside the screen. The session is still inactive.
- [ ] `x11_tray_menu_shows_the_version`: the size of the menu is `menu_layout` for the
      width that the server reports for `Sagiri <CARGO_PKG_VERSION>` in the font `fixed`,
      and the pixels of the menu equal those of a window in which the test draws that
      line itself. Both colours occur.
- [ ] `x11_tray_menu_closes_on_a_press_elsewhere`: a click with button 1 away from icon
      and menu destroys the menu window, and the session state is unchanged. A second
      click with button 3 on the icon opens a menu again.
- [ ] `x11_tray_menu_press_on_the_icon_closes_without_toggle`: with the menu open, a
      click with button 1 on the icon closes the menu and leaves the session inactive.
      The click after it switches the session on.
- [ ] `x11_tray_menu_right_click_closes_an_open_menu`: a second click with button 3
      leaves no menu window.
- [ ] `x11_tray_menu_closes_when_the_tray_goes`: with the menu open, the manager ends.
      The menu window is gone, and after another manager announces itself and embeds the
      new icon, a click with button 3 opens a menu.
- [ ] `x11_tray_click_toggles` is adapted: button 2 still changes nothing; button 3
      leaves the session as it is, and the menu it opens is closed before the next
      click that is meant to toggle.
- [ ] The other `x11_tray_*` tests pass unchanged.

And:

- [ ] `README.md` and `guarantees.md` read as the scope says.
- [ ] `cargo tree -p sagiri` shows no crate that `master` does not show.
- [ ] `scripts/check.sh` passes.
- [ ] `scripts/x11-test.sh` passes.

Manual check on a desktop with a tray (listed in the report as done or not possible):

- [ ] On i3 with i3bar a right click on the icon opens the menu next to the pointer and
      inside the screen, it reads `Sagiri` and the version of `sagiri-session --version`,
      and a click elsewhere closes it. A left click on the icon afterwards switches the
      session.

## Test plan

- Unit tests as named above.
- `scripts/x11-test.sh` for the Xvfb tests.
- The manual check.
