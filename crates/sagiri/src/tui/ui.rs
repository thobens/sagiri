//! Pure rendering. Only the visible lines are turned into widgets.

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};
use sagiri_core::rule::Kind;
use unicode_width::UnicodeWidthChar;

use super::app::{App, Entry, Focus, Mark};

/// Terminals at least this wide get the panes side by side.
const SIDE_BY_SIDE_MIN_WIDTH: u16 = 100;
const EMPTY_HINT: &str = "Paste text here (terminal paste or Ctrl+V)";
/// Key hints for the status line, longest first. The first one that fits is shown.
const KEY_HINTS: [&str; 4] = [
    "y copy  p paste  x clear  Tab focus  Space toggle  t kind  a all  q quit",
    "y copy  Tab focus  Space toggle  t kind  a all  q quit",
    "Tab focus  Space toggle  y copy  q quit",
    "y copy  q quit",
];
const TAB_WIDTH: usize = 4;

/// Code points that are shown as `·`, as sorted, disjoint, inclusive ranges. The union of
/// these Unicode 16.0 sets (UCD files `DerivedCoreProperties.txt` and `UnicodeData.txt`):
///
/// - `Default_Ignorable_Code_Point`: invisible, hidden by the terminal or by `ratatui`
///   (zero-width marks, bidi controls, variation selectors, fillers, tags);
/// - `General_Category=Cf` (format): changes how the text around it is shown (the
///   prepended concatenation marks such as U+070F, the hieroglyph format controls);
/// - `General_Category=Zl` and `Zp`: U+2028 LINE SEPARATOR and U+2029 PARAGRAPH SEPARATOR;
/// - `Canonical_Combining_Class=1` (overlay): draws over the previous character, so
///   that `=` with U+0338 looks like `≠`;
/// - two characters that look like blank space or nothing: U+2800 BRAILLE PATTERN BLANK
///   and U+FFFC OBJECT REPLACEMENT CHARACTER.
///
/// Control characters (`General_Category=Cc`) are covered by `char::is_control`.
///
/// Whole properties are taken on purpose, so some characters that fonts do draw are shown
/// as `·` too: the Arabic number signs U+0600..U+0605, U+06DD and U+08E2, the Kaithi
/// number sign U+110BD, the Bassa Vah tones U+16AF0..U+16AF4 and the Vedic signs U+1CD4
/// and U+1CE2..U+1CE8.
const UNSAFE_RANGES: &[(char, char)] = &[
    ('\u{ad}', '\u{ad}'),       // DI, Cf
    ('\u{334}', '\u{338}'),     // ccc=1
    ('\u{34f}', '\u{34f}'),     // DI
    ('\u{600}', '\u{605}'),     // Cf
    ('\u{61c}', '\u{61c}'),     // DI, Cf
    ('\u{6dd}', '\u{6dd}'),     // Cf
    ('\u{70f}', '\u{70f}'),     // Cf
    ('\u{890}', '\u{891}'),     // Cf
    ('\u{8e2}', '\u{8e2}'),     // Cf
    ('\u{115f}', '\u{1160}'),   // DI
    ('\u{17b4}', '\u{17b5}'),   // DI
    ('\u{180b}', '\u{180f}'),   // DI, Cf
    ('\u{1cd4}', '\u{1cd4}'),   // ccc=1
    ('\u{1ce2}', '\u{1ce8}'),   // ccc=1
    ('\u{200b}', '\u{200f}'),   // DI, Cf
    ('\u{2028}', '\u{202e}'),   // Zl, Zp, DI, Cf
    ('\u{2060}', '\u{206f}'),   // DI, Cf
    ('\u{20d2}', '\u{20d3}'),   // ccc=1
    ('\u{20d8}', '\u{20da}'),   // ccc=1
    ('\u{20e5}', '\u{20e6}'),   // ccc=1
    ('\u{20ea}', '\u{20eb}'),   // ccc=1
    ('\u{2800}', '\u{2800}'),   // blank
    ('\u{3164}', '\u{3164}'),   // DI
    ('\u{fe00}', '\u{fe0f}'),   // DI
    ('\u{feff}', '\u{feff}'),   // DI, Cf
    ('\u{ffa0}', '\u{ffa0}'),   // DI
    ('\u{fff0}', '\u{fffc}'),   // DI, Cf, blank
    ('\u{10a39}', '\u{10a39}'), // ccc=1
    ('\u{110bd}', '\u{110bd}'), // Cf
    ('\u{110cd}', '\u{110cd}'), // Cf
    ('\u{13430}', '\u{1343f}'), // Cf
    ('\u{16af0}', '\u{16af4}'), // ccc=1
    ('\u{1bc9e}', '\u{1bc9e}'), // ccc=1
    ('\u{1bca0}', '\u{1bca3}'), // DI, Cf
    ('\u{1d167}', '\u{1d169}'), // ccc=1
    ('\u{1d173}', '\u{1d17a}'), // DI, Cf
    ('\u{e0000}', '\u{e0fff}'), // DI, Cf
];

