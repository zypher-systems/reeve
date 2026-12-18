//! The frame: a top line, the board (or the chat, or an open tile under a
//! strip of the others), and the composer. Floating panels (providers,
//! the model picker, ⌃K) draw over everything.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::board;
use crate::mouse::{self, Hit, Pane};
use crate::theme::Theme;
use crate::view::{Screen, Tile, View};

pub(crate) const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Draw one frame.
pub fn draw(f: &mut Frame, v: &View, t: &Theme) {
    let area = f.area();
    mouse::clear();
    f.render_widget(Block::default().style(Style::default().bg(t.bg)), area);
    let a = board::areas(area, v);
    board::top_bar(f, a.top, v, t);
    if a.strip.height > 0 {
        board::strip(f, a.strip, v, t);
        for (tile, r) in board::strip_rects(a.strip) {
            mouse::add(r, Hit::Tile(tile));
        }
    }
    let screen = v.screen();
    match screen {
        Screen::Board => {
            board::board(f, a.main, v, t);
            for (tile, r) in board::tile_rects(a.main) {
                mouse::add(r, Hit::Tile(tile));
            }
        }
        Screen::Chat => {
            mouse::add(a.main, Hit::Pane(Pane::Chat));
            let inner = board::surface(f, a.main, t.panel, t.bg, t);
            crate::ledger::draw(f, inner, v, t);
        }
        Screen::Tile(tile) => {
            let inner = board::surface(f, a.main, t.panel, t.bg, t);
            crate::screens::draw(f, inner, v, t, tile);
        }
    }
    match (&v.approval, screen) {
        (Some(p), Screen::Chat) => crate::cards::draw_approval(f, a.composer, v, p, t),
        _ => {
            board::composer(f, a.composer, v, t);
            crate::panels::draw_palette(f, a.composer, v, t);
        }
    }
    crate::panels::draw_overlay(f, v, t);
    if let Some(p) = &v.pager {
        crate::pager::draw(f, p, t);
    }
    // Every key drawn as a key is a button (see `crate::mouse`).
    mouse::find_keys(f.buffer_mut(), t.key());
}

/// The tile a click at (`column`, `row`) lands on: a board tile, or a mini
/// tile in the strip.
pub fn click(area: Rect, v: &View, column: u16, row: u16) -> Option<Tile> {
    let a = board::areas(area, v);
    let at = Position::new(column, row);
    let rects = if v.screen() == Screen::Board {
        board::tile_rects(a.main)
    } else {
        board::strip_rects(a.strip)
    };
    rects
        .into_iter()
        .find(|(_, r)| r.contains(at))
        .map(|(tile, _)| tile)
}

// ── floating panels ─────────────────────────────────────────────────────────

pub(crate) fn panel<'a>(title: &'a str, t: &Theme, hot: bool) -> Block<'a> {
    let edge = if hot {
        t.mix(t.border, t.brass, 0.45)
    } else {
        t.border
    };
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(edge).bg(t.panel))
        .title(Line::from(vec![Span::styled(
            format!(" {title} "),
            Style::default().fg(t.fg).add_modifier(Modifier::BOLD),
        )]))
        .style(Style::default().bg(t.panel))
}

pub(crate) fn system_lines(v: &View, t: &Theme, w: usize) -> Vec<Line<'static>> {
    let s = &v.snap;
    let label_w = s
        .disks
        .iter()
        .map(|d| d.mount.width())
        .max()
        .unwrap_or(0)
        .clamp(4, 10);
    let lbl = |x: &str| Span::styled(pad(x, label_w + 1), t.muted());
    let value_w = 11;
    let bar_w = w.saturating_sub(label_w + 1 + value_w + 1).max(4);
    let mut out = Vec::new();

    // CPU: a two-row braille area chart of the last minutes.
    let cpu_now = s
        .cpu_pct
        .map_or("  …".to_string(), |c| format!("{c:>3.0}%"));
    let hist: Vec<f32> = v.cpu_hist.iter().copied().collect();
    let chart = braille(&hist, 100.0, bar_w, 2, t);
    for (i, row) in chart.into_iter().enumerate() {
        let mut spans = vec![lbl(if i == 0 { "cpu" } else { "" })];
        spans.extend(row);
        if i == 0 {
            spans.push(Span::styled(
                format!(" {cpu_now}"),
                Style::default().fg(t.level(f64::from(s.cpu_pct.unwrap_or(0.0)) / 100.0)),
            ));
        } else {
            spans.push(Span::styled(format!(" {:.2}", s.load[0]), t.ghost()));
        }
        out.push(Line::from(spans));
    }

    if s.mem_total > 0 {
        let r = s.mem_used as f64 / s.mem_total as f64;
        let mut spans = vec![lbl("mem")];
        spans.extend(board::meter(r, bar_w, board::level(r, t), t));
        spans.push(Span::styled(
            format!(" {}/{}", gib(s.mem_used), gib(s.mem_total)),
            t.muted(),
        ));
        out.push(Line::from(spans));
    }
    if s.swap_total > 0 {
        let r = s.swap_used as f64 / s.swap_total as f64;
        let mut spans = vec![lbl("swap")];
        spans.extend(board::meter(r, bar_w, board::level(r, t), t));
        spans.push(Span::styled(
            format!(" {}/{}", gib(s.swap_used), gib(s.swap_total)),
            t.ghost(),
        ));
        out.push(Line::from(spans));
    }
    for d in &s.disks {
        let r = d.ratio();
        let mut spans = vec![lbl(&truncate(&d.mount, label_w))];
        spans.extend(board::meter(r, bar_w, board::level(r, t), t));
        spans.push(Span::styled(
            format!(" {:>3.0}%", r * 100.0),
            Style::default().fg(t.level(r)),
        ));
        spans.push(Span::styled(format!(" {}", gib(d.avail)), t.ghost()));
        if r >= 0.9 {
            spans.push(Span::styled(" ⚠", Style::default().fg(t.bad)));
        }
        out.push(Line::from(spans));
    }

    let mut facts = vec![lbl(if s.temp_c.is_some() { "temp" } else { "net" })];
    if let Some(temp) = s.temp_c {
        let r = f64::from(temp) / 100.0;
        facts.push(Span::styled(
            format!("{temp:.0}°C"),
            Style::default().fg(t.level(r)),
        ));
        facts.push(Span::styled("  ", t.ghost()));
    }
    if let (Some(rx), Some(tx)) = (s.net_rx_bps, s.net_tx_bps) {
        facts.push(Span::styled("↓", Style::default().fg(t.teal)));
        facts.push(Span::styled(format!("{} ", rate(rx)), t.muted()));
        facts.push(Span::styled("↑", Style::default().fg(t.brass)));
        facts.push(Span::styled(rate(tx), t.muted()));
    }
    if let Some(b) = &s.battery {
        let b = reeve_app::vitals::battery(b);
        facts.push(Span::styled(format!("  {}", b.short), t.muted()));
    }
    out.push(Line::from(facts));

    let units = match &v.failed {
        None => vec![lbl("units"), Span::styled("checking…", t.ghost())],
        Some(f) if f.is_empty() => vec![
            lbl("units"),
            Span::styled("✓ ", Style::default().fg(t.good)),
            Span::styled("all healthy", t.muted()),
        ],
        Some(f) => {
            let names = truncate(&f.join(", "), w.saturating_sub(label_w + 12));
            vec![
                lbl("units"),
                Span::styled(
                    format!("✗ {} failed ", f.len()),
                    Style::default().fg(t.bad).add_modifier(Modifier::BOLD),
                ),
                Span::styled(names, t.muted()),
            ]
        }
    };
    out.push(Line::from(units));
    out
}

