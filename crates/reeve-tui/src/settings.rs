//! Drawing `/settings`: the sections across the top, a row per setting,
//! what the picked one does under it, and the question or the last save
//! at the foot. The form itself is `reeve_app::settings`.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use reeve_app::settings::{Confirm, Field, Kind, SettingsPanel};

use crate::draw::{pad, truncate};
use crate::theme::Theme;

/// The panel's size in a screen of `area`.
pub(crate) fn size(area: Rect) -> (u16, u16) {
    (
        area.width.saturating_sub(6).min(104),
        area.height.saturating_sub(4).min(30),
    )
}

/// A field's value as the form shows it.
fn shown(f: &Field) -> String {
    match &f.kind {
        Kind::Toggle if f.value == "on" => "● on".into(),
        Kind::Toggle => "○ off".into(),
        Kind::Choice(opts) => {
            let about = opts
                .iter()
                .find(|(v, _)| *v == f.value)
                .map_or(f.value.as_str(), |(_, a)| *a);
            format!("‹ {about} ›")
        }
        Kind::Number { unit: "$", .. } => format!("${}", f.value),
        Kind::Number { unit, .. } => format!("{} {unit}", f.value),
        Kind::Text { .. } => f.value.clone(),
    }
}

pub(crate) fn draw(f: &mut Frame, r: Rect, p: &SettingsPanel, t: &Theme) {
    let w = r.width as usize;
    let mut lines = Vec::new();
    // The sections, the one shown lit. Where they don't all fit padded
    // (seven of them at 80 columns), only the lit one is.
    let sections = p.sections();
    let roomy = sections
        .iter()
        .map(|s| s.title().width() + 3)
        .sum::<usize>()
        <= w;
    let mut tabs = Vec::new();
    for s in sections {
        let on = s == p.section;
        tabs.push(Span::styled(
            if on || roomy {
                format!(" {} ", s.title())
            } else {
                s.title().to_string()
            },
            if on {
                Style::default()
                    .fg(t.bg)
                    .bg(t.brass)
                    .add_modifier(Modifier::BOLD)
            } else {
                t.muted()
            },
        ));
        tabs.push(Span::raw(" "));
    }
    lines.push(Line::from(tabs));
    // Appearance is the picker, drawn under the tabs.
    if let Some(a) = p.appearance_shown() {
        f.render_widget(Paragraph::new(lines), Rect { height: 1, ..r });
        let below = Rect {
            y: r.y + 2,
            height: r.height.saturating_sub(2),
            ..r
        };
        crate::appearance::draw(f, below, a, t);
        return;
    }

    let rows = p.rows();
    let label_w = rows
        .iter()
        .map(|f| f.label.width())
        .max()
        .unwrap_or(10)
        .clamp(10, w / 2);
    let value_w = w.saturating_sub(label_w + 6);
    // What's left for rows: tabs, the line under the pick, the foot.
    let room = (r.height as usize).saturating_sub(8).max(1);
    let top = p.row.saturating_sub(room.saturating_sub(1));
    lines.push(if top > 0 {
        Line::from(Span::styled(format!("   ↑ {top} more"), t.ghost()))
    } else {
        Line::raw("")
    });
    let mut cursor = None;
    for (i, fl) in rows.iter().enumerate().skip(top).take(room) {
        let on = i == p.row;
        let editing = on && p.edit.is_some();
        let value = match (&p.edit, editing) {
            (Some(text), true) => text.clone(),
            _ => shown(fl),
        };
        let value_style = match (&fl.kind, editing) {
            (_, true) => Style::default().fg(t.fg).bg(t.input),
            (Kind::Toggle, _) if fl.value == "on" => Style::default().fg(t.good),
            (Kind::Toggle, _) => Style::default().fg(t.dim),
            (Kind::Choice(_), _) => Style::default().fg(t.teal),
            _ => Style::default().fg(t.fg),
        };
        let value_span = if value.is_empty() && !editing {
            let ph = match &fl.kind {
                Kind::Text { placeholder } => *placeholder,
                _ => "",
            };
            Span::styled(
                truncate(ph, value_w),
                t.ghost().add_modifier(Modifier::ITALIC),
            )
        } else if editing {
            Span::styled(pad(&truncate(&value, value_w), value_w), value_style)
        } else {
            Span::styled(truncate(&value, value_w), value_style)
        };
        if editing {
            cursor = Some((
                r.x + (label_w + 5) as u16 + value.width().min(value_w) as u16,
                r.y + lines.len() as u16,
            ));
        }
        lines.push(Line::from(vec![
            Span::styled(if on { " ▸ " } else { "   " }, Style::default().fg(t.brass)),
            Span::styled(
                pad(&truncate(&fl.label, label_w), label_w + 2),
                if on { t.accent() } else { t.muted() },
            ),
            value_span,
        ]));
        if on {
            let mut about = fl.about.clone();
            if fl.key.starts_with("connection:") {
                about.push_str(" · its key and model: /providers");
            }
            if fl.removable && p.edit.is_none() {
                about.push_str(" · d removes it");
            }
            lines.push(Line::from(Span::styled(
                format!("     {}", truncate(&about, w.saturating_sub(5))),
                t.ghost(),
            )));
        }
    }
    if rows.len() > top + room {
        lines.push(Line::from(Span::styled(
            format!("   ↓ {} more", rows.len() - top - room),
            t.ghost(),
        )));
    }
    // The foot: the question, or the last save, then the keys.
    let foot = (r.height as usize).saturating_sub(4);
    while lines.len() < foot {
        lines.push(Line::raw(""));
    }
    lines.truncate(foot);
    let keys: &[(&str, &str)] = match (&p.confirm, &p.edit) {
        (Some(Confirm::Raise { .. }), _) => &[("y", "raise it"), ("n esc", "keep it")],
        (Some(Confirm::Remove(_)), _) => &[("y", "remove it"), ("n esc", "keep it")],
        (None, Some(_)) => &[("⏎", "save"), ("esc", "drop it"), ("^u", "clear")],
        (None, None) => &[
            ("tab", "section"),
            ("↑↓", "setting"),
            ("⏎", "change"),
            ("d", "remove"),
            ("esc", "close"),
        ],
    };
    match (&p.confirm, &p.note) {
        (Some(c), _) => {
            // The question, then what's been spent (or what goes with it):
            // two lines, so neither is cut off.
            let q = c.question();
            let (ask, more) = q.split_once("? ").unwrap_or((&q, ""));
            lines.push(Line::from(Span::styled(
                format!(" {}", truncate(&format!("{ask}?"), w.saturating_sub(1))),
                Style::default().fg(t.warn).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(Span::styled(
                format!(" {}", truncate(more, w.saturating_sub(1))),
                Style::default().fg(t.fg),
            )));
            lines.push(Line::raw(""));
        }
        (None, Some(Ok(n))) => {
            lines.push(Line::from(Span::styled(
                format!(" ✓ {}", truncate(n, w.saturating_sub(3))),
                Style::default().fg(t.good),
            )));
            lines.push(Line::raw(""));
        }
        (None, Some(Err(n))) => {
            lines.push(Line::from(Span::styled(
                format!(" ✗ {}", truncate(n, w.saturating_sub(3))),
                Style::default().fg(t.bad),
            )));
            lines.push(Line::raw(""));
        }
        (None, None) => {
            lines.push(Line::from(Span::styled(
                truncate(
                    " Kept in ~/.reeve/settings.toml, over config.toml (which Reeve never rewrites).",
                    w,
                ),
                t.ghost(),
            )));
            lines.push(Line::raw(""));
        }
    }
    if p.confirm.is_none() {
        lines.push(Line::raw(""));
    }
    lines.push(Line::from(crate::board::hints(keys, t)));
    f.render_widget(Paragraph::new(lines), r);
    if let Some((x, y)) = cursor {
        f.set_cursor_position(Position::new(x, y));
    }
}
