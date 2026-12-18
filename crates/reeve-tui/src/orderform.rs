//! Drawing the standing order form (its state and editing live in
//! `reeve_app::orderform`).

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use reeve_app::orderform::*;
use reeve_app::view::View;
use reeve_core::orders::{EXAMPLES, FINDING_KINDS, TOOL_GROUPS, finding_words};

use crate::draw::{pad, plain_wrap, truncate};
use crate::theme::Theme;

// ── drawing ─────────────────────────────────────────────────────────────────

const LABEL_W: usize = 19;
const SECTIONS: [&str; 5] = ["What", "When", "What it may do", "Limits", "After"];

/// The form over everything, with what it will do beside it.
pub fn draw(f: &mut Frame, area: Rect, form: &OrderForm, v: &View, t: &Theme) {
    let w = area.width.saturating_sub(4).min(150);
    let h = area.height.saturating_sub(2);
    let r = Rect {
        x: area.x + (area.width.saturating_sub(w)) / 2,
        y: area.y + 1,
        width: w,
        height: h,
    };
    f.render_widget(Clear, r);
    crate::board::shadow(f, r, t);
    crate::mouse::add(r, crate::mouse::Hit::Pane(crate::mouse::Pane::List));
    let title = if form.editing.is_some() {
        " edit a standing order "
    } else {
        " new standing order "
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(
            Style::default()
                .fg(t.mix(t.border, t.brass, 0.45))
                .bg(t.panel),
        )
        .title(Span::styled(
            title,
            Style::default().fg(t.fg).add_modifier(Modifier::BOLD),
        ))
        .style(Style::default().bg(t.panel));
    let inner = block.inner(r);
    f.render_widget(block, r);
    let inner = Rect {
        x: inner.x + 2,
        width: inner.width.saturating_sub(4),
        y: inner.y + 1,
        height: inner.height.saturating_sub(1),
    };
    if inner.height < 6 || inner.width < 40 {
        return;
    }
    // Footer: why it can't be saved yet (or what a second press does),
    // wrapped above the keys.
    let msg: Vec<Line<'static>> = match (&form.error, &form.note) {
        (Some(e), _) => plain_wrap(&format!("! {e}"), inner.width as usize)
            .into_iter()
            .take(3)
            .map(|l| Line::from(Span::styled(l, Style::default().fg(t.warn))))
            .collect(),
        (None, Some(n)) => plain_wrap(n, inner.width as usize)
            .into_iter()
            .take(3)
            .map(|l| Line::from(Span::styled(l, t.muted())))
            .collect(),
        _ => Vec::new(),
    };
    let foot_h = 1 + msg.len() as u16;
    let foot = Rect {
        y: inner.bottom().saturating_sub(foot_h),
        height: foot_h,
        ..inner
    };
    let keys = crate::board::hints(
        &[
            ("↑↓", "move"),
            ("←→", "choose"),
            ("space", "tick"),
            ("ctrl+s", "save"),
            ("esc", "cancel"),
        ],
        t,
    );
    let mut foot_lines = msg;
    foot_lines.push(Line::from(keys));
    f.render_widget(Paragraph::new(foot_lines), foot);
    let body = Rect {
        height: inner.height.saturating_sub(foot_h + 1),
        ..inner
    };
    // Side by side when there's room; else what it will do goes below.
    let wide = body.width >= 110;
    let (form_r, side_r) = if wide {
        let side_w = (body.width * 38 / 100).clamp(40, 56);
        (
            Rect {
                width: body.width - side_w - 3,
                ..body
            },
            Some(Rect {
                x: body.right() - side_w,
                width: side_w,
                ..body
            }),
        )
    } else {
        (body, None)
    };
    let (mut lines, focus_at, cursor) = form_lines(form, form_r.width as usize, t);
    let summary = plain(
        form,
        v,
        side_r.map_or(form_r.width, |s| s.width.saturating_sub(4)) as usize,
        t,
    );
    if side_r.is_none() {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            "What it will do",
            Style::default().fg(t.brass).add_modifier(Modifier::BOLD),
        )));
        lines.extend(summary.clone());
    }
    // Keep the focused field on screen, a little below the top. Below the
    // last field, narrow, is what it will do: scroll all the way to it.
    let h = form_r.height as usize;
    let last = form.fields().last() == Some(&form.focused());
    let bottom = lines.len().saturating_sub(h);
    let skip = if last && side_r.is_none() {
        bottom.min(focus_at)
    } else {
        focus_at.saturating_sub(h / 3).min(bottom)
    };
    let shown: Vec<Line> = lines.into_iter().skip(skip).take(h).collect();
    f.render_widget(Paragraph::new(shown), form_r);
    if let Some((row, col)) = cursor {
        if row >= skip && row < skip + h {
            f.set_cursor_position(Position::new(
                form_r.x + col as u16,
                form_r.y + (row - skip) as u16,
            ));
        }
    }
    if let Some(s) = side_r {
        let inside = crate::board::surface(f, s, t.inset, t.panel, t);
        let mut out = vec![
            Line::from(Span::styled(
                "What it will do",
                Style::default().fg(t.brass).add_modifier(Modifier::BOLD),
            )),
            Line::raw(""),
        ];
        out.extend(summary);
        f.render_widget(Paragraph::new(out), inside);
    }
}