// ── little instruments ──────────────────────────────────────────────────────

/// A braille area chart: 2 samples per cell, 4 levels per row. Newest at
/// the right; rows shade from the accent (bottom) to violet (top).
pub(crate) fn braille(
    data: &[f32],
    max: f32,
    width: usize,
    height: usize,
    t: &Theme,
) -> Vec<Vec<Span<'static>>> {
    const LEFT: [u32; 4] = [0x01, 0x02, 0x04, 0x40];
    const RIGHT: [u32; 4] = [0x08, 0x10, 0x20, 0x80];
    let levels = height * 4;
    let take = (width * 2).min(data.len());
    let tail = &data[data.len() - take..];
    let pad_cols = width * 2 - take;
    let level = |i: usize| -> usize {
        if i < pad_cols {
            return 0;
        }
        let v = tail[i - pad_cols];
        let l = (v / max * levels as f32).round() as usize;
        // Any activity at all shows one dot.
        if v > 0.5 { l.max(1) } else { l }.min(levels)
    };
    (0..height)
        .map(|row| {
            let c = t.gradient(
                &[t.violet, t.brass],
                row as f32 / (height.max(2) - 1) as f32,
            );
            (0..width)
                .map(|col| {
                    let (a, b) = (level(col * 2), level(col * 2 + 1));
                    let mut bits = 0x2800;
                    for k in 0..4 {
                        // Level of this dot counted from the chart's bottom.
                        let dot = (height - 1 - row) * 4 + (4 - k);
                        if a >= dot {
                            bits |= LEFT[k];
                        }
                        if b >= dot {
                            bits |= RIGHT[k];
                        }
                    }
                    let ch = char::from_u32(bits).unwrap_or(' ');
                    let style = if bits == 0x2800 {
                        Style::default().fg(t.faint)
                    } else {
                        Style::default().fg(c)
                    };
                    Span::styled(ch.to_string(), style)
                })
                .collect()
        })
        .collect()
}

// ── text ────────────────────────────────────────────────────────────────────

/// Markdown, the parts a chat reply uses: headings, bullets, quotes, rules,
/// fenced code, pipe tables, `inline code`, and **bold**.
pub(crate) fn markdown(text: &str, width: usize, t: &Theme) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut in_code = false;
    let all: Vec<&str> = text.lines().collect();
    let mut at = 0;
    while at < all.len() {
        let raw = all[at];
        at += 1;
        let line = raw.trim_end();
        // The window parses tables with the same rules (one set of fixtures).
        if !in_code {
            if let Some((tbl, next)) = reeve_app::markdown::table(&all, at - 1) {
                out.extend(table(&tbl, width, t));
                at = next;
                continue;
            }
        }
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            if in_code {
                let lang = line.trim_start().trim_start_matches('`').trim();
                out.push(Line::from(Span::styled(
                    format!("╭─ {}", if lang.is_empty() { "code" } else { lang }),
                    t.ghost(),
                )));
            } else {
                out.push(Line::from(Span::styled("╰─", t.ghost())));
            }
            continue;
        }
        if in_code {
            for row in char_wrap(line, width.saturating_sub(2)) {
                out.push(Line::from(vec![
                    Span::styled("│ ", t.ghost()),
                    Span::styled(row, Style::default().fg(t.code).bg(t.code_bg)),
                ]));
            }
            continue;
        }
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if trimmed.is_empty() {
            out.push(Line::raw(""));
        } else if let Some(h) = trimmed.strip_prefix('#') {
            let h = h.trim_start_matches('#').trim();
            let style = Style::default().fg(t.brass).add_modifier(Modifier::BOLD);
            for l in wrap_spans(vec![Span::styled(h.to_string(), style)], width, "", "") {
                out.push(l);
            }
        } else if trimmed == "---" || trimmed == "***" {
            out.push(Line::from(Span::styled(
                "─".repeat(width.min(40)),
                t.ghost(),
            )));
        } else if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let lead = format!("{}• ", " ".repeat(indent.min(6)));
            let hang = " ".repeat(lead.width());
            let mut lines = wrap_spans(inline(rest, t), width, &lead, &hang);
            if let Some(first) = lines.first_mut() {
                if let Some(s) = first.spans.first_mut() {
                    s.style = Style::default().fg(t.teal);
                }
            }
            out.extend(lines);
        } else if let Some(rest) = trimmed.strip_prefix("> ") {
            for mut l in wrap_spans(inline(rest, t), width.saturating_sub(2), "", "") {
                l.spans
                    .insert(0, Span::styled("▎ ", Style::default().fg(t.faint)));
                for s in &mut l.spans[1..] {
                    s.style = s.style.fg(t.dim).add_modifier(Modifier::ITALIC);
                }
                out.push(l);
            }
        } else if let Some((num, rest)) = numbered(trimmed) {
            let lead = format!("{}{num}. ", " ".repeat(indent.min(6)));
            let hang = " ".repeat(lead.width());
            let mut lines = wrap_spans(inline(rest, t), width, &lead, &hang);
            if let Some(first) = lines.first_mut() {
                if let Some(s) = first.spans.first_mut() {
                    s.style = Style::default().fg(t.brass);
                }
            }
            out.extend(lines);
        } else {
            out.extend(wrap_spans(inline(line, t), width, "", ""));
        }
    }
    out
}