/// Control characters, invisible characters and characters that change how the text
/// around them is shown (see `UNSAFE_RANGES`) are shown as `·`, so that they cannot act
/// on the terminal or disguise text.
fn is_unsafe(c: char) -> bool {
    if c.is_control() {
        return true;
    }
    if c < '\u{ad}' {
        return false;
    }
    UNSAFE_RANGES
        .binary_search_by(|&(lo, hi)| {
            if hi < c {
                std::cmp::Ordering::Less
            } else if lo > c {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// Columns a char takes on screen after the display rules (a tab is four spaces, any other
/// character of `is_unsafe`, see `UNSAFE_RANGES`, is one `·`).
fn char_width(c: char) -> usize {
    match c {
        '\t' => TAB_WIDTH,
        c if is_unsafe(c) => 1,
        c => c.width().unwrap_or(0),
    }
}

/// Screen width of a line after the display rules.
pub fn line_width(line: &str) -> usize {
    line.chars().map(char_width).sum()
}

/// The colour of a kind, from the 16-colour ANSI palette. One per kind, none shared.
pub fn kind_color(kind: Kind) -> Color {
    match kind {
        Kind::Term => Color::Magenta,
        Kind::Url => Color::Blue,
        Kind::Email => Color::Cyan,
        Kind::Ipv4 => Color::Green,
        Kind::Ipv6 => Color::LightGreen,
        Kind::Hostname => Color::Yellow,
        Kind::PaymentCard => Color::Red,
        Kind::Iban => Color::LightRed,
        Kind::Phone => Color::LightBlue,
        Kind::Identifier => Color::LightMagenta,
    }
}

/// Replaced findings are bold in the colour of their kind, kept ones dim and underlined.
pub fn mark_style(kind: Kind, on: bool) -> Style {
    let style = Style::new().fg(kind_color(kind));
    if on {
        style.add_modifier(Modifier::BOLD)
    } else {
        style.add_modifier(Modifier::DIM | Modifier::UNDERLINED)
    }
}

/// The visible cells of `line`: `skip` columns scrolled off to the left, `width` columns
/// available, display rules applied. `marks` (relative to the line, sorted) give the style.
/// Work is bounded by `skip + width`, not by the length of the line.
fn visible_cells(line: &str, marks: &[Mark], skip: usize, width: usize) -> Vec<(char, Style)> {
    let mut out = Vec::new();
    let mut col = 0;
    let mut used = 0;
    let mut mark = 0;
    for (byte, c) in line.char_indices() {
        if col >= skip + width {
            break;
        }
        while mark < marks.len() && marks[mark].range.end <= byte {
            mark += 1;
        }
        let style = match marks.get(mark) {
            Some(m) if m.range.start <= byte => mark_style(m.kind, m.on),
            _ => Style::new(),
        };
        let w = char_width(c);
        let start = col;
        col += w;
        if col <= skip {
            continue;
        }
        let remaining = width - used;
        if start < skip {
            // A wide char or a tab cut by the left edge: show the rest as blanks.
            let n = (col - skip).min(remaining);
            out.extend(std::iter::repeat_n((' ', style), n));
            used += n;
        } else if w > remaining {
            break;
        } else if c == '\t' {
            out.extend(std::iter::repeat_n((' ', style), TAB_WIDTH));
            used += w;
        } else if is_unsafe(c) {
            out.push(('·', style));
            used += 1;
        } else {
            out.push((c, style));
            used += w;
        }
    }
    out
}

/// The part of `line` that is visible, as plain text.
#[cfg(test)]
pub fn visible_part(line: &str, skip: usize, width: usize) -> String {
    visible_cells(line, &[], skip, width)
        .into_iter()
        .map(|(c, _)| c)
        .collect()
}

/// The visible part of `line` as styled spans.
fn visible_spans(line: &str, marks: &[Mark], skip: usize, width: usize) -> Vec<Span<'static>> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut text = String::new();
    let mut style = Style::new();
    for (c, s) in visible_cells(line, marks, skip, width) {
        if s != style && !text.is_empty() {
            spans.push(Span::styled(std::mem::take(&mut text), style));
        }
        style = s;
        text.push(c);
    }
    if !text.is_empty() {
        spans.push(Span::styled(text, style));
    }
    spans
}

/// Replaces tabs and unsafe characters so that a string can be shown outside the text
/// panes: a value in the findings panel, a message in the status line.
fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\t' => ' ',
            c if is_unsafe(c) => '·',
            c => c,
        })
        .collect()
}

