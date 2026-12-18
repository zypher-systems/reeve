//! What the mouse can reach: a map of the last frame's hot spots, made
//! while it's drawn, and read when a click or a wheel turn comes in.
//!
//! - Every key the screen shows as a key (` u  undo`, ` ⏎  yes`, ` F3 `) is
//!   a button: clicking it presses that key, so a click does exactly what
//!   the key does. These are found in the drawn frame itself, so a key a
//!   panel covers, or the right side of a hint line that gave way, isn't
//!   one.
//! - A list's rows select on a click (the screens add them as they draw).
//! - The wheel scrolls what it's over: the chat, a list (moving the pick),
//!   or a detail pane.
//! - A floating panel takes every click: what's under it can't be reached.
//! - The pager is over everything: the wheel scrolls it wherever it turns,
//!   and only its own keys take a click.
//!
//! The window has its own mouse (every row, button and pane is a DOM
//! element); this is the terminal's catch-up.

use std::cell::RefCell;

use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use reeve_app::App;
use reeve_app::controller::Wheel;
use reeve_app::key::{KeyCode, KeyEvent, KeyModifiers};

use crate::view::{Tile, View};

/// Something a click or the wheel can land on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// A board tile, or a mini tile in the strip: opens it.
    Tile(Tile),
    /// A key shown as a key: pressing it.
    Key(KeyEvent),
    /// Row `n` of the list on screen (the panel's own index for it).
    Row(usize),
    /// A tab of the screen on top (memory's layers and skills): picks it.
    Tab(usize),
    /// A scrollable pane.
    Pane(Pane),
    /// A floating panel's backdrop: takes clicks, does nothing.
    Block,
}

/// What the wheel scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// The conversation.
    Chat,
    /// A list: the wheel moves the pick.
    List,
    /// A detail pane beside a list.
    Detail,
    /// The pager, over everything.
    Pager,
}

thread_local! {
    static HITS: RefCell<Vec<(Rect, Hit)>> = const { RefCell::new(Vec::new()) };
}

/// Forget the last frame's map (the start of each frame).
pub fn clear() {
    HITS.with(|h| h.borrow_mut().clear());
}

/// Add a hot spot. A later one wins where they overlap.
pub fn add(r: Rect, hit: Hit) {
    if r.width > 0 && r.height > 0 {
        HITS.with(|h| h.borrow_mut().push((r, hit)));
    }
}

/// What's at (`column`, `row`) in the last frame drawn.
pub fn at(column: u16, row: u16) -> Option<Hit> {
    let p = Position::new(column, row);
    HITS.with(|h| {
        h.borrow()
            .iter()
            .rev()
            .find(|(r, _)| r.contains(p))
            .map(|(_, hit)| *hit)
    })
}

/// The pane under (`column`, `row`), for the wheel: rows and keys sit
/// inside panes, so this looks past them.
pub fn pane_at(column: u16, row: u16) -> Option<Hit> {
    let p = Position::new(column, row);
    HITS.with(|h| {
        h.borrow()
            .iter()
            .rev()
            .find(|(r, hit)| r.contains(p) && matches!(hit, Hit::Pane(_) | Hit::Block))
            .map(|(_, hit)| *hit)
    })
}

/// A list drawn as lines in `area`, its first `skip` lines scrolled off:
/// the area scrolls with the wheel, and each `(line, row)` in `rows` that's
/// on screen selects `row` on a click.
pub fn list(area: Rect, skip: usize, rows: &[(usize, usize)]) {
    add(area, Hit::Pane(Pane::List));
    for &(line, row) in rows {
        let Some(off) = line.checked_sub(skip) else {
            continue;
        };
        if off < usize::from(area.height) {
            add(
                Rect::new(area.x, area.y + off as u16, area.width, 1),
                Hit::Row(row),
            );
        }
    }
}

/// What the mouse did, as [`on_mouse`] takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mouse {
    /// The left button went down.
    Click,
    /// The wheel turned up (back, older).
    WheelUp,
    /// The wheel turned down.
    WheelDown,
}

/// Do what the mouse means at (`column`, `row`) of the last frame drawn.
/// Everything it does is something the keys do too, through the shared
/// controller.
pub fn on_mouse(app: &mut App, view: &mut View, m: Mouse, column: u16, row: u16) {
    // The pager takes the wheel wherever it turns; a click reaches only
    // its own keys (the map under it was covered when it was drawn).
    if let Some(p) = view.pager.as_mut() {
        match m {
            Mouse::WheelUp => p.scroll(-3),
            Mouse::WheelDown => p.scroll(3),
            Mouse::Click => {
                if let Some(Hit::Key(k)) = at(column, row) {
                    app.on_key(view, k);
                }
            }
        }
        return;
    }
    match m {
        Mouse::Click => match at(column, row) {
            Some(Hit::Tile(tile)) => app.open_tile(view, tile),
            Some(Hit::Key(k)) => app.on_key(view, k),
            Some(Hit::Row(i)) => app.click_row(view, i),
            Some(Hit::Tab(i)) => app.click_tab(view, i),
            Some(Hit::Pane(_) | Hit::Block) | None => {}
        },
        Mouse::WheelUp | Mouse::WheelDown => {
            let over = match pane_at(column, row) {
                Some(Hit::Pane(Pane::Chat)) => Wheel::Chat,
                Some(Hit::Pane(Pane::List)) => Wheel::List,
                Some(Hit::Pane(Pane::Detail)) => Wheel::Detail,
                _ => return,
            };
            app.wheel(view, over, m == Mouse::WheelDown);
        }
    }
}

