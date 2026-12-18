//! Every key and command, in one table both front ends draw their help
//! from: the TUI's `/help` panel and the window's `?` sheet. Each row says
//! which keys do it in the terminal and which in the window; a row with
//! no keys for one side isn't shown there.
//!
//! Keys are written in a small spec, so both sides can draw them their own
//! way and tests can press them: alternatives are separated by spaces;
//! each is modifiers joined by `+` (`ctrl`, `alt`, `shift`) and a key: a
//! character, `enter`, `esc`, `tab`, `backtab`, `backspace`, `delete`,
//! `up`, `down`, `left`, `right`, `home`, `end`, `pgup`, `pgdn`, `space`,
//! `f1`…`f12`, or a range of digits or function keys (`1..8`, `f1..f8`).

use crate::key::{KeyCode, KeyEvent, KeyModifiers};
use crate::view::Screen;

/// One row: what it does, and its keys on each side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// The terminal's keys (a spec); empty: not in the TUI.
    pub tui: &'static str,
    /// The window's keys (a spec); empty: not in the window.
    pub gui: &'static str,
    /// What they do.
    pub about: &'static str,
}

/// One part of the help: a screen, an area, a panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section {
    /// A stable name (`findings`, `search`).
    pub id: &'static str,
    /// Its heading.
    pub title: &'static str,
    /// The screens help opens at this section for (`board`, `chat`, an
    /// area's id); none for sections never opened at.
    pub at: &'static [&'static str],
    pub keys: &'static [Key],
}

const fn k(tui: &'static str, gui: &'static str, about: &'static str) -> Key {
    Key { tui, gui, about }
}

