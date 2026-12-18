//! The pager over everything: an approval's whole diff (`v` on the card)
//! or everything a tool said (⌃O in the chat). Read-only; esc goes back.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use reeve_app::pager::{About, Pager, Row, RowKind};

use crate::draw::{pad, panel, truncate};
use crate::theme::Theme;

/// One row, tinted as the card's diff is; the search's hit stands out.
pub fn row_line(r: &Row, width: usize, hit: bool, t: &Theme) -> Line<'static> {
    let (mark, fg, bg) = match r.kind {
        RowKind::Add => ("+", t.good, t.add_bg),
        RowKind::Remove => ("−", t.bad, t.del_bg),
        RowKind::Context => (" ", t.dim, t.panel),
        RowKind::Text => ("", t.fg, t.panel),
        RowKind::Gap => return Line::from(Span::styled("    ┊", t.ghost())),
    };
    let bg = if hit { t.mix(bg, t.brass, 0.35) } else { bg };
    let text = r.text.replace('\t', "    ");
    if r.kind == RowKind::Text {
        let lead = if hit { "▶ " } else { "  " };
        let w = width.saturating_sub(2);
        return Line::from(vec![
            Span::styled(lead, Style::default().fg(t.brass).bg(bg)),
            Span::styled(pad(&truncate(&text, w), w), Style::default().fg(fg).bg(bg)),
        ]);
    }
    let text_w = width.saturating_sub(9);
    let num = r.line.map_or(String::new(), |n| n.to_string());
    let lead = if hit { "▶" } else { " " };
    Line::from(vec![
        Span::styled(lead, Style::default().fg(t.brass).bg(bg)),
        Span::styled(format!("{num:>5} "), t.ghost().bg(bg)),
        Span::styled(
            format!("{mark} "),
            Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            pad(&truncate(&text, text_w), text_w),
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
    p.shown.set(usize::from(body.height).max(1));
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
    let lines: Vec<Line> = p
        .page
        .iter()
        .take(body.height as usize)
        .map(|r| row_line(r, w, p.hit == Some(r.at), t))
        .collect();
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