/// Shortens `s` in the middle with `…` to at most `max` columns.
fn shorten_middle(s: &str, max: usize) -> String {
    if line_width(s) <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let keep = max - 1;
    let tail_cols = keep / 2;
    let head_cols = keep - tail_cols;
    let mut head = String::new();
    let mut used = 0;
    for c in s.chars() {
        let w = char_width(c);
        if used + w > head_cols {
            break;
        }
        head.push(c);
        used += w;
    }
    let mut tail: Vec<char> = Vec::new();
    used = 0;
    for c in s.chars().rev() {
        let w = char_width(c);
        if used + w > tail_cols {
            break;
        }
        tail.push(c);
        used += w;
    }
    tail.reverse();
    format!("{head}…{}", tail.into_iter().collect::<String>())
}

/// Shortens two values so that together they fit `budget` columns.
fn fit_pair(a: &str, b: &str, budget: usize) -> (String, String) {
    let (wa, wb) = (line_width(a), line_width(b));
    let (ma, mb) = if wa + wb <= budget {
        (wa, wb)
    } else if wa <= budget / 2 {
        (wa, budget - wa)
    } else if wb <= budget - budget / 2 {
        (budget - wb, wb)
    } else {
        (budget / 2, budget - budget / 2)
    };
    (shorten_middle(a, ma), shorten_middle(b, mb))
}

struct Areas {
    left: Rect,
    right: Rect,
    panel: Rect,
    status: Rect,
}

fn areas(area: Rect, entries: usize) -> Areas {
    let panel_height = if entries == 0 {
        0
    } else {
        (entries.min(usize::from(u16::MAX) - 2) as u16 + 2).min(area.height / 3)
    };
    let [panes, panel, status] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(panel_height),
        Constraint::Length(1),
    ])
    .areas(area);
    let direction = if area.width >= SIDE_BY_SIDE_MIN_WIDTH {
        Direction::Horizontal
    } else {
        Direction::Vertical
    };
    let [left, right] = Layout::default()
        .direction(direction)
        .constraints([Constraint::Fill(1), Constraint::Fill(1)])
        .areas(panes);
    Areas {
        left,
        right,
        panel,
        status,
    }
}

/// Lines that fit in a text pane on a screen of `area`, for page scrolling.
pub fn page_size(area: Rect, entries: usize) -> usize {
    let a = areas(area, entries);
    usize::from(a.left.height.min(a.right.height).saturating_sub(2))
}

/// Columns of a text pane, for scrolling to a finding.
pub fn pane_width(area: Rect, entries: usize) -> usize {
    let a = areas(area, entries);
    usize::from(a.left.width.min(a.right.width).saturating_sub(2))
}