/// The form's rows, the row the focused field starts on, and where the
/// cursor goes (row, column) when a text field has the focus.
fn form_lines(
    form: &OrderForm,
    width: usize,
    t: &Theme,
) -> (Vec<Line<'static>>, usize, Option<(usize, usize)>) {
    let val_w = width.saturating_sub(LABEL_W + 1).max(10);
    let fields = form.fields();
    let focused = form.focused();
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut focus_at = 0;
    let mut cursor = None;
    let mut section = usize::MAX;
    for f in fields {
        if f.section() != section {
            section = f.section();
            if !out.is_empty() {
                out.push(Line::raw(""));
            }
            out.push(Line::from(vec![
                Span::styled(
                    format!("{}  ", section + 1),
                    Style::default().fg(t.faint).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    SECTIONS[section],
                    Style::default().fg(t.brass).add_modifier(Modifier::BOLD),
                ),
            ]));
        }
        let on = f == focused;
        if on {
            focus_at = out.len();
        }
        let label = Span::styled(
            pad(
                &format!("{}{}", if on { "▸ " } else { "  " }, f.label()),
                LABEL_W,
            ),
            if on {
                Style::default().fg(t.fg).add_modifier(Modifier::BOLD)
            } else {
                t.muted()
            },
        );
        let blank = || Span::raw(" ".repeat(LABEL_W));
        match f.kind() {
            Kind::Line | Kind::Block => {
                let text = form.text(f).cloned().unwrap_or_default();
                let bg = if on { t.input } else { t.panel };
                let placeholder = text.s.is_empty() && !on;
                let mut rows = if placeholder {
                    plain_wrap(example(f), val_w.saturating_sub(2))
                } else {
                    edit_rows(&text.s, val_w.saturating_sub(2))
                        .into_iter()
                        .map(|(_, r)| r)
                        .collect()
                };
                let min = match (f.kind(), on) {
                    (Kind::Block, true) => 3,
                    _ => 1,
                };
                while rows.len() < min {
                    rows.push(String::new());
                }
                for (i, row) in rows.iter().enumerate() {
                    let shown = if placeholder {
                        Span::styled(
                            format!(" {}", pad(row, val_w.saturating_sub(1))),
                            t.ghost().bg(bg),
                        )
                    } else {
                        Span::styled(
                            format!(" {}", pad(row, val_w.saturating_sub(1))),
                            t.text().bg(bg),
                        )
                    };
                    out.push(Line::from(vec![
                        if i == 0 { label.clone() } else { blank() },
                        shown,
                    ]));
                }
                if on {
                    let (r, c) = edit_cursor(&text.s, text.cur, val_w.saturating_sub(2));
                    cursor = Some((focus_at + r, LABEL_W + 1 + c));
                }
            }
            Kind::Choice => {
                let (opts, sel): (Vec<String>, usize) = match f {
                    Field::Start => (
                        std::iter::once("blank".to_string())
                            .chain(EXAMPLES.iter().map(|(id, text)| {
                                reeve_core::orders::parse(id, text)
                                    .map_or((*id).to_string(), |o| o.name)
                            }))
                            .collect(),
                        form.start,
                    ),
                    Field::When => (WHEN.iter().map(|s| (*s).to_string()).collect(), form.when),
                    Field::Repeat => (
                        REPEAT.iter().map(|s| (*s).to_string()).collect(),
                        form.repeat,
                    ),
                    Field::Day => (DAYS.iter().map(|d| d.1.to_string()).collect(), form.day),
                    Field::Severity => (
                        SEVERITY.iter().map(|s| format!("{s} or worse")).collect(),
                        form.severity,
                    ),
                    Field::Tier => (TIERS.iter().map(|x| x.1.to_string()).collect(), form.tier),
                    Field::Notify => (
                        NOTIFY.iter().map(|x| x.1.to_string()).collect(),
                        form.notify,
                    ),
                    _ => (Vec::new(), 0),
                };
                // The options as pills, wrapped to the width; the chosen one lit.
                let mut row: Vec<Span<'static>> = vec![label.clone()];
                let mut used = LABEL_W;
                for (i, o) in opts.iter().enumerate() {
                    let wd = o.width() + 3;
                    if used + wd > width && used > LABEL_W {
                        out.push(Line::from(std::mem::take(&mut row)));
                        row.push(blank());
                        used = LABEL_W;
                    }
                    row.push(Span::styled(
                        format!(" {o} "),
                        if i == sel {
                            if on { t.key() } else { t.pill(t.fg) }
                        } else {
                            Style::default().fg(t.faint)
                        },
                    ));
                    row.push(Span::raw(" "));
                    used += wd;
                }
                if on {
                    row.push(Span::styled(" ←→", t.ghost()));
                }
                out.push(Line::from(row));
            }
            Kind::Check => {
                let (text, ticked) = match f {
                    Field::Kind(i) => (FINDING_KINDS[i].1.to_string(), form.kinds[i]),
                    Field::Tool(i) => (TOOL_GROUPS[i].0.to_string(), form.tools[i]),
                    _ => (
                        if form.enabled { "on" } else { "off, for now" }.to_string(),
                        form.enabled,
                    ),
                };
                let bg = if on { t.input } else { t.panel };
                out.push(Line::from(vec![
                    label.clone(),
                    Span::styled(
                        if ticked { " [✓] " } else { " [ ] " },
                        Style::default()
                            .fg(if ticked { t.good } else { t.faint })
                            .bg(bg),
                    ),
                    Span::styled(
                        pad(&text, val_w.saturating_sub(6)),
                        (if ticked { t.text() } else { t.muted() }).bg(bg),
                    ),
                ]));
            }
        }
        let help = f.help(form.repeat);
        if !help.is_empty() {
            // The focused field's help reads a shade brighter.
            for l in plain_wrap(help, val_w) {
                out.push(Line::from(vec![
                    blank(),
                    Span::styled(l, if on { t.muted() } else { t.ghost() }),
                ]));
            }
        }
    }
    (out, focus_at, cursor)
}