/// A pipe table fitted to `width`: columns as wide as their widest cell
/// while they fit; past that the widest give way and their cells wrap. A
/// table with more columns than fit even narrowed is clipped at the edge.
pub(crate) fn table(
    tbl: &reeve_app::markdown::Table,
    width: usize,
    t: &Theme,
) -> Vec<Line<'static>> {
    use reeve_app::markdown::Align;
    const GAP: &str = " │ ";
    const MIN: usize = 4;
    let n = tbl.head.len();
    if n == 0 {
        return Vec::new();
    }
    let span_w = |spans: &[Span]| spans.iter().map(|s| s.content.width()).sum::<usize>();
    let head: Vec<Vec<Span<'static>>> = tbl
        .head
        .iter()
        .map(|h| {
            inline(h, t)
                .into_iter()
                .map(|s| {
                    let st = s.style.fg(t.brass).add_modifier(Modifier::BOLD);
                    s.style(st)
                })
                .collect()
        })
        .collect();
    let rows: Vec<Vec<Vec<Span<'static>>>> = tbl
        .rows
        .iter()
        .map(|r| r.iter().map(|c| inline(c, t)).collect())
        .collect();
    let mut natural: Vec<usize> = (0..n)
        .map(|c| {
            rows.iter()
                .map(|r| span_w(&r[c]))
                .chain([span_w(&head[c])])
                .max()
                .unwrap_or(0)
                .max(1)
        })
        .collect();
    // Share the room: narrow columns keep their width, the rest split
    // what's left evenly.
    let room = width.saturating_sub(GAP.width() * (n - 1));
    if natural.iter().sum::<usize>() > room {
        let mut left = room;
        let mut open: Vec<usize> = (0..n).collect();
        open.sort_by_key(|&c| natural[c]);
        let mut fixed = vec![false; n];
        loop {
            let share = left / open.len().max(1);
            let narrow: Vec<usize> = open
                .iter()
                .copied()
                .filter(|&c| natural[c] <= share)
                .collect();
            if narrow.is_empty() {
                break;
            }
            for c in narrow {
                left = left.saturating_sub(natural[c]);
                fixed[c] = true;
            }
            open.retain(|&c| !fixed[c]);
            if open.is_empty() {
                break;
            }
        }
        let k = open.len().max(1);
        for (i, &c) in open.iter().enumerate() {
            let extra = usize::from(i < left % k);
            natural[c] = (left / k + extra).max(MIN);
        }
    }
    let widths = natural;
    let sep = Style::default().fg(t.faint);
    let place = |spans: Vec<Span<'static>>, w: usize, align: Align| -> Vec<Span<'static>> {
        let used = span_w(&spans);
        let gap = w.saturating_sub(used);
        let (l, r) = match align {
            Align::Right => (gap, 0),
            Align::Center => (gap / 2, gap - gap / 2),
            _ => (0, gap),
        };
        let mut out = vec![Span::raw(" ".repeat(l))];
        out.extend(spans);
        out.push(Span::raw(" ".repeat(r)));
        out
    };
    let mut out = Vec::new();
    let row = |cells: &[Vec<Span<'static>>], out: &mut Vec<Line<'static>>| {
        let wrapped: Vec<Vec<Vec<Span<'static>>>> = cells
            .iter()
            .zip(&widths)
            .map(|(c, &w)| {
                wrap_spans(c.clone(), w, "", "")
                    .into_iter()
                    .map(|l| {
                        l.spans
                            .into_iter()
                            .filter(|s| !s.content.is_empty())
                            .collect()
                    })
                    .collect()
            })
            .collect();
        let height = wrapped.iter().map(Vec::len).max().unwrap_or(1);
        for k in 0..height {
            let mut spans = Vec::new();
            for (c, lines) in wrapped.iter().enumerate() {
                if c > 0 {
                    spans.push(Span::styled(GAP, sep));
                }
                let piece = lines.get(k).cloned().unwrap_or_default();
                spans.extend(place(piece, widths[c], tbl.shown_align(c)));
            }
            out.push(clip(spans, width));
        }
    };
    row(&head, &mut out);
    let rule: Vec<String> = widths.iter().map(|&w| "─".repeat(w)).collect();
    out.push(clip(vec![Span::styled(rule.join("─┼─"), sep)], width));
    for r in &rows {
        row(r, &mut out);
    }
    out
}

/// Spans cut to `width` cells.
fn clip(spans: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let mut used = 0;
    let mut out = Vec::new();
    for s in spans {
        let w = s.content.width();
        if used + w <= width {
            used += w;
            out.push(s);
            continue;
        }
        let mut piece = String::new();
        for ch in s.content.chars() {
            let cw = ch.width().unwrap_or(0);
            if used + cw > width {
                break;
            }
            piece.push(ch);
            used += cw;
        }
        out.push(Span::styled(piece, s.style));
        break;
    }
    Line::from(out)
}

fn numbered(s: &str) -> Option<(&str, &str)> {
    let (num, rest) = s.split_once(". ")?;
    (!num.is_empty() && num.len() <= 3 && num.chars().all(|c| c.is_ascii_digit()))
        .then_some((num, rest))
}