pub fn draw(app: &App, frame: &mut Frame) {
    let a = areas(frame.area(), app.entries().len());
    let text_focus = app.focus() == Focus::Text;
    draw_pane(app, frame, a.left, "Original", text_focus, |i| {
        (app.original_line(i), app.original_marks(i))
    });
    draw_pane(app, frame, a.right, "Obfuscated", text_focus, |i| {
        (app.output_line(i), app.output_marks(i))
    });
    draw_panel(app, frame, a.panel);
    draw_status(app, frame, a.status);
}

fn focus_block(title: &str, focused: bool) -> Block<'_> {
    let block = Block::bordered().title(title);
    if focused {
        block
            .border_type(BorderType::Thick)
            .border_style(Style::new().add_modifier(Modifier::BOLD))
    } else {
        block
    }
}

fn draw_pane<'a>(
    app: &'a App,
    frame: &mut Frame,
    area: Rect,
    title: &str,
    focused: bool,
    line: impl Fn(usize) -> (&'a str, Vec<Mark>),
) {
    let block = focus_block(title, focused);
    let inner = block.inner(area);
    let content: Vec<Line> = if app.is_empty() {
        vec![Line::styled(
            EMPTY_HINT,
            Style::new().add_modifier(Modifier::DIM),
        )]
    } else {
        let first = app.v_offset();
        let last = app.line_count().min(first + usize::from(inner.height));
        (first..last)
            .map(|i| {
                let (text, marks) = line(i);
                Line::from(visible_spans(
                    text,
                    &marks,
                    app.h_offset(),
                    usize::from(inner.width),
                ))
            })
            .collect()
    };
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(content), inner);
}

fn draw_panel(app: &App, frame: &mut Frame, area: Rect) {
    if area.height == 0 {
        return;
    }
    let focused = app.focus() == Focus::Findings;
    let block = focus_block("Findings", focused);
    let inner = block.inner(area);
    let rows = usize::from(inner.height);
    let offset = (app.selected() + 1).saturating_sub(rows);
    let lines: Vec<Line> = app
        .entries()
        .iter()
        .enumerate()
        .skip(offset)
        .take(rows)
        .map(|(i, e)| entry_line(e, usize::from(inner.width), focused && i == app.selected()))
        .collect();
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(lines), inner);
}

/// `[x] IPv4       198.51.100.7 → 37.128.80.39   ×3` (test key, `sagiri/v2`), shortened to
/// `width` columns.
fn entry_line(e: &Entry, width: usize, selected: bool) -> Line<'static> {
    let count = format!("  ×{}", e.count);
    let label = format!("{:<8} ", e.kind.label());
    let fixed = 4 + line_width(&label) + line_width(&count);
    let budget = width.saturating_sub(fixed);
    let mut spans = vec![
        Span::raw(if e.on { "[x] " } else { "[ ] " }),
        Span::styled(label, Style::new().fg(kind_color(e.kind))),
    ];
    if budget > 3 {
        let (o, r) = fit_pair(
            &sanitize(&e.original),
            &sanitize(&e.replacement),
            budget - 3,
        );
        spans.push(Span::raw(format!("{o} → {r}")));
        spans.push(Span::raw(count));
    }
    let line = Line::from(spans);
    if selected {
        line.style(Style::new().add_modifier(Modifier::REVERSED))
    } else {
        line
    }
}