/// A text field's rows, wrapped at spaces where it can, each with the
/// byte it starts at. Rows keep their trailing space so every byte of the
/// text is on exactly one row.
fn edit_rows(text: &str, width: usize) -> Vec<(usize, String)> {
    let width = width.max(2);
    let mut out = Vec::new();
    let mut start = 0;
    for para in text.split('\n') {
        let mut at = 0;
        loop {
            let rest = &para[at..];
            let mut used = 0;
            let mut fit = rest.len();
            let mut space = None;
            for (i, ch) in rest.char_indices() {
                let cw = ch.width().unwrap_or(0);
                if used + cw > width {
                    fit = i;
                    break;
                }
                used += cw;
                if ch == ' ' {
                    space = Some(i + 1);
                }
            }
            if fit == rest.len() {
                out.push((start + at, rest.to_string()));
                break;
            }
            let cut = space.filter(|&s| s > 0).unwrap_or(fit.max(1));
            out.push((start + at, rest[..cut].to_string()));
            at += cut;
        }
        start += para.len() + 1;
    }
    out
}

/// Row and column of byte `cur` under [`edit_rows`].
fn edit_cursor(text: &str, cur: usize, width: usize) -> (usize, usize) {
    let rows = edit_rows(text, width);
    let row = rows.iter().rposition(|(s, _)| *s <= cur).unwrap_or(0);
    let (s, _) = &rows[row];
    (row, text[*s..cur].width())
}

/// What an empty field could hold.
fn example(f: Field) -> &'static str {
    match f {
        Field::Name => "Keep the journal small",
        Field::Task => {
            "If the journal uses more than 1 GB, vacuum it to 1 GB and say how much was freed."
        }
        Field::Custom => "unit-failed:bluetooth*",
        Field::Commands => "sudo journalctl --vacuum-size=*",
        Field::Paths => "~/.cache/thumbnails/**",
        _ => "",
    }
}