/// `inline code` and **bold** within a line.
pub(crate) fn inline(s: &str, t: &Theme) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    let mut rest = s;
    let plain = t.text();
    while !rest.is_empty() {
        let tick = rest.find('`');
        let star = rest.find("**");
        match (tick, star) {
            (Some(i), s2) if s2.is_none_or(|j| i < j) => {
                if let Some(end) = rest[i + 1..].find('`') {
                    out.push(Span::styled(rest[..i].to_string(), plain));
                    out.push(Span::styled(
                        rest[i + 1..i + 1 + end].to_string(),
                        Style::default().fg(t.code).bg(t.code_bg),
                    ));
                    rest = &rest[i + 2 + end..];
                    continue;
                }
                break;
            }
            (_, Some(j)) => {
                if let Some(end) = rest[j + 2..].find("**") {
                    out.push(Span::styled(rest[..j].to_string(), plain));
                    out.push(Span::styled(
                        rest[j + 2..j + 2 + end].to_string(),
                        plain.add_modifier(Modifier::BOLD).fg(t.amber),
                    ));
                    rest = &rest[j + 4 + end..];
                    continue;
                }
                break;
            }
            _ => break,
        }
    }
    if !rest.is_empty() {
        out.push(Span::styled(rest.to_string(), plain));
    }
    out.retain(|s| !s.content.is_empty());
    out
}

/// Word-wrap styled spans. `lead` starts the first line, `hang` the rest.
pub(crate) fn wrap_spans(
    spans: Vec<Span<'static>>,
    width: usize,
    lead: &str,
    hang: &str,
) -> Vec<Line<'static>> {
    let width = width.max(4);
    let mut lines = Vec::new();
    let mut cur: Vec<Span<'static>> = vec![Span::raw(lead.to_string())];
    let mut cur_w = lead.width();
    // Tokens keep their style; whitespace is its own token so it can be
    // dropped at line breaks.
    let mut tokens: Vec<(String, Style)> = Vec::new();
    for s in spans {
        let mut word = String::new();
        for ch in s.content.chars() {
            if ch == ' ' {
                if !word.is_empty() {
                    tokens.push((std::mem::take(&mut word), s.style));
                }
                tokens.push((" ".into(), s.style));
            } else {
                word.push(ch);
            }
        }
        if !word.is_empty() {
            tokens.push((word, s.style));
        }
    }
    for (tok, style) in tokens {
        let tw = tok.width();
        if tok == " " {
            if cur_w > hang.width() && cur_w < width {
                cur.push(Span::styled(tok, style));
                cur_w += 1;
            }
            continue;
        }
        if cur_w + tw > width && cur_w > hang.width().max(lead.width()) {
            // Drop trailing space before breaking.
            if cur.last().is_some_and(|s| s.content == " ") {
                cur.pop();
            }
            lines.push(Line::from(std::mem::take(&mut cur)));
            cur.push(Span::raw(hang.to_string()));
            cur_w = hang.width();
        }
        if tw > width.saturating_sub(cur_w) {
            // A word longer than the line: hard-split it.
            for piece in char_wrap(&tok, width.saturating_sub(cur_w).max(1)) {
                let pw = piece.width();
                if cur_w + pw > width {
                    lines.push(Line::from(std::mem::take(&mut cur)));
                    cur.push(Span::raw(hang.to_string()));
                    cur_w = hang.width();
                }
                cur.push(Span::styled(piece, style));
                cur_w += pw;
            }
        } else {
            cur.push(Span::styled(tok, style));
            cur_w += tw;
        }
    }
    lines.push(Line::from(cur));
    lines
}

pub(crate) fn plain_wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.lines() {
        let lines = wrap_spans(vec![Span::raw(para.to_string())], width, "", "");
        for l in lines {
            out.push(l.spans.iter().map(|s| s.content.as_ref()).collect());
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Hard wrap by display width, honoring newlines.
pub(crate) fn char_wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut cur = String::new();
        let mut w = 0;
        for ch in para.chars() {
            let cw = ch.width().unwrap_or(0);
            if w + cw > width {
                out.push(std::mem::take(&mut cur));
                w = 0;
            }
            cur.push(ch);
            w += cw;
        }
        out.push(cur);
    }
    out
}

/// Row and column of the end of `before` under [`char_wrap`].
pub(crate) fn cursor_pos(before: &str, width: usize) -> (usize, usize) {
    let rows = char_wrap(before, width);
    let last = rows.last().map_or(0, |r| r.width());
    let row = rows.len().saturating_sub(1);
    if last >= width {
        (row + 1, 0)
    } else {
        (row, last)
    }
}

pub(crate) fn pad(s: &str, w: usize) -> String {
    let sw = s.width();
    if sw >= w {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(w - sw))
    }
}