fn draw_status(app: &App, frame: &mut Frame, area: Rect) {
    // A message can quote an error from the clipboard or the system, so it is sanitized
    // like the text.
    let left_text = match app.message() {
        Some(m) => sanitize(m),
        None => {
            let (replaced, kept) = app.status_counts();
            let l = app.line_count();
            format!(
                "{replaced} replaced · {kept} kept, {l} {}",
                if l == 1 { "line" } else { "lines" }
            )
        }
    };
    // The longest hint set that fits next to the message (the hints are ASCII, so chars
    // equal columns).
    let room = usize::from(area.width).saturating_sub(line_width(&left_text) + 2);
    match KEY_HINTS.iter().find(|h| h.chars().count() <= room) {
        Some(hints) => {
            let [left, right] = Layout::horizontal([
                Constraint::Fill(1),
                Constraint::Length(hints.chars().count() as u16),
            ])
            .areas(area);
            frame.render_widget(Paragraph::new(left_text), left);
            frame.render_widget(Paragraph::new(*hints), right);
        }
        None => frame.render_widget(Paragraph::new(left_text), area),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::tests::app;
    use crate::tui::app::{Action, App};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::style::Color;
    use sagiri_core::rule::Kind;

    fn render(app: &App, w: u16, h: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| draw(app, f)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn row(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
    }

    fn rows(buf: &Buffer) -> Vec<String> {
        (0..buf.area.height).map(|y| row(buf, y)).collect()
    }

    fn find(buf: &Buffer, needle: &str) -> Option<(u16, u16)> {
        rows(buf)
            .iter()
            .enumerate()
            .find_map(|(y, r)| r.find(needle).map(|x| (x as u16, y as u16)))
    }

    fn pasted(text: &str) -> App {
        let (mut app, _) = app();
        app.update(Action::Paste(text.to_string()));
        app
    }

    #[test]
    fn layout_depends_on_width() {
        let (app, _) = app();
        let wide = render(&app, 120, 30);
        let (ox, oy) = find(&wide, "Original").unwrap();
        let (bx, by) = find(&wide, "Obfuscated").unwrap();
        assert_eq!(oy, by);
        assert!(bx > ox);

        let narrow = render(&app, 80, 30);
        let (ox, oy) = find(&narrow, "Original").unwrap();
        let (bx, by) = find(&narrow, "Obfuscated").unwrap();
        assert_eq!(ox, bx);
        assert!(by > oy);

        let edge = render(&app, 100, 30);
        assert_eq!(
            find(&edge, "Original").unwrap().1,
            find(&edge, "Obfuscated").unwrap().1
        );
        let below = render(&app, 99, 30);
        assert_ne!(
            find(&below, "Original").unwrap().1,
            find(&below, "Obfuscated").unwrap().1
        );
    }

    #[test]
    fn empty_state_shows_hint() {
        let (app, _) = app();
        let buf = render(&app, 120, 30);
        assert!(find(&buf, "Paste text here (terminal paste or Ctrl+V)").is_some());
    }

    #[test]
    fn paste_is_shown_in_both_panes_with_status() {
        let app = pasted("server 198.51.100.7 is down");
        let replacement = app.output().to_string();
        assert_ne!(replacement, app.original());
        let buf = render(&app, 120, 30);
        let (ox, _) = find(&buf, "server 198.51.100.7 is down").unwrap();
        let (bx, by) = find(&buf, &replacement).unwrap();
        assert!(ox < 60 && bx >= 60);
        assert_eq!(by, 1);
        assert!(find(&buf, "1 replaced · 0 kept, 1 line").is_some());
        assert!(find(&buf, "Paste text here").is_none());
    }

    #[test]
    fn status_line_shows_message() {
        let mut app = pasted("a 198.51.100.7");
        app.update(Action::Copy);
        // The real clipboard is never touched: the fake in `app()` takes the text.
        let buf = render(&app, 120, 30);
        assert!(find(&buf, "Copied ").is_some());
    }

    #[test]
    fn control_characters_are_not_rendered() {
        let app = pasted("\x1b[31mred\x1b[0m\tend");
        for w in [120, 80] {
            let buf = render(&app, w, 30);
            for y in 0..buf.area.height {
                let r = row(&buf, y);
                assert!(!r.contains('\x1b'), "{r:?}");
                assert!(!r.contains('\t'), "{r:?}");
            }
            assert!(find(&buf, "·[31mred·[0m    end").is_some());
        }
        // The text itself is untouched.
        assert!(app.original().contains('\x1b'));
    }

    #[test]
    fn wide_characters_do_not_shift_columns() {
        let app = pasted("日本語X");
        let buf = render(&app, 120, 30);
        // Left pane content starts at column 1 (inside the border); X follows 6 columns.
        let x = (0..60u16).find(|&x| buf[(x, 1)].symbol() == "X").unwrap();
        assert_eq!(x, 1 + 6);
        let x = (60..120u16).find(|&x| buf[(x, 1)].symbol() == "X").unwrap();
        assert_eq!(x, 60 + 1 + 6);
    }

    #[test]
    fn format_characters_are_not_rendered() {
        let app = pasted("a\u{202e}b\u{200b}c\u{61c}d\u{180e}\u{34f}\u{3164}\u{e0041}");
        let buf = render(&app, 120, 30);
        assert!(find(&buf, "a·b·c·d····").is_some());
        assert!(!rows(&buf).iter().any(|r| r.contains('\u{202e}')));
    }

    #[test]
    fn status_line_is_sanitized() {
        let (mut app, clip) = app();
        clip.fail_get_with("bad\x1b[31m\x07\u{202e}end");
        app.update(Action::PasteClipboard);
        let buf = render(&app, 120, 30);
        let status = row(&buf, 29);
        assert!(
            status.contains("Cannot read the clipboard: bad·[31m··end"),
            "{status:?}"
        );
    }

    /// Invisible characters, characters that change the layout and characters that look
    /// like nothing (finding 19 of the security review at `5feb6b7`).
    const INVISIBLE: [char; 13] = [
        '\u{2028}',
        '\u{2029}',
        '\u{fe0f}',
        '\u{e0100}',
        '\u{17b4}',
        '\u{180b}',
        '\u{338}',
        '\u{2800}',
        '\u{fffc}',
        '\u{70f}',
        '\u{ffa0}',
        '\u{1d173}',
        '\u{2065}',
    ];

    #[test]
    fn invisible_characters_are_shown() {
        for c in INVISIBLE {
            assert!(is_unsafe(c), "U+{:04X}", u32::from(c));
            let app = pasted(&format!("a{c}b"));
            let buf = render(&app, 120, 30);
            assert!(
                find(&buf, "a·b").is_some(),
                "U+{:04X}: {:?}",
                u32::from(c),
                row(&buf, 1)
            );
            assert!(!rows(&buf).iter().any(|r| r.contains(c)));
        }
        // The neighbours of the ranges are drawn as they are.
        for c in [
            '\u{ac}', '\u{333}', '\u{339}', '\u{27ff}', '\u{2801}', '\u{fffd}', 'é',
        ] {
            assert!(!is_unsafe(c), "U+{:04X}", u32::from(c));
        }
    }

    #[test]
    fn unsafe_ranges_are_sorted_and_disjoint() {
        for (lo, hi) in UNSAFE_RANGES {
            assert!(lo <= hi, "{lo:?}..={hi:?}");
        }
        for w in UNSAFE_RANGES.windows(2) {
            assert!(w[0].1 < w[1].0, "{:?} {:?}", w[0], w[1]);
        }
        for &(lo, hi) in UNSAFE_RANGES {
            assert!(is_unsafe(lo) && is_unsafe(hi));
        }
    }

    #[test]
    fn visible_part_scrolls_and_crops() {
        assert_eq!(visible_part("abcdef", 2, 3), "cde");
        assert_eq!(visible_part("abcdef", 0, 100), "abcdef");
        assert_eq!(visible_part("日本語", 1, 10), " 本語");
        assert_eq!(visible_part("日本語", 0, 3), "日");
        assert_eq!(visible_part("a\tb", 2, 10), "   b");
        assert_eq!(visible_part("abc", 10, 5), "");
    }

    #[test]
    fn scrolling_shows_same_lines_in_both_panes() {
        let mut app = pasted("one 198.51.100.7\ntwo 198.51.100.8\nthree 198.51.100.9");
        app.update(Action::ScrollDown);
        app.update(Action::ScrollDown);
        let buf = render(&app, 120, 30);
        assert!(find(&buf, "three 198.51.100.9").is_some());
        assert!(find(&buf, "one ").is_none());
        assert!(find(&buf, "two ").is_none());
    }

    #[test]
    fn large_paste_draws_only_visible_lines() {
        let line = "host 198.51.100.7 says hello to the world and more text\n";
        let text = line.repeat(1_048_576 / line.len());
        let mut app = pasted(&text);
        for _ in 0..5 {
            app.update(Action::PageDown);
        }
        let start = std::time::Instant::now();
        let buf = render(&app, 120, 40);
        assert!(find(&buf, "says hello").is_some());
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
    }

    fn style_at(buf: &Buffer, x: u16, y: u16) -> Style {
        buf[(x, y)].style()
    }

    /// Position of `needle` in the buffer, searching from column `min_x`.
    fn find_from(buf: &Buffer, needle: &str, min_x: u16) -> Option<(u16, u16)> {
        rows(buf).iter().enumerate().find_map(|(y, r)| {
            let chars: Vec<char> = r.chars().collect();
            let hay: String = chars[usize::from(min_x)..].iter().collect();
            hay.find(needle)
                .map(|b| (min_x + hay[..b].chars().count() as u16, y as u16))
        })
    }

    fn assert_cells(buf: &Buffer, (x, y): (u16, u16), len: usize, f: impl Fn(Style) -> bool) {
        for i in 0..len as u16 {
            assert!(f(style_at(buf, x + i, y)), "cell {} of {len}", i);
        }
    }

    fn focus_findings(app: &mut App) {
        app.update(Action::FocusNext);
    }

    #[test]
    fn findings_are_highlighted_in_both_panes() {
        let app = pasted("server 198.51.100.7 is down");
        let replacement = app.entries()[0].replacement.clone();
        let buf = render(&app, 120, 30);
        let pos = find_from(&buf, "198.51.100.7", 0).unwrap();
        let on = |s: Style| {
            s.fg == Some(kind_color(Kind::Ipv4)) && s.add_modifier.contains(Modifier::BOLD)
        };
        assert_cells(&buf, pos, "198.51.100.7".len(), on);
        let pos = find_from(&buf, &replacement, 60).unwrap();
        assert_cells(&buf, pos, replacement.len(), on);
        // Text around the finding is plain.
        let (x, y) = find_from(&buf, "server", 0).unwrap();
        assert_eq!(
            style_at(&buf, x, y).fg.unwrap_or(Color::Reset),
            Color::Reset
        );
        assert!(!style_at(&buf, x, y).add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn switched_off_findings_are_dim_and_underlined() {
        let mut app = pasted("server 198.51.100.7 is down");
        focus_findings(&mut app);
        app.update(Action::ToggleEntry);
        let buf = render(&app, 120, 30);
        let off = |s: Style| {
            s.add_modifier.contains(Modifier::DIM)
                && s.add_modifier.contains(Modifier::UNDERLINED)
                && !s.add_modifier.contains(Modifier::BOLD)
        };
        for min_x in [0, 60] {
            let pos = find_from(&buf, "198.51.100.7", min_x).unwrap();
            assert_cells(&buf, pos, "198.51.100.7".len(), off);
        }
    }

    #[test]
    fn findings_panel_shows_entries() {
        let mut app = pasted("a 198.51.100.7 b 203.0.113.9 c 198.51.100.7");
        focus_findings(&mut app);
        app.update(Action::ScrollDown);
        app.update(Action::ToggleEntry);
        let e = app.entries().to_vec();
        let buf = render(&app, 120, 30);
        assert!(find(&buf, "Findings").is_some());
        let (_, y1) = find(&buf, "[x] IPv4").unwrap();
        let (_, y2) = find(&buf, "[ ] IPv4").unwrap();
        assert_eq!(y2, y1 + 1);
        let r1 = row(&buf, y1);
        assert!(
            r1.contains(&format!("198.51.100.7 → {}", e[0].replacement)),
            "{r1}"
        );
        assert!(r1.contains("×2"), "{r1}");
        let r2 = row(&buf, y2);
        assert!(r2.contains(&format!("203.0.113.9 → {}", e[1].replacement)));
        assert!(r2.contains("×1"));
        let (x, _) = find(&buf, "IPv4").unwrap();
        assert_eq!(style_at(&buf, x, y1).fg, Some(kind_color(Kind::Ipv4)));
        assert!(find(&buf, "1 replaced · 1 kept").is_some());
        // Panel height: two entries and the border, below the panes.
        let (_, ty) = find(&buf, "Findings").unwrap();
        assert_eq!(y1, ty + 1);
        assert_eq!(find(&buf, "Obfuscated").unwrap().1, 0);
    }

    #[test]
    fn findings_panel_is_absent_without_findings() {
        let app = pasted("nothing to see");
        let buf = render(&app, 120, 30);
        assert!(find(&buf, "Findings").is_none());
        let (_, empty) = (0, render(&crate::tui::app::tests::app().0, 120, 30));
        assert!(find(&empty, "Findings").is_none());
    }

    #[test]
    fn findings_panel_height_is_at_most_a_third() {
        let text: String = (1..=20).map(|i| format!("198.51.100.{i}\n")).collect();
        let app = pasted(&text);
        let buf = render(&app, 120, 30);
        let (_, ty) = find(&buf, "Findings").unwrap();
        assert_eq!(ty, 30 - 1 - 10);
    }

    #[test]
    fn long_values_are_shortened_in_the_row() {
        let mut app = pasted("a 198.51.100.7 b");
        focus_findings(&mut app);
        let buf = render(&app, 40, 30);
        let (_, y) = find(&buf, "[x] IPv4").unwrap();
        let r: Vec<char> = row(&buf, y).chars().collect();
        assert!(r.contains(&'…'), "{r:?}");
        assert_eq!((r[0], r[39]), ('┃', '┃'));
        assert!(r.iter().collect::<String>().contains("×1"));
    }

    #[test]
    fn shorten_helpers() {
        assert_eq!(shorten_middle("abcdef", 6), "abcdef");
        assert_eq!(shorten_middle("abcdefghij", 5), "ab…ij");
        assert_eq!(shorten_middle("abcdefghij", 1), "…");
        assert_eq!(shorten_middle("abc", 0), "");
        assert!(line_width(&shorten_middle("日本語日本語", 7)) <= 7);
        let (a, b) = fit_pair("aaaaaaaaaa", "b", 6);
        assert_eq!((a.as_str(), b.as_str()), ("aa…aa", "b"));
        let (a, b) = fit_pair(&"a".repeat(20), &"b".repeat(20), 11);
        assert_eq!(line_width(&a) + line_width(&b), 11);
    }

    #[test]
    fn every_kind_has_its_own_colour() {
        let colors: std::collections::HashSet<String> = Kind::ALL
            .iter()
            .map(|k| format!("{:?}", kind_color(*k)))
            .collect();
        assert_eq!(colors.len(), Kind::ALL.len());
    }

    #[test]
    fn focused_area_has_highlighted_border() {
        let mut app = pasted("a 198.51.100.7 b");
        let text_focus = render(&app, 120, 30);
        assert_eq!(text_focus[(0, 0)].symbol(), "┏");
        let (_, ty) = find(&text_focus, "Findings").unwrap();
        assert_eq!(text_focus[(0, ty)].symbol(), "┌");
        focus_findings(&mut app);
        let panel_focus = render(&app, 120, 30);
        assert_eq!(panel_focus[(0, 0)].symbol(), "┌");
        assert_eq!(panel_focus[(0, ty)].symbol(), "┏");
    }

    #[test]
    fn findings_keys_are_hinted_at_common_widths() {
        let app = pasted("a 198.51.100.7 b");
        for w in [80, 100, 120] {
            let buf = render(&app, w, 30);
            let status = row(&buf, 29);
            assert!(status.contains("Tab focus"), "{w}: {status}");
            assert!(status.contains("Space toggle"), "{w}: {status}");
            assert!(status.contains("1 replaced · 0 kept"), "{w}: {status}");
        }
    }

    #[test]
    fn page_size_follows_layout() {
        let a = Rect::new(0, 0, 120, 30);
        assert_eq!(page_size(a, 0), 30 - 1 - 2);
        assert_eq!(page_size(a, 2), 30 - 1 - 4 - 2);
        assert_eq!(page_size(Rect::new(0, 0, 80, 30), 0), (30 - 1) / 2 - 2);
    }
}