/// The table, in the order help shows it. Commands follow, from
/// [`crate::overlay::COMMANDS`].
pub const SECTIONS: &[Section] = &[
    Section {
        id: "everywhere",
        title: "Everywhere",
        at: &["board"],
        keys: &[
            k(
                "f1..f8",
                "f1..f8",
                "open an area: needs you, health, findings, activity, spend, changed, orders, memory",
            ),
            k("alt+1..8", "", "the same, with the number keys"),
            k(
                "tab backtab",
                "",
                "the board, then each area in turn (or click one)",
            ),
            k("", "ctrl+b", "the board"),
            k("", "ctrl+l", "the chat, ready to type"),
            k(
                "ctrl+k",
                "ctrl+k",
                "search everything: fixes, findings, orders, memory, receipts",
            ),
            k(
                "",
                "ctrl+n",
                "a fresh session: the chat clears, the board stays",
            ),
            k("", "ctrl+,", "settings"),
            k(
                "ctrl+l",
                "",
                "redraw the screen (after the terminal clears it)",
            ),
            k(
                "esc",
                "",
                "back: close the panel or the area, stop the turn, the board",
            ),
            k(
                "",
                "esc",
                "close a menu or this sheet; in the message box, stop Reeve",
            ),
            k("ctrl+c", "", "close what's open; then stop, clear, quit"),
            k("", "?", "this sheet (outside a text box)"),
        ],
    },
    Section {
        id: "message",
        title: "The message box",
        at: &["chat"],
        keys: &[
            k("enter", "enter", "send"),
            k(
                "alt+enter shift+enter ctrl+j",
                "shift+enter alt+enter",
                "a new line",
            ),
            k("esc", "", "stop the turn; else clear what's typed"),
            k(
                "ctrl+c",
                "",
                "stop the turn, then clear the line, then quit",
            ),
            k("ctrl+q ctrl+d", "", "quit"),
            k(
                "ctrl+n",
                "",
                "a fresh session: the chat clears, the board stays",
            ),
            k("ctrl+y", "", "YOLO on/off"),
            k(
                "ctrl+o",
                "",
                "the newest step's full output or diff, in the pager",
            ),
            k(
                "ctrl+r",
                "",
                "activity: every receipt, undo, verify the chain",
            ),
            k("ctrl+p", "", "providers: connections and API keys"),
            k("$", "", "the spend statement (with nothing typed)"),
            k("up", "", "on the board, with nothing typed: the chat"),
            k("/", "/", "a command: see Commands below"),
            k("up down", "", "with a / typed: pick from the list"),
            k("tab", "", "with a / typed: complete the command"),
            k("left right home end", "", "move in what's typed"),
            k("ctrl+a ctrl+e", "", "the start, the end of what's typed"),
            k("ctrl+w ctrl+u", "", "delete a word, the whole line"),
            k("backspace delete", "", "delete a character"),
        ],
    },
    Section {
        id: "chat",
        title: "The chat",
        at: &[],
        keys: &[
            k("pgup pgdn", "", "scroll the chat"),
            k("esc", "", "the board (with nothing typed)"),
        ],
    },
    Section {
        id: "approval",
        title: "An approval",
        at: &[],
        keys: &[
            k(
                "",
                "tab",
                "select the card (or click it): these keys then answer it",
            ),
            k("enter y", "y", "yes"),
            k("a", "a", "yes to the rest of this request (or this change)"),
            k("s", "s", "this kind of change, all session"),
            k("n esc", "n esc", "no"),
            k(
                "v",
                "",
                "read its whole diff or request in the pager (nothing is answered)",
            ),
            k("tab", "", "say why not; ⏎ then denies with it"),
            k("", "enter", "in the reason box: deny, with the reason"),
            k(
                "",
                "enter",
                "in the box under a floor step, with yes typed: approve",
            ),
        ],
    },
    Section {
        id: "pager",
        title: "The pager (v on an approval, ctrl+o)",
        at: &[],
        keys: &[
            k(
                "esc q ctrl+c",
                "esc",
                "back to the card, or close (nothing is answered)",
            ),
            k("up down j k enter", "", "scroll a line"),
            k("pgup pgdn b space", "", "scroll a page"),
            k("home end g G", "", "the start, the end"),
            k("/", "", "search (⏎ finds, esc stops typing)"),
            k("n N", "", "the next, the last match"),
            k(
                "",
                "enter shift+enter",
                "in the find box: the next, the last match",
            ),
            k("[ ]", "", "a step's output: the older, the newer step"),
        ],
    },
    Section {
        id: "search",
        title: "Search everything (ctrl+k)",
        at: &[],
        keys: &[
            k("up down", "down up", "move through what's found"),
            k("enter", "enter", "open it"),
            k("tab", "", "ask Reeve the words instead"),
            k("ctrl+u", "", "clear the words"),
            k("ctrl+k esc", "esc", "close"),
        ],
    },
    Section {
        id: "area",
        title: "On an area",
        at: &[],
        keys: &[
            k("1..8", "", "switch to that area"),
            k(
                "?",
                "",
                "ask Reeve about what's selected (⏎ asks, esc drops it)",
            ),
            k("/", "", "type a command"),
            k("esc", "", "back to where you were"),
        ],
    },
    Section {
        id: "needs",
        title: "F1 needs you",
        at: &["needs"],
        keys: &[
            k("up down", "", "move"),
            k("pgup pgdn", "", "scroll what's selected"),
            k(
                "enter",
                "",
                "a drafted fix: use it; the reboot: ask what it would interrupt",
            ),
            k("d", "", "diagnose the finding"),
            k("a x", "", "acknowledge, dismiss the finding"),
            k(
                "enter n",
                "",
                "on the approval's row: answer it (see An approval)",
            ),
        ],
    },
    Section {
        id: "health",
        title: "F2 health",
        at: &["health"],
        keys: &[
            k("left right", "", "1, 7 or 30 days"),
            k("r", "", "the state of the machine as a page"),
        ],
    },
    Section {
        id: "findings",
        title: "F3 findings",
        at: &["findings"],
        keys: &[
            k("up down", "", "move"),
            k("pgup pgdn", "", "scroll what's selected"),
            k("f", "", "change the filter"),
            k("s", "", "search by words (esc ends the typing)"),
            k("enter d", "", "diagnose it"),
            k("p", "", "use the drafted fix"),
            k("a x o", "", "acknowledge, dismiss, open again"),
        ],
    },
    Section {
        id: "activity",
        title: "F4 activity",
        at: &["activity"],
        keys: &[
            k("up down pgup pgdn home end", "", "move"),
            k("f", "", "change the filter"),
            k("s", "", "search by words (esc ends the typing)"),
            k("u", "", "undo the selected change"),
            k("c", "", "copy the selected change's target"),
            k("v", "", "verify the chain of receipts"),
        ],
    },
    Section {
        id: "spend",
        title: "F5 spend",
        at: &["spend"],
        keys: &[
            k("left right", "", "day, week, month"),
            k("up down", "", "move"),
            k(
                "enter",
                "",
                "this session: the chat; an earlier one: where its report is",
            ),
            k("e", "", "export the statement as a file"),
        ],
    },
    Section {
        id: "changed",
        title: "F6 changed",
        at: &["changed"],
        keys: &[
            k("left right", "", "1, 7 or 30 days"),
            k("r", "", "the state of the machine as a page"),
        ],
    },
    Section {
        id: "orders",
        title: "F7 orders",
        at: &["orders"],
        keys: &[
            k("up down", "", "move"),
            k("n", "", "a new standing order"),
            k("enter e", "", "change it in the form"),
            k("E", "", "edit its file"),
            k("space", "", "on/off"),
            k("r", "", "run it now (reeved runs it)"),
            k("s", "", "the sudoers lines it needs"),
            k("D", "", "delete it (press twice)"),
            k("u", "", "undo the last change here"),
        ],
    },
    Section {
        id: "memory",
        title: "F8 memory",
        at: &["memory"],
        keys: &[
            k(
                "left right",
                "",
                "facts, runbooks, preferences, baselines, skills",
            ),
            k("up down", "", "move"),
            k("enter a", "", "accept the note"),
            k("x", "", "retire the note"),
            k("e", "", "edit it"),
            k("D", "", "delete it for good (press twice)"),
            k("s", "", "survey the machine (read-only)"),
            k("r", "", "reflect on this session now"),
            k("n", "", "on skills: a new skill"),
            k("enter", "", "on skills: run the skill"),
        ],
    },
    Section {
        id: "providers",
        title: "Providers (ctrl+p)",
        at: &[],
        keys: &[
            k("up down tab", "", "move"),
            k("enter", "", "use the connection (or set its key first)"),
            k("a", "", "add a connection"),
            k("s k", "", "set its key"),
            k("m", "", "choose its model"),
            k("v x", "", "verify, forget its key"),
        ],
    },
    Section {
        id: "models",
        title: "Choosing a model",
        at: &[],
        keys: &[
            k("up down pgup pgdn home end", "", "move"),
            k("tab", "", "every model, or the shortlist"),
            k("enter", "", "choose it"),
            k("ctrl+u", "", "clear the words (type to narrow)"),
        ],
    },
    Section {
        id: "add",
        title: "Adding a connection",
        at: &[],
        keys: &[
            k("tab down backtab up", "", "the next, the last field"),
            k("left right space", "", "the kind of connection"),
            k("enter", "", "save it"),
            k("ctrl+u", "", "clear the field"),
        ],
    },
    Section {
        id: "key",
        title: "An API key or sudo's password",
        at: &["settings"],
        keys: &[
            k(
                "",
                "enter",
                "in Settings, a connection's key box: save the key",
            ),
            k("enter", "", "save the key, send the password"),
            k("tab", "", "the password: remember it for a while"),
            k("ctrl+u", "", "clear it"),
            k("esc", "", "cancel (sudo hears no)"),
        ],
    },
    Section {
        id: "observer",
        title: "The observer (/observer)",
        at: &[],
        keys: &[
            k("up down tab", "", "the field"),
            k("left right", "", "change it"),
            k("enter space", "", "the drafter on/off"),
            k("enter m", "", "on the model: choose it"),
            k("i u", "", "install and start reeved, remove it"),
        ],
    },
    Section {
        id: "privacy",
        title: "Privacy (/privacy)",
        at: &[],
        keys: &[
            k("l b", "", "what the model sees: in chat, in the background"),
            k("t z", "", "no training, zero data retention"),
            k("up down j k", "", "scroll"),
        ],
    },
    Section {
        id: "settings",
        title: "Settings (/settings)",
        at: &[],
        keys: &[
            k("tab backtab left right", "", "the next, the last section"),
            k("up down j k", "", "the setting"),
            k(
                "enter space",
                "",
                "turn it on or off, the next choice, or type it",
            ),
            k("enter", "", "while typing: save it"),
            k("esc", "", "while typing: drop it; else close"),
            k(
                "d delete",
                "",
                "remove a connection, a price, a mount's level",
            ),
            k("y n", "", "answer the question (a raised cap, a removal)"),
        ],
    },
    Section {
        id: "appearance",
        title: "Appearance (/appearance)",
        at: &[],
        keys: &[
            k("up down j k", "", "pick a theme: the screen previews it"),
            k(
                "enter space",
                "",
                "use the theme picked; on a toggle, flip it",
            ),
            k("m a", "", "mouse on/off, animation on/off"),
            k("esc", "", "close (the theme in use comes back)"),
        ],
    },
    Section {
        id: "order-form",
        title: "A standing order's form",
        at: &[],
        keys: &[
            k("up down tab backtab pgup pgdn", "", "move between fields"),
            k("left right space", "", "choose, tick"),
            k("enter", "", "a new line in a text, else the next field"),
            k("alt+enter", "", "in a text: the next field"),
            k("home end", "", "the start, the end of a field"),
            k("ctrl+s", "", "save"),
            k("esc", "", "close (twice, with changes)"),
        ],
    },
    Section {
        id: "help",
        title: "This help",
        at: &[],
        keys: &[
            k("up down j k pgup pgdn", "", "scroll"),
            k("home end g G", "", "the top, the end"),
            k("tab backtab", "", "the next, the last section"),
            k("esc ?", "esc ?", "close"),
        ],
    },
];