pub(crate) fn truncate(s: &str, w: usize) -> String {
    if s.width() <= w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if used + cw + 1 > w {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out.push('…');
    out
}

pub(crate) fn gib(bytes: u64) -> String {
    reeve_app::vitals::gib(bytes)
}

pub(crate) fn rate(bps: f64) -> String {
    reeve_app::vitals::rate(bps)
}

pub(crate) fn uptime(secs: u64) -> String {
    let (d, h, m) = (secs / 86_400, secs / 3600 % 24, secs / 60 % 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

/// `anthropic/claude-sonnet-4.6` → `claude-sonnet-4.6`.
pub(crate) fn short_model(m: &str) -> String {
    m.rsplit('/').next().unwrap_or(m).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::View;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use reeve_observer::{Disk, HostInfo, Snapshot};

    fn render(v: &View, w: u16, h: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        let t = Theme::brass();
        term.draw(|f| draw(f, v, &t)).unwrap();
        let buf = term.backend().buffer().clone();
        let mut s = String::new();
        for y in 0..h {
            for x in 0..w {
                s.push_str(buf[(x, y)].symbol());
            }
            s.push('\n');
        }
        s
    }

    /// Draw `v`, then the cell where `needle` starts, on the first row
    /// holding it at or below `from_row`.
    fn find(v: &View, w: u16, h: u16, needle: &str, from_row: u16) -> (u16, u16) {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| draw(f, v, &Theme::brass())).unwrap();
        let buf = term.backend().buffer().clone();
        for y in from_row..h {
            let mut line = String::new();
            let mut xs = Vec::new();
            for x in 0..w {
                xs.push((line.len(), x));
                line.push_str(buf[(x, y)].symbol());
            }
            if let Some(at) = line.find(needle) {
                let x = xs.iter().rev().find(|(b, _)| *b <= at).unwrap().1;
                return (x, y);
            }
        }
        panic!("{needle:?} isn't drawn:\n{}", render(v, w, h));
    }

    fn found(id: &str, title: &str) -> reeve_core::findings::Finding {
        serde_json::from_value(serde_json::json!({
            "id": id, "severity": "warning", "title": title, "detail": "line one\nline two",
            "count": 1, "status": "open",
            "first_seen": "2026-12-01T00:00:00Z", "last_seen": "2026-12-01T00:00:00Z"
        }))
        .unwrap()
    }

    #[test]
    fn the_mouse_picks_rows_presses_keys_and_turns_the_wheel() {
        use crate::mouse::{Mouse, on_mouse};
        use crate::overlay::{FindingsPanel, Overlay};
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut v, _rx) = reeve_app::App::start(
            reeve_core::config::Config::default(),
            dir.path().to_path_buf(),
            "tui",
        )
        .unwrap();
        v.overlays.push(Overlay::Findings(FindingsPanel {
            items: vec![
                found("a", "Disk nearly full"),
                found("b", "Bluetooth keeps failing"),
            ],
            ..Default::default()
        }));
        let findings = |v: &View| match v.overlays.last() {
            Some(Overlay::Findings(p)) => p.clone(),
            _ => panic!("findings closed"),
        };
        // A click on a row picks it.
        let (x, y) = find(&v, 140, 30, "Bluetooth keeps", 0);
        on_mouse(&mut app, &mut v, Mouse::Click, x, y);
        assert_eq!(findings(&v).sel, 1);
        // The wheel over the list moves the pick; over the detail, scrolls.
        on_mouse(&mut app, &mut v, Mouse::WheelUp, x, y);
        assert_eq!(findings(&v).sel, 0);
        let (dx, dy) = find(&v, 140, 30, "line one", 0);
        on_mouse(&mut app, &mut v, Mouse::WheelDown, dx, dy);
        assert_eq!(findings(&v).scroll, 3);
        // A key drawn as a key is a button: ` f  filter` changes the filter,
        // a click on its label too.
        let (fx, fy) = find(&v, 140, 30, " f  filter", 5);
        on_mouse(&mut app, &mut v, Mouse::Click, fx + 1, fy);
        assert_eq!(findings(&v).list.kind, 1);
        let (fx, fy) = find(&v, 140, 30, " f  filter", 5);
        on_mouse(&mut app, &mut v, Mouse::Click, fx + 6, fy);
        assert_eq!(findings(&v).list.kind, 2);
        // Blank space does nothing.
        on_mouse(&mut app, &mut v, Mouse::Click, 139, 29);
        assert_eq!(findings(&v).list.kind, 2);
        // A mini tile in the strip opens its tile.
        let (sx, sy) = find(&v, 140, 30, "health", 0);
        on_mouse(&mut app, &mut v, Mouse::Click, sx, sy);
        assert!(matches!(v.overlays.last(), Some(Overlay::System(_))));
    }

    /// The filter picked last time is the one the list opens on, and a
    /// click on ` f  filter` is remembered for the next start (the window
    /// reads the same `[ui.filters]`).
    #[test]
    fn the_last_filter_comes_back_and_a_click_on_it_is_remembered() {
        use crate::mouse::{Mouse, on_mouse};
        use reeve_app::view::Tile;
        use reeve_core::settings::Settings;
        let dir = tempfile::tempdir().unwrap();
        Settings::modify(dir.path(), |s| {
            s.ui.filters.insert("findings".into(), "dismissed".into());
        })
        .unwrap();
        let (mut app, mut v, _rx) = reeve_app::App::start(
            reeve_core::config::Config::default(),
            dir.path().to_path_buf(),
            "tui",
        )
        .unwrap();
        app.open_tile(&mut v, Tile::Findings);
        let s = render(&v, 140, 30);
        assert!(s.contains("showing dismissed"), "{s}");
        let (fx, fy) = find(&v, 140, 30, " f  filter", 5);
        on_mouse(&mut app, &mut v, Mouse::Click, fx + 1, fy);
        assert!(render(&v, 140, 30).contains("showing resolved"));
        app.remember.flush();
        let saved = Settings::load(dir.path()).unwrap();
        assert_eq!(
            saved.ui.filters.get("findings").map(String::as_str),
            Some("resolved")
        );
    }

    #[test]
    fn a_floating_panel_takes_every_click() {
        use crate::mouse::{Hit, Mouse, on_mouse};
        use crate::overlay::Overlay;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut v, _rx) = reeve_app::App::start(
            reeve_core::config::Config::default(),
            dir.path().to_path_buf(),
            "tui",
        )
        .unwrap();
        let area = Rect::new(0, 0, 160, 44);
        let a = board::areas(area, &v);
        let (tile, r) = board::tile_rects(a.main)[0];
        render(&v, 160, 44);
        // The tile is one button, its F-key included.
        assert_eq!(crate::mouse::at(r.x + 3, r.y + 1), Some(Hit::Tile(tile)));
        v.overlays
            .push(Overlay::Help(crate::overlay::HelpPanel::new(None)));
        render(&v, 160, 44);
        on_mouse(&mut app, &mut v, Mouse::Click, r.x + 3, r.y + 1);
        assert!(
            matches!(v.overlays.as_slice(), [Overlay::Help(_)]),
            "the tile under it stays shut"
        );
        // No key under the backdrop is a button: only help's own (it runs
        // the screen's height, its hints at its foot).
        let all = crate::mouse::all();
        let panel = all
            .iter()
            .find_map(|(r, h)| matches!(h, Hit::Pane(_)).then_some(*r))
            .expect("help's pane");
        assert!(
            all.iter()
                .all(|(r, h)| !matches!(h, Hit::Key(_)) || panel.intersection(*r) == *r),
            "{all:?}"
        );
    }

    /// With the pager up, the wheel scrolls it, not the chat under it; a
    /// tile behind it opens nothing; its own `esc` key is a button.
    #[test]
    fn the_mouse_reaches_the_pager_not_the_screen_under_it() {
        use crate::mouse::{Hit, Mouse, on_mouse};
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut v, _rx) = reeve_app::App::start(
            reeve_core::config::Config::default(),
            dir.path().to_path_buf(),
            "tui",
        )
        .unwrap();
        v.chat = true;
        render(&v, 100, 40);
        let (spot, tile) = crate::mouse::all()
            .into_iter()
            .find_map(|(r, h)| match h {
                Hit::Tile(t) => Some(((r.x + 1, r.y + 1), t)),
                _ => None,
            })
            .expect("a mini tile to click");
        let pend = reeve_app::pager::Pager::for_approval(&crate::view::Pending {
            req: reeve_core::agent::ApprovalRequest {
                tool: "shell".into(),
                summary: "seq".into(),
                tier: reeve_core::policy::Tier::T1,
                reasons: vec![],
                sudo: false,
                why: None,
                preview: None,
                undoable: false,
                can_allow_session: false,
                session_scope: None,
                can_allow_turn: false,
                command: Some((0..100).map(|i| format!("{i}\n")).collect()),
                paths: vec![],
                txn: None,
                details: vec![],
            },
            typed: String::new(),
            reason: None,
            id: 1,
        });
        v.pager = Some(Box::new(pend));
        v.scroll = 5;
        render(&v, 100, 40);
        on_mouse(&mut app, &mut v, Mouse::WheelDown, 1, 1);
        assert_eq!(v.pager.as_ref().unwrap().top, 3, "the pager moved");
        assert_eq!(v.scroll, 5, "the chat didn't");
        on_mouse(&mut app, &mut v, Mouse::WheelUp, 50, 20);
        assert_eq!((v.pager.as_ref().unwrap().top, v.scroll), (0, 5));
        render(&v, 100, 40);
        on_mouse(&mut app, &mut v, Mouse::Click, spot.0, spot.1);
        assert!(v.pager.is_some(), "nothing under the pager opens");
        assert!(
            v.overlays.iter().all(|o| o.tile() != Some(tile)),
            "{tile:?} stays shut"
        );
        // Its `esc  back to the card` closes it.
        let (x, y) = find(&v, 100, 40, " esc  back to the card", 1);
        on_mouse(&mut app, &mut v, Mouse::Click, x, y);
        assert!(v.pager.is_none(), "esc, clicked, closes the pager");
    }

    #[test]
    fn the_providers_rows_and_the_add_row_take_clicks() {
        use crate::mouse::{Mouse, on_mouse};
        use crate::overlay::{Overlay, ProviderRow, Providers};
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut v, _rx) = reeve_app::App::start(
            reeve_core::config::Config::default(),
            dir.path().to_path_buf(),
            "tui",
        )
        .unwrap();
        v.overlays.push(Overlay::Providers(Providers {
            rows: vec![ProviderRow {
                name: "openrouter".into(),
                kind: "openrouter".into(),
                base_url: "https://openrouter.ai/api/v1".into(),
                key: None,
                active: true,
                model: None,
                status: None,
            }],
            sel: 0,
        }));
        let (x, y) = find(&v, 140, 40, "+ add a connection", 0);
        on_mouse(&mut app, &mut v, Mouse::Click, x, y);
        assert!(matches!(v.overlays.last(), Some(Overlay::Providers(p)) if p.sel == 1));
    }

    #[test]
    fn copying_a_target_shows_it_whole_for_selecting_by_hand() {
        use crate::overlay::{Overlay, ReceiptsPanel};
        use reeve_core::receipts::Receipt;
        let long =
            "/etc/systemd/system/a-rather-long-unit-name-that-will-not-fit.service.d/override.conf";
        let r = Receipt::draft(
            "s",
            "file_write",
            serde_json::json!({ "path": long }),
            reeve_core::policy::Tier::T2,
        );
        let mut p = ReceiptsPanel::new(vec![r]);
        let mut v = View::new(HostInfo::default());
        v.overlays.push(Overlay::Receipts(p.clone()));
        let before = render(&v, 140, 36);
        assert!(before.contains("copy the target"), "{before}");
        assert!(!before.contains("OSC 52"), "{before}");
        p.copied = Some(long.into());
        v.overlays = vec![Overlay::Receipts(p)];
        let s = render(&v, 140, 36);
        assert!(s.contains("OSC 52"), "{s}");
        // The whole target, wrapped, its end included; it stands in for
        // the "tool target" lines, so the count stays.
        let ends = |s: &str| s.matches("override.conf").count();
        assert_eq!(ends(&s), ends(&before), "{s}");
    }

    #[test]
    fn a_copied_target_is_whole_and_every_key_is_there_at_80x24() {
        use crate::mouse::{Mouse, on_mouse};
        use crate::overlay::{Overlay, ReceiptsPanel};
        use reeve_core::receipts::Receipt;
        let long =
            "/etc/systemd/system/a-rather-long-unit-name-that-will-not-fit.service.d/override.conf";
        let r = Receipt::draft(
            "s",
            "file_write",
            serde_json::json!({ "path": long }),
            reeve_core::policy::Tier::T2,
        );
        let mut p = ReceiptsPanel::new(vec![r]);
        p.copied = Some(long.into());
        let mut v = View::new(HostInfo::default());
        v.overlays.push(Overlay::Receipts(p));
        // The detail pane's rows from the note to the tool's name, joined:
        // the copied target, all of it in view.
        let shown = |v: &View, t: &Theme| {
            let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
            term.draw(|f| draw(f, v, t)).unwrap();
            let buf = term.backend().buffer().clone();
            let (dx, _) = find(v, 80, 24, "receipt #", 0);
            let rows: Vec<String> = (0..24)
                .map(|y| (dx..80).map(|x| buf[(x, y)].symbol()).collect())
                .collect();
            let from = rows.iter().position(|r| r.contains("select it here:"));
            let from = from.expect("the note is drawn") + 1;
            let mut got = String::new();
            for r in &rows[from..] {
                let r: String = r
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || "/._-".contains(*c))
                    .collect();
                if r == "file_write" {
                    return got;
                }
                got.push_str(&r);
            }
            panic!("the pane ends inside the target: {got:?}");
        };
        for t in [Theme::slate(), Theme::brass()] {
            assert_eq!(shown(&v, &t), long, "the whole target is in view");
        }
        let s = render(&v, 80, 24);
        for k in [" c  copy ", " s  search ", " ?  ask"] {
            assert!(s.contains(k), "{k:?} fell off the footer:\n{s}");
        }
        // The wheel over the detail scrolls it, so a longer one is reached.
        let (mut app, _dir, _rx) = app_for_wheel();
        let (dx, dy) = find(&v, 80, 24, "receipt #", 0);
        on_mouse(&mut app, &mut v, Mouse::WheelDown, dx, dy);
        assert!(matches!(v.overlays.last(), Some(Overlay::Receipts(p)) if p.scroll == 3));
        // Wide enough, the long words.
        let wide = render(&v, 160, 40);
        assert!(wide.contains("copy the target") && wide.contains("ask about it"));
    }

    type Started = (
        reeve_app::App,
        tempfile::TempDir,
        std::sync::mpsc::Receiver<reeve_app::UiMsg>,
    );

    fn app_for_wheel() -> Started {
        let dir = tempfile::tempdir().unwrap();
        let (app, _v, rx) = reeve_app::App::start(
            reeve_core::config::Config::default(),
            dir.path().to_path_buf(),
            "tui",
        )
        .unwrap();
        (app, dir, rx)
    }

    #[test]
    fn the_wheel_scrolls_help_and_leaves_it_open() {
        use crate::mouse::{Mouse, on_mouse};
        use crate::overlay::{HelpPanel, Overlay};
        let (mut app, _dir, _rx) = app_for_wheel();
        let mut v = View::new(HostInfo::default());
        v.overlays.push(Overlay::Help(HelpPanel::new(None)));
        render(&v, 160, 44);
        assert!(matches!(
            crate::mouse::pane_at(80, 22),
            Some(crate::mouse::Hit::Pane(crate::mouse::Pane::Detail))
        ));
        let top = |v: &View| match v.overlays.as_slice() {
            [Overlay::Help(h)] => h.top,
            o => panic!("help closed: {o:?}"),
        };
        on_mouse(&mut app, &mut v, Mouse::WheelDown, 80, 22);
        assert_eq!(top(&v), 3, "the wheel scrolls help");
        on_mouse(&mut app, &mut v, Mouse::WheelUp, 80, 22);
        assert_eq!(top(&v), 0);
    }

    #[test]
    fn osc52_carries_the_text_in_base64() {
        let mut out = Vec::new();
        crate::mouse::osc52(&mut out, "/etc/hosts").unwrap();
        assert_eq!(out, b"\x1b]52;c;L2V0Yy9ob3N0cw==\x07");
    }

    #[test]
    fn tables_fit_their_width_and_line_up() {
        let t = Theme::brass();
        let md = "| unit | state | restarts |\n|:-|:-:|-|\n| sshd.service | running | 0 |\n| `a|b` | failed | 12 |";
        let text = |w: usize| -> Vec<String> {
            markdown(md, w, &t)
                .iter()
                .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
                .collect()
        };
        let wide = text(200);
        assert_eq!(wide.len(), 4, "{wide:#?}");
        assert_eq!(wide[0], "unit         │  state  │ restarts");
        assert_eq!(wide[1], "─────────────┼─────────┼─────────");
        assert_eq!(wide[2], "sshd.service │ running │        0");
        assert_eq!(wide[3], "a|b          │ failed  │       12");
        // Narrow: the widest column gives way and wraps; nothing passes the
        // edge.
        for w in [24, 12, 6] {
            for l in text(w) {
                assert!(l.width() <= w, "{w}: {l:?}");
            }
        }
        assert!(text(24).len() > 4);
        // Not a table: the rule has the wrong width.
        let plain = markdown("| a | b |\n|-|", 80, &t);
        assert_eq!(plain.len(), 2);
    }

    #[test]
    fn a_filtered_list_says_what_it_shows() {
        use crate::overlay::{FindingsPanel, Overlay};
        let finding = |id: &str, title: &str, status: &str| {
            serde_json::from_value::<reeve_core::findings::Finding>(serde_json::json!({
                "id": id, "severity": "warning", "title": title, "detail": "",
                "count": 1, "status": status,
                "first_seen": "2026-12-01T00:00:00Z", "last_seen": "2026-12-01T00:00:00Z"
            }))
            .unwrap()
        };
        let mut p = FindingsPanel {
            items: vec![
                finding("a", "Disk nearly full", "open"),
                finding("b", "Bluetooth keeps failing", "open"),
                finding("c", "Old kernel kept", "dismissed"),
            ],
            ..Default::default()
        };
        p.list.kind = 1;
        p.list.query = "disk".into();
        p.list.typing = true;
        let mut v = View::new(HostInfo::default());
        v.overlays.push(Overlay::Findings(p));
        let s = render(&v, 140, 30);
        assert!(s.contains("showing live") && s.contains("disk▏"), "{s}");
        assert!(s.contains("Disk nearly full"), "{s}");
        assert!(!s.contains("Bluetooth") && !s.contains("Old kernel"), "{s}");
        assert!(s.contains("keep these words"), "{s}");
    }

    fn busy_view() -> View {
        let mut v = View::new(HostInfo {
            hostname: "nexus".into(),
            os_short: "Fedora 44".into(),
            ..HostInfo::default()
        });
        v.model = "anthropic/claude-sonnet-4.6".into();
        v.connection = "openrouter".into();
        v.ready = true;
        v.sample(Snapshot {
            uptime_secs: 3 * 86_400 + 4 * 3600,
            cpu_pct: Some(18.0),
            mem_total: 32 << 30,
            mem_used: 9 << 30,
            disks: vec![Disk {
                mount: "/boot".into(),
                fs: "ext4".into(),
                total: 1 << 30,
                used: 950 << 20,
                avail: 74 << 20,
            }],
            ..Snapshot::default()
        });
        for i in 0..200 {
            v.cpu_hist.push_back((i % 37) as f32 * 2.5);
        }
        v.failed = Some(vec!["bluetooth.service".into()]);
        v.push(crate::view::Speaker::User, "clean up old kernels");
        v.push(
            crate::view::Speaker::Reeve,
            "## Plan\n- remove `kernel-6.9.4`\n- keep the **running** kernel\n\n```sh\ndnf remove kernel-6.9.4\n```",
        );
        v
    }

    #[test]
    fn the_header_says_when_a_newer_reeve_is_out() {
        use reeve_core::update::{Badge, Version};
        let mut v = busy_view();
        assert!(!render(&v, 160, 44).contains("0.5.0"));
        v.update = Some(Badge::Available(Version(0, 5, 0)));
        let s = render(&v, 160, 44);
        assert!(s.lines().next().unwrap().contains("↑ 0.5.0"), "{s}");
        v.update = Some(Badge::Restart(Version(0, 5, 0)));
        let s = render(&v, 160, 44);
        assert!(
            s.lines().next().unwrap().contains("restart for 0.5.0"),
            "{s}"
        );
    }

    #[test]
    fn home_is_the_board_with_every_tile() {
        let s = render(&busy_view(), 160, 44);
        for needle in [
            "◆ reeve",
            "nexus",
            "F1",
            "needs you",
            "health",
            "findings",
            "activity",
            "spend",
            "changed",
            "orders",
            "memory",
            "/boot 93%",
            "✗ 1 failed",
            "tiered",
            "ask Reeve anything",
            "the chat",
        ] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
    }

    #[test]
    fn the_chat_sits_under_the_strip() {
        let mut v = busy_view();
        v.chat = true;
        let s = render(&v, 160, 44);
        for needle in ["● you", "◆ reeve", "• remove", "needs you", "F8", "esc"] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
    }

    #[test]
    fn narrow_screens_keep_the_chat_without_money_columns() {
        let mut v = busy_view();
        v.chat = true;
        v.entries[1].cost = Some(crate::view::RoundCost {
            usd: Some(0.0123),
            usage: Default::default(),
            session: 0.0123,
        });
        let wide = render(&v, 160, 44);
        assert!(
            wide.contains("session") && wide.contains("$0.0123"),
            "{wide}"
        );
        let narrow = render(&v, 80, 24);
        assert!(
            narrow.contains("● you") && narrow.contains("$0.0123"),
            "{narrow}"
        );
        assert!(!narrow.contains("cost    session"), "{narrow}");
    }

    #[test]
    fn clicking_a_tile_opens_it() {
        let mut v = busy_view();
        let area = Rect::new(0, 0, 160, 44);
        let a = board::areas(area, &v);
        for (tile, r) in board::tile_rects(a.main) {
            assert_eq!(click(area, &v, r.x + 3, r.y + 1), Some(tile), "{tile:?}");
        }
        assert_eq!(click(area, &v, 0, 0), None);
        // Under the strip, a mini tile opens its tile too.
        v.chat = true;
        let a = board::areas(area, &v);
        for (tile, r) in board::strip_rects(a.strip) {
            assert_eq!(click(area, &v, r.x + 2, r.y + 1), Some(tile), "{tile:?}");
        }
    }

    #[test]
    fn yolo_is_impossible_to_miss() {
        let mut v = busy_view();
        v.yolo = true;
        let s = render(&v, 160, 44);
        assert!(s.contains("YOLO") && !s.contains("tiered"));
        let narrow = render(&v, 60, 20);
        assert!(narrow.lines().next().unwrap().contains("YOLO"), "{narrow}");
    }

    #[test]
    fn tiny_terminals_do_not_panic() {
        let mut v = busy_view();
        for chat in [false, true] {
            v.chat = chat;
            for (w, h) in [(20, 5), (40, 10), (1, 1), (110, 12), (70, 22), (100, 30)] {
                render(&v, w, h);
            }
        }
    }

    #[test]
    fn sixteen_colors_get_borders_not_fills() {
        let mut term = Terminal::new(TestBackend::new(160, 44)).unwrap();
        let t = Theme::slate().degrade(crate::theme::ColorMode::Ansi16);
        term.draw(|f| draw(f, &busy_view(), &t)).unwrap();
        let buf = term.backend().buffer().clone();
        let s: String = (0..44)
            .map(|y| (0..160).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
            .collect();
        assert!(s.contains('╭') && !s.contains('▄'), "{s}");
    }

    #[test]
    fn wrapping_keeps_width() {
        let t = Theme::brass();
        let lines = wrap_spans(
            inline("some `code` and **bold** words that wrap around", &t),
            12,
            "• ",
            "  ",
        );
        for l in &lines {
            let w: usize = l.spans.iter().map(|s| s.content.width()).sum();
            assert!(w <= 12, "{l:?}");
        }
        assert!(lines.len() > 2);
        assert_eq!(char_wrap("abcdef", 4), vec!["abcd", "ef"]);
        assert_eq!(cursor_pos("abcd", 4), (1, 0));
    }

    #[test]
    fn braille_fills_from_the_bottom() {
        let t = Theme::brass();
        let rows = braille(&[100.0, 100.0], 100.0, 1, 2, &t);
        assert_eq!(rows[0][0].content, "⣿");
        assert_eq!(rows[1][0].content, "⣿");
        let rows = braille(&[0.0, 0.0], 100.0, 1, 2, &t);
        assert_eq!(rows[1][0].content, "⠀");
        let rows = braille(&[50.0, 0.0], 100.0, 1, 2, &t);
        assert_eq!(rows[0][0].content, "⠀");
        assert_eq!(rows[1][0].content, "⡇");
    }

    /// A fact and a preference can share an id. ⌃K found both, but opening
    /// the preference showed the facts tab: memory picked the first layer
    /// holding the id. The hit now names its layer.
    #[test]
    fn a_memory_hit_shows_its_own_layer_when_another_shares_the_id() {
        use reeve_core::memory::{Layer, Note};
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut v, _rx) = reeve_app::App::start(
            reeve_core::config::Config::default(),
            dir.path().to_path_buf(),
            "tui",
        )
        .unwrap();
        for (layer, title, body) in [
            (Layer::Facts, "sshd listens on 22", "port twenty-two"),
            (Layer::Preferences, "keep sshd off", "the owners rule"),
        ] {
            let mut n = Note::new(layer, title, body, "test");
            n.id = "ssh".into();
            app.memory.put(&mut n, false).unwrap();
        }
        let hit = app
            .everything(&v)
            .into_iter()
            .find(|h| h.title == "keep sshd off")
            .unwrap();
        app.perform(&mut v, hit.action);
        let s = render(&v, 140, 30);
        assert!(s.contains("keep sshd off"), "{s}");
        assert!(!s.contains("sshd listens on 22"), "the fact was shown: {s}");
    }
}
