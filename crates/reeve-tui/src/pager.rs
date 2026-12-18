//! The pager over everything: an approval's whole diff (`v` on the card)
//! or everything a tool said (⌃O in the chat). Read-only; esc goes back.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use reeve_app::pager::{About, GUTTER_DIFF, GUTTER_TEXT, Pager, Row, RowKind};

use crate::draw::{pad, panel, truncate};
use crate::mouse::{self, Hit, Pane};
use crate::theme::Theme;

/// One screen line of a row: a piece of its wrapped text.
pub struct Piece<'a> {
    pub text: &'a str,
    /// The row's first line: it carries the line number and sign.
    pub first: bool,
    /// The row is the search's hit: tinted.
    pub hit: bool,
    /// The hit's top line on screen: ▶.
    pub marked: bool,
}

/// A line of a row, tinted as the card's diff is.
pub fn row_line(r: &Row, piece: Piece, width: usize, t: &Theme) -> Line<'static> {
    let Piece {
        text: piece,
        first,
        hit,
        marked,
    } = piece;
    let (mark, fg, bg) = match r.kind {
        RowKind::Add => ("+", t.good, t.add_bg),
        RowKind::Remove => ("−", t.bad, t.del_bg),
        RowKind::Context => (" ", t.dim, t.panel),
        RowKind::Text => ("", t.fg, t.panel),
        RowKind::Gap => return Line::from(Span::styled("    ┊", t.ghost())),
    };
    let bg = if hit { t.mix(bg, t.brass, 0.35) } else { bg };
    // The pieces already fit; `truncate` only guards a terminal narrower
    // than the gutter.
    if r.kind == RowKind::Text {
        let lead = if marked { "▶ " } else { "  " };
        let w = width.saturating_sub(GUTTER_TEXT);
        return Line::from(vec![
            Span::styled(lead, Style::default().fg(t.brass).bg(bg)),
            Span::styled(pad(&truncate(piece, w), w), Style::default().fg(fg).bg(bg)),
        ]);
    }
    let text_w = width.saturating_sub(GUTTER_DIFF);
    let (num, mark) = if first {
        (r.line.map_or(String::new(), |n| n.to_string()), mark)
    } else {
        (String::new(), " ")
    };
    let lead = if marked { "▶" } else { " " };
    Line::from(vec![
        Span::styled(lead, Style::default().fg(t.brass).bg(bg)),
        Span::styled(format!("{num:>5} "), t.ghost().bg(bg)),
        Span::styled(
            format!("{mark} "),
            Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            pad(&truncate(piece, text_w), text_w),
            Style::default()
                .fg(if r.kind == RowKind::Context {
                    t.dim
                } else {
                    t.fg
                })
                .bg(bg),
        ),
    ])
}