/// The order in plain words: when, what, what it may change, what it
/// spends, and what to fix before saving.
fn plain(form: &OrderForm, v: &View, w: usize, t: &Theme) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = Vec::new();
    let para = |out: &mut Vec<Line<'static>>, text: String, style: Style| {
        for l in plain_wrap(&text, w) {
            out.push(Line::from(Span::styled(l, style)));
        }
    };
    let name = form.name.s.trim();
    if !name.is_empty() {
        para(
            &mut out,
            name.to_string(),
            Style::default().fg(t.fg).add_modifier(Modifier::BOLD),
        );
    }
    // When.
    let schedule = match form.repeat {
        0 => format!("every day at {}", form.time.s.trim()),
        1 => format!("every {} at {}", DAYS[form.day].1, form.time.s.trim()),
        2 => match form.every.s.trim() {
            "1" => "every hour".to_string(),
            n => format!("every {n} hours"),
        },
        _ => format!("every {} minutes", form.every.s.trim()),
    };
    let mut patterns: Vec<String> = FINDING_KINDS
        .iter()
        .zip(&form.kinds)
        .filter(|(_, on)| **on)
        .map(|((k, _), _)| (*k).to_string())
        .collect();
    patterns.extend(form.custom.lines());
    let finds = finding_words(&patterns);
    let when = match (form.when, finds.is_empty()) {
        (0, _) => format!("Runs {schedule}."),
        (1, true) => "Runs when reeved finds… (tick something).".to_string(),
        (1, false) => format!(
            "Runs when reeved finds that {finds} ({} or worse).",
            SEVERITY[form.severity]
        ),
        (_, true) => format!("Runs {schedule}, and when reeved finds… (tick something)."),
        (_, false) => format!(
            "Runs {schedule}, and when reeved finds that {finds} ({} or worse).",
            SEVERITY[form.severity]
        ),
    };
    para(&mut out, when, t.text());
    out.push(Line::raw(""));
    // What.
    if form.task.s.trim().is_empty() {
        para(
            &mut out,
            "Reeve will do what you write under “what to do”.".into(),
            t.muted(),
        );
    } else {
        para(&mut out, "Reeve will:".into(), t.muted());
        for l in form.task.s.trim().lines().take(8) {
            for row in plain_wrap(l, w.saturating_sub(2)) {
                out.push(Line::from(vec![
                    Span::styled("▎ ", Style::default().fg(t.border)),
                    Span::styled(row, t.text()),
                ]));
            }
        }
    }
    out.push(Line::raw(""));
    // What it may change.
    let tier = TIERS[form.tier];
    if form.tier == 0 {
        para(
            &mut out,
            "It only looks and reports: it can't change anything.".into(),
            t.text(),
        );
    } else {
        let commands = form.commands.lines();
        let paths = form.paths.lines();
        let (code, what) = tier.1.split_once(' ').unwrap_or((tier.1, ""));
        para(
            &mut out,
            format!("It may change things up to {code} ({what}), and only:"),
            t.text(),
        );
        let item = |out: &mut Vec<Line<'static>>, lead: &str, what: &str| {
            out.push(Line::from(vec![
                Span::styled(format!("  · {lead}"), t.muted()),
                Span::styled(
                    truncate(what, w.saturating_sub(lead.width() + 4)),
                    Style::default().fg(t.code),
                ),
            ]));
        };
        for c in &commands {
            item(&mut out, "running ", c);
        }
        for p in &paths {
            item(&mut out, "files in ", p);
        }
        if commands.is_empty() && paths.is_empty() {
            out.push(Line::from(Span::styled(
                "  · (no commands or files listed yet)",
                t.ghost(),
            )));
        }
        let groups: Vec<&str> = TOOL_GROUPS
            .iter()
            .zip(&form.tools)
            .filter(|(_, on)| **on)
            .map(|((g, _), _)| *g)
            .collect();
        if !groups.is_empty() {
            let text = format!("with tools to {}", groups.join(" · "));
            for (i, row) in plain_wrap(&text, w.saturating_sub(4))
                .into_iter()
                .enumerate()
            {
                out.push(Line::from(vec![
                    Span::styled(if i == 0 { "  · " } else { "    " }, t.muted()),
                    Span::styled(row, t.muted()),
                ]));
            }
        }
        para(
            &mut out,
            "Anything outside that is refused and waits for you as a proposal.".into(),
            t.muted(),
        );
    }
    out.push(Line::raw(""));
    // What it spends, and when it tells you.
    para(
        &mut out,
        format!(
            "It spends at most ${} a run{}, runs at most {} time{} a day, {} hour{} apart.",
            form.per_run.s.trim(),
            match (
                form.per_run.s.trim().parse::<f64>(),
                form.per_day.s.trim().parse::<u32>(),
            ) {
                (Ok(r), Ok(n)) if n > 1 => format!(" (${:.2} a day at most)", r * f64::from(n)),
                _ => String::new(),
            },
            form.per_day.s.trim(),
            if form.per_day.s.trim() == "1" {
                ""
            } else {
                "s"
            },
            form.between.s.trim(),
            if form.between.s.trim() == "1" {
                ""
            } else {
                "s"
            },
        ),
        t.text(),
    );
    para(
        &mut out,
        format!(
            "It tells you {}.",
            match form.notify {
                0 => "only when it needs you",
                1 => "after every run",
                _ => "when it starts and after each run",
            }
        ),
        t.text(),
    );
    para(
        &mut out,
        if form.enabled {
            "It's on: reeved runs it when it's due.".into()
        } else {
            "It starts off: space in Orders turns it on.".into()
        },
        t.muted(),
    );
    // Matches now, and what to fix.
    out.push(Line::raw(""));
    // ✓ good, ○ still to do, ! worth knowing.
    let mut notes: Vec<(char, String)> = Vec::new();
    match form.order() {
        Ok(o) => {
            let matching = v.findings.iter().filter(|x| o.wants(x)).count();
            if form.when != 0 {
                notes.push((
                    '✓',
                    format!(
                        "matches {matching} open finding{} right now",
                        if matching == 1 { "" } else { "s" }
                    ),
                ));
            }
            if let Some(w) = o.pace_warning() {
                notes.push((
                    '!',
                    format!("{w}: raise runs a day or shorten between runs"),
                ));
            }
            notes.push(('✓', "ready to save (ctrl+s)".into()));
        }
        Err((_, why)) => notes.push(('○', format!("still to do: {why}"))),
    }
    if form.tier > 0 && form.commands.lines().is_empty() && form.paths.lines().is_empty() {
        notes.push((
            '○',
            "it can't change anything yet: list the commands or files it may change".into(),
        ));
    }
    if form.tier > 0 && form.commands.lines().iter().any(|c| c.starts_with("sudo ")) {
        notes.push((
            '!',
            "sudo needs a sudoers rule, since nobody's there to type a password: after saving, s in Orders shows the lines".into(),
        ));
    }
    if !v.observer_alive {
        notes.push((
            '!',
            "reeved isn't running: orders only run while it is (/observer)".into(),
        ));
    }
    for (icon, text) in notes {
        let c = match icon {
            '✓' => t.good,
            '○' => t.faint,
            _ => t.warn,
        };
        for (i, row) in plain_wrap(&text, w.saturating_sub(2))
            .into_iter()
            .enumerate()
        {
            out.push(Line::from(vec![
                Span::styled(
                    if i == 0 {
                        format!("{icon} ")
                    } else {
                        "  ".into()
                    },
                    Style::default().fg(c),
                ),
                Span::styled(row, t.muted()),
            ]));
        }
    }
    let id = form
        .editing
        .clone()
        .unwrap_or_else(|| slug(if name.is_empty() { "order" } else { name }));
    out.push(Line::raw(""));
    para(
        &mut out,
        format!("Saves to ~/.reeve/orders/{id}.toml"),
        t.ghost(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_wraps_at_spaces_and_the_cursor_follows() {
        let text = "tidy the cache\nthen report";
        let rows: Vec<String> = edit_rows(text, 10).into_iter().map(|(_, r)| r).collect();
        assert_eq!(rows, ["tidy the ", "cache", "then ", "report"]);
        assert_eq!(edit_cursor(text, 0, 10), (0, 0));
        assert_eq!(edit_cursor(text, 9, 10), (1, 0));
        assert_eq!(edit_cursor(text, 14, 10), (1, 5));
        assert_eq!(edit_cursor(text, 15, 10), (2, 0));
        assert_eq!(edit_cursor(text, text.len(), 10), (3, 6));
        // A word longer than the row breaks where it must.
        let long = "abcdefghijklmnop";
        assert_eq!(edit_rows(long, 10).len(), 2);
        assert_eq!(edit_cursor(long, 10, 10), (1, 0));
        assert_eq!(edit_rows("", 10), [(0, String::new())]);
    }

    #[test]
    fn the_form_draws_at_any_size() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let v = View::new(reeve_observer::HostInfo::default());
        let mut f = OrderForm::new();
        f.start_from(1);
        for (w, h) in [(160u16, 44u16), (100, 30), (60, 20), (30, 8)] {
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            term.draw(|fr| draw(fr, fr.area(), &f, &v, &Theme::slate()))
                .unwrap();
        }
        let mut term = Terminal::new(TestBackend::new(160, 44)).unwrap();
        term.draw(|fr| draw(fr, fr.area(), &f, &v, &Theme::slate()))
            .unwrap();
        let buf = term.backend().buffer().clone();
        let s: String = (0..44)
            .map(|y| (0..160).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
            .collect();
        for needle in [
            "new standing order",
            "What it will do",
            "1  What",
            "2  When",
            "ctrl+s",
        ] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
    }
}