/// Put `text` on the clipboard with OSC 52, the terminal's clipboard
/// escape. Some terminals block it (or ask first), so what was copied is
/// also shown for selecting by hand (`reeve_app::overlay::COPIED_NOTE`).
pub fn osc52(out: &mut impl std::io::Write, text: &str) -> std::io::Result<()> {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(text);
    write!(out, "\x1b]52;c;{b64}\x07")?;
    out.flush()
}

/// Every hot spot of the last frame, for tests.
#[cfg(test)]
pub fn all() -> Vec<(Rect, Hit)> {
    HITS.with(|h| h.borrow().clone())
}

/// The key a hint names: `⏎`, `esc`, `tab`, `space`, `F3`, `^u`, `ctrl+k`
/// or one character. Hints naming several keys (`↑↓`, `pgup/pgdn`,
/// `F1–F8`) aren't buttons.
pub fn hint_key(label: &str) -> Option<KeyEvent> {
    let plain = |c| Some(KeyEvent::new(c, KeyModifiers::NONE));
    match label {
        "⏎" | "enter" => return plain(KeyCode::Enter),
        "esc" => return plain(KeyCode::Esc),
        "tab" => return plain(KeyCode::Tab),
        "space" => return plain(KeyCode::Char(' ')),
        "↑" => return plain(KeyCode::Up),
        "↓" => return plain(KeyCode::Down),
        "←" => return plain(KeyCode::Left),
        "→" => return plain(KeyCode::Right),
        "pgup" => return plain(KeyCode::PageUp),
        "pgdn" => return plain(KeyCode::PageDown),
        _ => {}
    }
    if let Some(n) = label.strip_prefix('F') {
        if let Ok(n @ 1..=12) = n.parse::<u8>() {
            return plain(KeyCode::F(n));
        }
    }
    let ctrl = label
        .strip_prefix('^')
        .or_else(|| label.strip_prefix("ctrl+"));
    if let Some(rest) = ctrl {
        let mut cs = rest.chars();
        if let (Some(c), None) = (cs.next(), cs.next()) {
            return Some(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
        }
        return None;
    }
    let mut cs = label.chars();
    match (cs.next(), cs.next()) {
        (Some(c), None) if !c.is_whitespace() && !c.is_control() => plain(KeyCode::Char(c)),
        _ => None,
    }
}

/// The cell is drawn in `style` (its colors and modifiers, where set).
fn styled(buf: &Buffer, x: u16, y: u16, style: Style) -> bool {
    let c = &buf[(x, y)];
    style.fg.is_none_or(|f| c.fg == f)
        && style.bg.is_none_or(|b| c.bg == b)
        && c.modifier.contains(style.add_modifier)
}

/// Find the keys drawn as keys (cells in `key` style, ` k `, with a label
/// after them) and make each, with its label, a button. Where the map
/// already has a row or a tile on top, that keeps the click (a key drawn
/// inside one is part of it); where it has a floating panel's backdrop, the key is
/// under the panel and can't be reached.
pub fn find_keys(buf: &Buffer, key: Style) {
    let a = buf.area;
    for y in a.top()..a.bottom() {
        let mut x = a.left();
        while x < a.right() {
            if !styled(buf, x, y, key) {
                x += 1;
                continue;
            }
            let start = x;
            let mut text = String::new();
            while x < a.right() && styled(buf, x, y, key) {
                text.push_str(buf[(x, y)].symbol());
                x += 1;
            }
            // ` k `: padded on both sides, as `board::key` draws it.
            if !(text.starts_with(' ') && text.ends_with(' ') && text.len() > 2) {
                continue;
            }
            let Some(k) = hint_key(text.trim()) else {
                continue;
            };
            // Its label runs on to the next double space.
            let mut end = x;
            let mut blanks = 0;
            while end < a.right() && !styled(buf, end, y, key) {
                if buf[(end, y)].symbol() == " " {
                    blanks += 1;
                    if blanks == 2 {
                        break;
                    }
                } else {
                    blanks = 0;
                }
                end += 1;
            }
            let end = if blanks == 2 { end - 1 } else { end };
            let r = Rect::new(start, y, end - start, 1);
            if matches!(at(start, y), Some(Hit::Row(_) | Hit::Tile(_) | Hit::Block)) {
                continue;
            }
            add(r, Hit::Key(k));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_name_their_keys() {
        let k = |c| Some(KeyEvent::new(c, KeyModifiers::NONE));
        assert_eq!(hint_key("⏎"), k(KeyCode::Enter));
        assert_eq!(hint_key("esc"), k(KeyCode::Esc));
        assert_eq!(hint_key("u"), k(KeyCode::Char('u')));
        assert_eq!(hint_key("?"), k(KeyCode::Char('?')));
        assert_eq!(hint_key("F3"), k(KeyCode::F(3)));
        assert_eq!(
            hint_key("^u"),
            Some(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL))
        );
        assert_eq!(
            hint_key("ctrl+k"),
            Some(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL))
        );
        for several in ["↑↓", "←→", "pgup/pgdn", "F1–F8", "⏎ / alt+⏎", "type", ""] {
            assert_eq!(hint_key(several), None, "{several:?}");
        }
    }
}
