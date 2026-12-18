//! Drawing `/settings`'s Appearance section (`/appearance` opens it
//! there): the theme picker (the screen behind it previews the theme
//! picked; see `run::wanted`), and the mouse and animate toggles.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use reeve_app::appearance::AppearancePanel;

use crate::draw::{pad, truncate};
use crate::mouse::{self, Hit};
use crate::theme::Theme;

/// Draw the section into `r`, under the form's section tabs.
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
    // Lines that are always drawn: the words above, the blank lines, the
    // two toggles, the note and the key hints. The themes get the rest, as
    // a window that keeps the pick in view, so a long ~/.reeve/themes never
    // pushes the toggles or the hints off the panel.
    let fixed = lines.len() + 1 + 2 + 1 + 1 + 1;
    let n = p.choices.len();
    let (top, shown) = window(n, p.sel, (r.height as usize).saturating_sub(fixed));
    if top > 0 {
        // The blank line above the themes says what's above.
        lines.pop();
        lines.push(Line::from(Span::styled(
            truncate(&format!("   ↑ {top} more"), w),
            t.ghost(),
        )));
    }
    let first = lines.len();
    for i in top..top + shown {
        let c = &p.choices[i];
        let mark = if i == p.saved { "●" } else { "○" };
        lines.push(row(i, mark, &c.label, &c.about));
    }
    let below = n - top - shown;
    if below > 0 {
        lines.push(Line::from(Span::styled(
            truncate(&format!("   ↓ {below} more"), w),
            t.ghost(),
        )));
    } else {
        lines.push(Line::raw(""));
    }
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
    for i in (top..top + shown).chain(n..p.rows()) {
        let line = if i < n {
            first + (i - top)
        } else {
            mouse_row + (i - n)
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
    lines.push(Line::from(crate::board::hints(
        &[
            ("tab", "section"),
            ("↑↓", "pick"),
            ("⏎", "use"),
            ("m a", "mouse, animate"),
            ("esc", "close"),
        ],
        t,
    )));
    f.render_widget(Paragraph::new(lines), r);
}

/// `/settings` on its Appearance section, as `/appearance` opens it (for
/// tests and the docs' pictures).
#[cfg(test)]
pub(crate) fn form(v: &reeve_app::view::View) -> reeve_app::overlay::Overlay {
    use reeve_app::settings::{Section, SettingsPanel, fields};
    let mut p = SettingsPanel::new(fields(&reeve_core::config::Config::default()))
        .with_appearance(&v.appearance);
    p.show(Section::Appearance);
    reeve_app::overlay::Overlay::Settings(Box::new(p))
}

/// The Appearance picker of the form on top.
#[cfg(test)]
pub(crate) fn picker(v: &mut reeve_app::view::View) -> &mut AppearancePanel {
    match v.overlays.last_mut() {
        Some(reeve_app::overlay::Overlay::Settings(p)) => {
            p.appearance.as_mut().expect("the picker is there")
        }
        _ => panic!("no panel"),
    }
}

/// Which themes fit in `room` lines: the first one shown and how many.
/// The pick stays in view; on a toggle, the last themes show, next to it.
fn window(n: usize, sel: usize, room: usize) -> (usize, usize) {
    if n <= room {
        return (0, n);
    }
    let shown = room.max(1);
    let top = if sel < n {
        sel.saturating_sub(shown / 2).min(n - shown)
    } else {
        n - shown
    };
    (top, shown)
}

#[cfg(test)]
mod tests {
    use super::*;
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
        v.overlays.push(form(&v));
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
        v.overlays.push(form(&v));
        let s = text(&v, &Theme::slate());
        assert!(s.contains("purple") && s.contains("shows as auto"), "{s}");
    }

    /// Twelve themes of one's own, at 80x24: the toggles and the hints stay
    /// on the panel, and the pick, wherever it goes, is drawn and can be
    /// clicked.
    fn many_customs() -> View {
        let mut v = View::new(reeve_observer::HostInfo::default());
        for c in 'a'..='l' {
            v.appearance.choices.push(reeve_app::ui::Choice {
                id: format!("custom:{c}"),
                label: format!("theme-{c}"),
                about: format!("~/.reeve/themes/{c}.toml"),
                look: Look::Auto,
            });
        }
        v.overlays.push(form(&v));
        v
    }

    fn small(v: &View) -> Vec<String> {
        crate::mouse::clear();
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| crate::draw::draw(f, v, &Theme::slate()))
            .unwrap();
        let buf = term.backend().buffer().clone();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect()
    }

    fn panel(v: &mut View) -> &mut AppearancePanel {
        picker(v)
    }

    /// The row the pick is drawn on, and what a click there picks.
    fn picked(lines: &[String]) -> (usize, Option<Hit>) {
        let y = lines
            .iter()
            .position(|l| l.contains(" ▸ "))
            .expect("the pick is drawn");
        let x = lines[y].chars().position(|c| c == '▸').unwrap() as u16;
        (y, crate::mouse::at(x, y as u16))
    }

    #[test]
    fn a_long_theme_list_scrolls_and_keeps_the_toggles() {
        let mut v = many_customs();
        assert_eq!(panel(&mut v).rows(), 21);
        let all = small(&v).join("\n");
        for want in [
            "mouse  on",
            "animate  on",
            "↓ 12 more",
            " esc ",
            "settings.toml",
        ] {
            assert!(all.contains(want), "{want}:\n{all}");
        }
        assert!(!all.contains("↑ "), "the top is shown:\n{all}");

        // Down through every row: the pick is always drawn, and a click on
        // it picks it.
        for i in 0..21 {
            panel(&mut v).sel = i;
            let lines = small(&v);
            let (_, hit) = picked(&lines);
            assert_eq!(hit, Some(Hit::Row(i)), "row {i}:\n{}", lines.join("\n"));
            let all = lines.join("\n");
            assert!(all.contains("animate  ") && all.contains(" esc "), "{all}");
        }

        // End: on animate, the last theme just above, and more above it.
        v.overlays
            .last_mut()
            .unwrap()
            .on_key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        let lines = small(&v);
        let all = lines.join("\n");
        let (y, _) = picked(&lines);
        assert!(lines[y].contains("animate  on"), "{all}");
        assert!(
            all.contains("theme-l") && all.contains("↑ 12 more"),
            "{all}"
        );
        assert!(
            !lines.iter().any(|l| l.contains('↓') && l.contains("more")),
            "nothing below: {all}"
        );
    }

    #[test]
    fn the_window_keeps_the_pick_in_view() {
        assert_eq!(window(7, 3, 10), (0, 7), "all fit");
        assert_eq!(window(19, 0, 10), (0, 10));
        assert_eq!(window(19, 9, 10), (4, 10), "the pick in the middle");
        assert_eq!(window(19, 18, 10), (9, 10), "the last");
        assert_eq!(window(19, 20, 10), (9, 10), "a toggle: the last themes");
        assert_eq!(window(19, 5, 0), (5, 1), "no room: the pick alone");
        for sel in 0..19 {
            let (top, shown) = window(19, sel, 6);
            assert!(top <= sel && sel < top + shown, "{sel}");
        }
    }
}