/// Headings the window words its own way, by section: the keys a
/// terminal heading names that the window doesn't bind (the window opens
/// the pager from buttons).
const GUI_TITLES: &[(&str, &str)] = &[("pager", "The pager (See all rows, Show full output)")];

/// A section's heading on `side`.
fn title(s: &Section, side: Side) -> &'static str {
    match side {
        Side::Tui => s.title,
        Side::Gui => GUI_TITLES
            .iter()
            .find(|(id, _)| *id == s.id)
            .map_or(s.title, |(_, t)| t),
    }
}

/// Which front end a list is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Tui,
    Gui,
}

/// One row as a side draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The keys as written in the terminal (`ctrl+k ⏎`), or the window's
    /// joined with spaces (`Ctrl+K`).
    pub label: String,
    /// The window's keys: each alternative's keycaps (`["Ctrl", "K"]`).
    pub caps: Vec<Vec<String>>,
    pub about: String,
}

/// One section as a side draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub id: &'static str,
    pub title: String,
    pub at: &'static [&'static str],
    pub rows: Vec<Row>,
}

/// The help for one side: its rows only, sections left empty dropped,
/// and the commands last.
pub fn blocks(side: Side) -> Vec<Block> {
    let mut out: Vec<Block> = SECTIONS
        .iter()
        .map(|s| Block {
            id: s.id,
            title: title(s, side).to_string(),
            at: s.at,
            rows: s
                .keys
                .iter()
                .filter_map(|key| {
                    let spec = match side {
                        Side::Tui => key.tui,
                        Side::Gui => key.gui,
                    };
                    if spec.is_empty() {
                        return None;
                    }
                    let caps = caps(spec);
                    let label = match side {
                        Side::Tui => tui_label(spec),
                        Side::Gui => caps
                            .iter()
                            .map(|c| c.join("+"))
                            .collect::<Vec<_>>()
                            .join(" "),
                    };
                    Some(Row {
                        label,
                        caps,
                        about: key.about.to_string(),
                    })
                })
                .collect(),
        })
        .filter(|b| !b.rows.is_empty())
        .collect();
    out.push(Block {
        id: "commands",
        title: "Commands (type them in the message box)".into(),
        at: &[],
        rows: crate::overlay::COMMANDS
            .iter()
            .map(|c| Row {
                label: c.name.to_string(),
                caps: Vec::new(),
                about: c.about.to_string(),
            })
            .collect(),
    });
    out
}