/// The pager, filling the screen but for a margin.
pub fn draw(f: &mut Frame, p: &Pager, t: &Theme) {
    let area = f.area();
    crate::board::dim(f, t);
    let r = Rect {
        x: area.x + 1,
        y: area.y + 1,
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    };
    f.render_widget(Clear, r);
    // Over everything: nothing under it takes a click, its own keys do,
    // and the wheel scrolls it (see `crate::mouse`).
    mouse::add(area, Hit::Block);
    mouse::add(r, Hit::Pane(Pane::Pager));
    let what = match &p.about {
        About::Approval(_) => "see all · nothing here answers the card",
        About::Tool(_) => "full output",
    };
    let block = panel(what, t, true);
    let inner = block.inner(r);
    f.render_widget(block, r);
    let inner = Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        ..inner
    };
    if inner.height < 3 {
        return;
    }
    let w = inner.width as usize;
    // Rows between the head and the foot (and the note, when there is one).
    let foot_h = 1 + u16::from(p.note.is_some());
    let body = Rect {
        y: inner.y + 1,
        height: inner.height.saturating_sub(1 + foot_h),
        ..inner
    };
    // Rows wrap at this width; a page is this many lines.
    p.wrap.set(w);
    p.lines.set(usize::from(body.height).max(1));
    let room = usize::from(body.height);
    let mut lines: Vec<Line> = Vec::with_capacity(room);
    let mut rows = 0;
    for (k, r) in p.page.iter().enumerate() {
        if lines.len() >= room {
            break;
        }
        rows += 1;
        let pieces = p.pieces(r);
        let from = if k == 0 {
            p.skip.min(pieces.len() - 1)
        } else {
            0
        };
        let hit = p.hit == Some(r.at);
        for (j, piece) in pieces.iter().enumerate().skip(from) {
            if lines.len() >= room {
                break;
            }
            let piece = Piece {
                text: piece,
                first: j == 0,
                hit,
                marked: hit && j == from,
            };
            lines.push(row_line(r, piece, w, t));
        }
    }
    p.shown.set(rows.max(1));
    let pos = p.position();
    let head = crate::board::split(
        vec![Span::styled(
            truncate(&p.title, w.saturating_sub(pos.chars().count() + 2)),
            Style::default().fg(t.fg).add_modifier(Modifier::BOLD),
        )],
        vec![Span::styled(pos, t.muted())],
        w,
    );
    f.render_widget(Paragraph::new(head), Rect { height: 1, ..inner });
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(t.panel)),
        body,
    );
    let mut y = body.y + body.height;
    if let Some(note) = &p.note {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                truncate(note, w),
                Style::default().fg(t.warn),
            ))),
            Rect {
                y,
                height: 1,
                ..inner
            },
        );
        y += 1;
    }
    let foot = if p.typing {
        let mut spans = vec![
            Span::styled("search ", t.muted()),
            Span::styled(
                format!(" {}▏", truncate(&p.query, w.saturating_sub(30))),
                Style::default().fg(t.fg).bg(t.input),
            ),
            Span::raw("  "),
        ];
        spans.extend(crate::board::hints(&[("⏎", "find"), ("esc", "cancel")], t));
        Line::from(spans)
    } else {
        let back = match p.about {
            About::Approval(_) => "back to the card",
            About::Tool(_) => "close",
        };
        // esc first: the way back is never what gets cut.
        let mut pairs = vec![
            ("esc", back),
            ("↑↓ pgdn", "scroll"),
            ("g G", "ends"),
            ("/", "search"),
        ];
        if !p.query.is_empty() {
            pairs.push(("n N", "next, back"));
        }
        if matches!(p.about, About::Tool(_)) {
            pairs.push(("[ ]", "older, newer"));
        }
        Line::from(crate::board::hints(&pairs, t))
    };
    f.render_widget(
        Paragraph::new(foot),
        Rect {
            y,
            height: 1,
            ..inner
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{Pending, View};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use reeve_core::agent::ApprovalRequest;
    use reeve_core::policy::Tier;

    fn screen(v: &View, w: u16, h: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| crate::draw::draw(f, v, &Theme::slate()))
            .unwrap();
        let buf = term.backend().buffer().clone();
        let mut out = String::new();
        for y in 0..h {
            for x in 0..w {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    fn asking(home: &std::path::Path) -> Pending {
        let new: String = (0..2000).map(|i| format!("row {i}\n")).collect();
        Pending {
            req: ApprovalRequest {
                tool: "fs_write".into(),
                summary: "rewrite ~/big.txt".into(),
                tier: Tier::T1,
                reasons: vec!["changes your files".into()],
                sudo: false,
                why: None,
                preview: Some(reeve_core::diff::diff_kept(
                    "",
                    &new,
                    400,
                    Some(&home.join("s")),
                )),
                undoable: true,
                can_allow_session: false,
                session_scope: None,
                can_allow_turn: false,
                command: None,
                paths: vec![],
                txn: None,
                details: vec![],
            },
            typed: String::new(),
            reason: None,
            id: 1,
        }
    }

    #[test]
    fn a_two_thousand_row_diff_reads_to_its_end_on_screen() {
        let home = tempfile::tempdir().unwrap();
        let mut v = View::new(reeve_observer::HostInfo::default());
        v.chat = true;
        v.approval = Some(asking(home.path()));
        let card = screen(&v, 100, 40);
        assert!(
            card.contains("10 of 2,000 rows · v to see all"),
            "the card says how much it shows:\n{card}"
        );
        v.pager = Some(Box::new(Pager::for_approval(v.approval.as_ref().unwrap())));
        let first = screen(&v, 100, 40);
        assert!(
            first.contains("row 0") && first.contains("rows 1–"),
            "{first}"
        );
        assert!(first.contains("back to the card"));
        // The frame said how tall the page is; End goes to the last one.
        v.pager.as_mut().unwrap().end();
        let last = screen(&v, 100, 40);
        assert!(last.contains("row 1999"), "{last}");
        assert!(last.contains("of 2,000"), "{last}");
        let p = v.pager.as_ref().unwrap();
        assert_eq!(
            p.top + p.shown.get(),
            2000,
            "the last row is the last shown"
        );
    }

    /// A row wider than the screen wraps: nothing past the edge is lost,
    /// and a search hit deep in a long line is on screen, marked.
    #[test]
    fn long_rows_wrap_and_a_hit_inside_one_shows() {
        let home = tempfile::tempdir().unwrap();
        // A minified JSON line of 4,000 characters, the key near its end.
        let mut json = String::from("{");
        for i in 0..240 {
            json.push_str(&format!("\"k{i:03}\":\"v{i:03}\","));
        }
        json.push_str("\"NEEDLE\":true}");
        let out = format!("before\n{json}\nafter\n");
        let f = reeve_core::paged::keep_text(&home.path().join("s"), &out).unwrap();
        let tv = reeve_app::view::ToolView {
            id: "c".into(),
            tool: "shell".into(),
            tier: Tier::T0,
            summary: "cat config.json".into(),
            status: Some(reeve_core::receipts::Status::Ok),
            result: "exit 0".into(),
            diff: None,
            output: Some(f),
            seq: None,
            undoable: false,
            approved_by: None,
        };
        let mut v = View::new(reeve_observer::HostInfo::default());
        v.chat = true;
        v.pager = Pager::for_tool(&tv).map(Box::new);
        let first = screen(&v, 80, 24);
        assert!(first.contains("k000") && first.contains("k050"), "{first}");
        assert!(!first.contains('…'), "no row is cut short:\n{first}");
        // End: the line's last characters, then the row after it.
        v.pager.as_mut().unwrap().end();
        let last = screen(&v, 80, 24);
        assert!(last.contains("\"NEEDLE\":true}"), "{last}");
        assert!(last.contains("after"), "{last}");
        // From the top, a search for the key shows the line it's on.
        v.pager.as_mut().unwrap().go(0);
        v.pager.as_mut().unwrap().find("needle", false);
        let hit = screen(&v, 80, 24);
        assert!(hit.contains("NEEDLE"), "{hit}");
        assert!(hit.contains('▶'), "marked: {hit}");
        // Up a line at a time reaches the start of the long row again.
        for _ in 0..80 {
            v.pager.as_mut().unwrap().scroll(-1);
        }
        let top = screen(&v, 80, 24);
        assert!(top.contains("before"), "{top}");
    }

    #[test]
    fn the_search_hit_is_marked() {
        let home = tempfile::tempdir().unwrap();
        let mut v = View::new(reeve_observer::HostInfo::default());
        v.chat = true;
        v.approval = Some(asking(home.path()));
        let mut p = Pager::for_approval(v.approval.as_ref().unwrap());
        p.find("row 1500", false);
        v.pager = Some(Box::new(p));
        let s = screen(&v, 100, 30);
        assert!(s.contains("row 1500"), "{s}");
        let p = v.pager.as_ref().unwrap();
        assert!(p.top <= 1500 && 1500 < p.top + p.shown.get());
    }
}
