//! Drawing `/appearance`: the theme picker (the screen behind it previews
//! the theme picked; see `run::wanted`), and the mouse and animate
//! toggles.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use reeve_app::appearance::AppearancePanel;

use crate::draw::{pad, truncate};
use crate::mouse::{self, Hit};
use crate::theme::Theme;

/// The panel's size: every row, the words around them, and a note.
pub fn size(p: &AppearancePanel) -> (u16, u16) {
    (92, p.rows() as u16 + 9)
}

pub fn draw(f: &mut Frame, r: Rect, p: &AppearancePanel, t: &Theme) {
    let w = r.width as usize;
    let mut lines = vec![Line::from(Span::styled(
        truncate(
            "The screen shows the pick. ⏎ uses it; esc puts back the one in use.",
            w,
        ),
        t.ghost(),
    ))];
    if let Some(fallback) = &p.fallback {
        lines.push(Line::from(Span::styled(
            truncate(&format!("! {fallback}"), w),
            Style::default().fg(t.warn),
        )));
    }
    lines.push(Line::raw(""));
    let row = |i: usize, mark: &str, label: &str, about: &str| {
        let on = i == p.sel;
        let bg = if on { t.input } else { t.panel };
        let st = |s: Style| s.bg(bg);
        let label_style = if on {
            Style::default().fg(t.amber).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(t.fg)
        };
        let used = 3 + 2 + 17;
        Line::from(vec![
            Span::styled(
                if on { " ▸ " } else { "   " },
                st(Style::default().fg(t.brass)),
            ),
            Span::styled(format!("{mark} "), st(Style::default().fg(t.teal))),
            Span::styled(pad(&truncate(label, 16), 17), st(label_style)),
            Span::styled(
                pad(
                    &truncate(about, w.saturating_sub(used)),
                    w.saturating_sub(used),
                ),
                st(t.muted()),
            ),
        ])
    };
    let first = lines.len();
    for (i, c) in p.choices.iter().enumerate() {
        let mark = if i == p.saved { "●" } else { "○" };
        lines.push(row(i, mark, &c.label, &c.about));
    }
    lines.push(Line::raw(""));
    let toggle = |on: bool| if on { "●" } else { "○" };
    let mouse_row = lines.len();
    lines.push(row(
        p.mouse_row(),
        toggle(p.mouse),
        if p.mouse { "mouse  on" } else { "mouse  off" },
        "m · off lets the terminal select text",
    ));
    lines.push(row(
        p.animate_row(),
        toggle(p.animate),
        if p.animate {
            "animate  on"
        } else {
            "animate  off"
        },
        "a · the approval pulse, the YOLO badge",
    ));
    // Each row picks itself; the toggles sit after a blank line.
    for i in 0..p.rows() {
        let line = if i < p.choices.len() {
            first + i
        } else {
            mouse_row + (i - p.choices.len())
        } as u16;
        if line < r.height {
            mouse::add(Rect::new(r.x, r.y + line, r.width, 1), Hit::Row(i));
        }
    }
    lines.push(Line::raw(""));
    match &p.note {
        Some(Ok(s)) => lines.push(Line::from(Span::styled(
            truncate(&format!("✓ saved: {s}"), w),
            Style::default().fg(t.good),
        ))),
        Some(Err(e)) => lines.push(Line::from(Span::styled(
            truncate(&format!("✗ {e}"), w),
            Style::default().fg(t.bad),
        ))),
        None => lines.push(Line::from(Span::styled(
            truncate(
                "Saved in ~/.reeve/settings.toml. Your own: ~/.reeve/themes/<name>.toml",
                w,
            ),
            t.ghost(),
        ))),
    }
    lines.push(Line::from(vec![
        Span::styled(" ↑↓ ", t.key()),
        Span::styled(" pick  ", t.muted()),
        Span::styled(" ⏎ ", t.key()),
        Span::styled(" use / flip  ", t.muted()),
        Span::styled(" m ", t.key()),
        Span::styled(" mouse  ", t.muted()),
        Span::styled(" a ", t.key()),
        Span::styled(" animate  ", t.muted()),
        Span::styled(" esc ", t.key()),
        Span::styled(" close", t.muted()),
    ]));
    f.render_widget(Paragraph::new(lines), r);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::Overlay;
    use crate::view::View;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use reeve_app::key::{KeyCode, KeyEvent, KeyModifiers};
    use reeve_app::ui::{Appearance, Look};

    fn text(v: &View, t: &Theme) -> String {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::draw::draw(f, v, t)).unwrap();
        let buf = term.backend().buffer().clone();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_picker_lists_every_theme_and_previews_the_pick() {
        let mut v = View::new(reeve_observer::HostInfo::default());
        v.appearance = Appearance {
            theme: "ink".into(),
            look: Look::Builtin("ink"),
            ..Appearance::default()
        };
        v.overlays
            .push(Overlay::Appearance(AppearancePanel::new(&v.appearance)));
        let mode = crate::theme::ColorMode::TrueColor;
        let mut shown = crate::run::Shown::new(&v, mode);
        assert_eq!(shown.theme, Theme::ink(), "opens on the theme in use");
        let s = text(&v, &shown.theme);
        for t in reeve_app::ui::THEMES {
            assert!(s.contains(t.label), "{}:\n{s}", t.label);
        }
        assert!(s.contains("mouse  on") && s.contains("animate  on"), "{s}");

        // Down twice: Light, and the screen shows it before it's saved.
        for _ in 0..2 {
            v.overlays
                .last_mut()
                .unwrap()
                .on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        }
        shown.update(&v);
        assert_eq!(shown.theme, Theme::light());
        // Esc: the panel closes and the theme in use comes back.
        v.overlays.pop();
        shown.update(&v);
        assert_eq!(shown.theme, Theme::ink());
    }

    #[test]
    fn a_fallback_is_said_on_the_panel() {
        let mut v = View::new(reeve_observer::HostInfo::default());
        v.appearance.note =
            Some("theme \"purple\" isn't one Reeve knows, so it shows as auto".into());
        v.overlays
            .push(Overlay::Appearance(AppearancePanel::new(&v.appearance)));
        let s = text(&v, &Theme::slate());
        assert!(s.contains("purple") && s.contains("shows as auto"), "{s}");
    }
}