/// The section help opens at for `screen` (`board`, `chat`, an area's
/// id): the first with keys on this side that names it, else the first.
pub fn opens_at(blocks: &[Block], screen: &str) -> usize {
    blocks
        .iter()
        .position(|b| b.at.contains(&screen))
        .unwrap_or(0)
}

/// A screen's id, as the window names its areas.
pub fn screen_id(s: Screen) -> &'static str {
    match s {
        Screen::Board => "board",
        Screen::Chat => "chat",
        Screen::Tile(t) => t.id(),
    }
}

/// One line of the TUI's help: a heading, or a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Head(String),
    Row(String, String),
}

/// The TUI's help as lines to scroll through, and where each block's
/// heading is.
pub fn items(side: Side) -> (Vec<Item>, Vec<(&'static str, usize)>) {
    let mut out = Vec::new();
    let mut heads = Vec::new();
    for b in blocks(side) {
        heads.push((b.id, out.len()));
        out.push(Item::Head(b.title));
        for r in b.rows {
            out.push(Item::Row(r.label, r.about));
        }
    }
    (out, heads)
}

/// One key of a spec's alternatives: modifiers and the key (a range is
/// a key per member).
fn parse_one(alt: &str) -> Vec<KeyEvent> {
    // A lone `+` would be the key itself; no row uses it.
    let mut parts: Vec<&str> = alt.split('+').collect();
    let key = parts.pop().unwrap_or("");
    let mut mods = KeyModifiers::NONE;
    for m in parts {
        mods |= match m {
            "ctrl" => KeyModifiers::CONTROL,
            "alt" => KeyModifiers::ALT,
            "shift" => KeyModifiers::SHIFT,
            _ => KeyModifiers::NONE,
        };
    }
    let codes: Vec<KeyCode> = if let Some((a, b)) = key.split_once("..") {
        let f = |s: &str| s.strip_prefix('f').and_then(|n| n.parse::<u8>().ok());
        match (f(a), f(b)) {
            (Some(x), Some(y)) => (x..=y).map(KeyCode::F).collect(),
            _ => {
                let (x, y) = (a.chars().next(), b.chars().next());
                match (x, y) {
                    (Some(x), Some(y)) => (x..=y).map(KeyCode::Char).collect(),
                    _ => Vec::new(),
                }
            }
        }
    } else {
        vec![code(key)]
    };
    codes.into_iter().map(|c| KeyEvent::new(c, mods)).collect()
}

fn code(key: &str) -> KeyCode {
    match key {
        "enter" => KeyCode::Enter,
        "esc" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "backtab" => KeyCode::BackTab,
        "backspace" => KeyCode::Backspace,
        "delete" => KeyCode::Delete,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pgup" => KeyCode::PageUp,
        "pgdn" => KeyCode::PageDown,
        "space" => KeyCode::Char(' '),
        _ => {
            let mut cs = key.chars();
            match (cs.next(), cs.next()) {
                (Some(c), None) => KeyCode::Char(c),
                (Some('f'), Some(_)) => key[1..].parse().map(KeyCode::F).unwrap_or(KeyCode::Null),
                _ => KeyCode::Null,
            }
        }
    }
}

/// Every key a spec names.
pub fn keys(spec: &str) -> Vec<KeyEvent> {
    spec.split_whitespace().flat_map(parse_one).collect()
}

/// A spec as the TUI writes it: `ctrl+k`, `⏎`, `↑ ↓`, `F1…F8`.
pub fn tui_label(spec: &str) -> String {
    let arrows = |k: &str| -> String {
        match k {
            "enter" => "⏎".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            "backtab" => "⇧tab".into(),
            "backspace" => "⌫".into(),
            "delete" => "del".into(),
            k => match k.split_once("..") {
                Some((a, b)) => format!("{}…{}", a.to_uppercase(), b.to_uppercase()),
                None if k.len() > 1 && k.starts_with('f') => k.to_uppercase(),
                None => k.to_string(),
            },
        }
    };
    spec.split_whitespace()
        .map(|alt| {
            let mut parts: Vec<&str> = alt.split('+').collect();
            let key = parts.pop().unwrap_or("");
            let mut s: String = parts.iter().map(|m| format!("{m}+")).collect();
            s.push_str(&arrows(key));
            s
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A spec as the window's keycaps: `[["Ctrl", "K"]]`, `[["F1–F8"]]`.
pub fn caps(spec: &str) -> Vec<Vec<String>> {
    let cap = |k: &str| -> String {
        match k {
            "enter" => "Enter".into(),
            "esc" => "Esc".into(),
            "tab" => "Tab".into(),
            "backtab" => "Shift+Tab".into(),
            "backspace" => "Backspace".into(),
            "delete" => "Delete".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            "home" => "Home".into(),
            "end" => "End".into(),
            "pgup" => "PgUp".into(),
            "pgdn" => "PgDn".into(),
            "space" => "Space".into(),
            "ctrl" => "Ctrl".into(),
            "alt" => "Alt".into(),
            "shift" => "Shift".into(),
            k => match k.split_once("..") {
                Some((a, b)) => format!("{}–{}", a.to_uppercase(), b.to_uppercase()),
                None if k.chars().count() == 1 => k.to_uppercase(),
                None => k.to_uppercase(),
            },
        }
    };
    spec.split_whitespace()
        .map(|alt| {
            // A letter alone is the letter as typed (`y`, not `Y`, which
            // would be Shift+Y); with a modifier it's the keycap (`Ctrl+K`).
            if !alt.contains('+') && alt.chars().count() == 1 {
                return vec![alt.to_string()];
            }
            alt.split('+').map(cap).collect()
        })
        .collect()
}

/// The window's help, for its `?` sheet: `[{id, title, at, rows: [{keys,
/// about}]}]`, `keys` each alternative's keycaps.
pub fn gui_json() -> serde_json::Value {
    serde_json::Value::Array(
        blocks(Side::Gui)
            .into_iter()
            .map(|b| {
                serde_json::json!({
                    "id": b.id,
                    "title": b.title,
                    "at": b.at,
                    "rows": b.rows.iter().map(|r| serde_json::json!({
                        "keys": if r.caps.is_empty() { vec![vec![r.label.clone()]] } else { r.caps.clone() },
                        "about": r.about,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

/// For tests that press every key: which keys there are, and whether help
/// lists one in the sections that apply.
#[cfg(test)]
pub(crate) mod sweep {
    use super::*;

    /// Every key a test presses: each printable character alone, with ctrl
    /// and with alt; each named key alone and with shift, ctrl and alt;
    /// F1–F12.
    pub fn candidates() -> Vec<KeyEvent> {
        let mut out = Vec::new();
        for c in ' '..='~' {
            for m in [KeyModifiers::NONE, KeyModifiers::CONTROL, KeyModifiers::ALT] {
                out.push(KeyEvent::new(KeyCode::Char(c), m));
            }
        }
        let named = [
            KeyCode::Enter,
            KeyCode::Esc,
            KeyCode::Tab,
            KeyCode::BackTab,
            KeyCode::Backspace,
            KeyCode::Delete,
            KeyCode::Insert,
            KeyCode::Left,
            KeyCode::Right,
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::Home,
            KeyCode::End,
            KeyCode::PageUp,
            KeyCode::PageDown,
        ];
        for c in named.into_iter().chain((1..=12).map(KeyCode::F)) {
            for m in [
                KeyModifiers::NONE,
                KeyModifiers::SHIFT,
                KeyModifiers::CONTROL,
                KeyModifiers::ALT,
            ] {
                out.push(KeyEvent::new(c, m));
            }
        }
        out
    }

    /// The key without its modifiers.
    pub fn bare(k: KeyEvent) -> KeyEvent {
        KeyEvent::new(k.code, KeyModifiers::NONE)
    }

    /// Whether a TUI row in one of `sections` names `k`.
    pub fn covered(sections: &[&str], k: KeyEvent) -> bool {
        let mods = |m: KeyModifiers| {
            (
                m.contains(KeyModifiers::CONTROL),
                m.contains(KeyModifiers::ALT),
                m.contains(KeyModifiers::SHIFT),
            )
        };
        SECTIONS
            .iter()
            .filter(|s| sections.contains(&s.id))
            .flat_map(|s| s.keys.iter())
            .flat_map(|row| keys(row.tui))
            .any(|named| {
                let (c1, a1, s1) = mods(named.modifiers);
                let (c2, a2, s2) = mods(k.modifiers);
                // A character's shift is in the character itself; with
                // ctrl or alt held a terminal may send either case.
                let shift_ok = s1 == s2 || matches!(k.code, KeyCode::Char(_));
                let same = match (named.code, k.code) {
                    (KeyCode::Char(a), KeyCode::Char(b)) if c2 || a2 => a.eq_ignore_ascii_case(&b),
                    (a, b) => a == b,
                };
                same && c1 == c2 && a1 == a2 && shift_ok
            })
    }
}

#[cfg(test)]
mod tests {
    /// The window's sheet names no key the window doesn't bind: the
    /// pager's heading names its buttons, and Enter finds only in the
    /// find box.
    #[test]
    fn the_windows_pager_help_names_its_own_ways_in() {
        for (id, _) in GUI_TITLES {
            assert!(SECTIONS.iter().any(|s| s.id == *id), "{id}");
        }
        let gui = blocks(Side::Gui);
        let p = gui.iter().find(|b| b.id == "pager").unwrap();
        assert_eq!(p.title, "The pager (See all rows, Show full output)");
        assert!(
            p.rows
                .iter()
                .any(|r| r.label == "Enter Shift+Enter" && r.about.starts_with("in the find box")),
            "{:?}",
            p.rows
        );
        let tui = blocks(Side::Tui);
        let p = tui.iter().find(|b| b.id == "pager").unwrap();
        assert_eq!(p.title, "The pager (v on an approval, ctrl+o)");
        assert!(p.rows.iter().any(|r| r.about == "the next, the last match"));
    }

    use super::*;
    use crate::view::Tile;

    #[test]
    fn specs_parse_into_the_keys_they_name() {
        let k = |c| KeyEvent::new(c, KeyModifiers::NONE);
        assert_eq!(
            keys("ctrl+k"),
            vec![KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL)]
        );
        assert_eq!(
            keys("f1..f3"),
            vec![k(KeyCode::F(1)), k(KeyCode::F(2)), k(KeyCode::F(3))]
        );
        assert_eq!(
            keys("alt+1..2"),
            vec![
                KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT),
                KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT)
            ]
        );
        assert_eq!(
            keys("enter y"),
            vec![k(KeyCode::Enter), k(KeyCode::Char('y'))]
        );
        assert_eq!(
            keys("space D ?"),
            vec![
                k(KeyCode::Char(' ')),
                k(KeyCode::Char('D')),
                k(KeyCode::Char('?'))
            ]
        );
        assert_eq!(
            keys("ctrl+,"),
            vec![KeyEvent::new(KeyCode::Char(','), KeyModifiers::CONTROL)]
        );
    }

    #[test]
    fn every_spec_names_real_keys() {
        for s in SECTIONS {
            for key in s.keys {
                for spec in [key.tui, key.gui] {
                    for alt in spec.split_whitespace() {
                        let ks = parse_one(alt);
                        assert!(!ks.is_empty(), "{}: {alt:?} names no key", s.id);
                        assert!(
                            ks.iter().all(|k| k.code != KeyCode::Null),
                            "{}: {alt:?} isn't a key",
                            s.id
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn labels_read_as_each_side_writes_keys() {
        assert_eq!(tui_label("enter y"), "⏎ y");
        assert_eq!(tui_label("alt+enter shift+enter"), "alt+⏎ shift+⏎");
        assert_eq!(tui_label("f1..f8"), "F1…F8");
        assert_eq!(tui_label("alt+1..8"), "alt+1…8");
        assert_eq!(tui_label("up down"), "↑ ↓");
        assert_eq!(tui_label("tab backtab"), "tab ⇧tab");
        assert_eq!(caps("ctrl+k"), vec![vec!["Ctrl".to_string(), "K".into()]]);
        assert_eq!(caps("f1..f8"), vec![vec!["F1–F8".to_string()]]);
        assert_eq!(
            caps("shift+enter esc"),
            vec![
                vec!["Shift".to_string(), "Enter".into()],
                vec!["Esc".into()]
            ]
        );
        assert_eq!(caps("ctrl+,"), vec![vec!["Ctrl".to_string(), ",".into()]]);
        assert_eq!(
            caps("y n esc"),
            vec![vec!["y".to_string()], vec!["n".into()], vec!["Esc".into()]],
            "a letter alone as typed"
        );
    }

    #[test]
    fn each_side_gets_its_own_rows_and_both_get_the_commands() {
        let tui = blocks(Side::Tui);
        let gui = blocks(Side::Gui);
        let ids = |b: &[Block]| b.iter().map(|b| b.id).collect::<Vec<_>>();
        // Every area has a section in the terminal; the window's areas are
        // mouse-first and have none of their own.
        for t in Tile::ALL {
            assert!(ids(&tui).contains(&t.id()), "{}", t.id());
            assert!(!ids(&gui).contains(&t.id()), "{}", t.id());
        }
        assert_eq!(
            ids(&gui),
            [
                "everywhere",
                "message",
                "approval",
                "pager",
                "search",
                "key",
                "help",
                "commands"
            ]
        );
        for b in [&tui, &gui] {
            let cmds = b.last().unwrap();
            assert_eq!(cmds.id, "commands");
            assert_eq!(cmds.rows.len(), crate::overlay::COMMANDS.len());
        }
        assert!(
            tui.iter()
                .all(|b| b.rows.iter().all(|r| !r.label.is_empty()))
        );
    }

    #[test]
    fn help_opens_at_the_screen_it_was_opened_on() {
        let tui = blocks(Side::Tui);
        let at = |s| tui[opens_at(&tui, screen_id(s))].id;
        assert_eq!(at(Screen::Board), "everywhere");
        assert_eq!(at(Screen::Chat), "message");
        for t in Tile::ALL {
            assert_eq!(at(Screen::Tile(t)), t.id());
        }
        let gui = blocks(Side::Gui);
        assert_eq!(gui[opens_at(&gui, "chat")].id, "message");
        assert_eq!(gui[opens_at(&gui, "findings")].id, "everywhere");
        assert_eq!(gui[opens_at(&gui, "settings")].id, "key");
        assert_eq!(gui[opens_at(&gui, "board")].id, "everywhere");
    }

    #[test]
    fn the_window_gets_json_it_can_draw() {
        let v = gui_json();
        let first = &v[0];
        assert_eq!(first["id"], "everywhere");
        assert_eq!(first["rows"][0]["keys"], serde_json::json!([["F1–F8"]]));
        let last = v.as_array().unwrap().last().unwrap();
        assert_eq!(last["rows"][0]["keys"], serde_json::json!([["/providers"]]));
        assert_eq!(v[1]["at"], serde_json::json!(["chat"]));
    }
}
