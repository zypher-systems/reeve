//! Tool rows in the chat, the approval card, and the receipts rail.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use unicode_width::UnicodeWidthStr;

use reeve_core::diff::{DiffKind, FileDiff};
use reeve_core::policy::Tier;
use reeve_core::receipts::Status;

use reeve_app::safety::{CHECKS, Detail, VERIFIED_CHANGE};

use crate::draw::{pad, truncate};
use crate::theme::Theme;
use crate::view::{Pending, ToolView, View};

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
/// Diff rows shown under a finished tool call.
const CHAT_DIFF_ROWS: usize = 12;
/// Diff rows on an approval card.
const CARD_DIFF_ROWS: usize = 10;

fn badge(tier: Tier, t: &Theme) -> Span<'static> {
    Span::styled(
        format!(" {} ", tier.label()),
        Style::default()
            .fg(t.bg)
            .bg(t.tier(tier))
            .add_modifier(Modifier::BOLD),
    )
}

fn status_icon(status: Option<Status>, frame: u64, t: &Theme) -> Span<'static> {
    match status {
        None => Span::styled(
            SPINNER[(frame / 2) as usize % SPINNER.len()],
            Style::default().fg(t.amber),
        ),
        Some(Status::Ok) => Span::styled("✓", Style::default().fg(t.good)),
        Some(Status::Error) => Span::styled("✗", Style::default().fg(t.bad)),
        Some(Status::Denied) => Span::styled("⊘", Style::default().fg(t.warn)),
        Some(Status::Refused) => Span::styled("⊗", Style::default().fg(t.bad)),
    }
}

/// A tool call in the conversation: icon, tier, what, receipt; then what
/// happened, and the diff for file changes.
/// `back`: see [`reeve_app::pager::steps_back`].
pub fn tool_lines(
    tv: &ToolView,
    back: Option<usize>,
    width: usize,
    frame: u64,
    t: &Theme,
) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let receipt = match (tv.seq, tv.undoable) {
        (Some(n), true) => format!(" #{n} ↶"),
        (Some(n), false) => format!(" #{n}"),
        _ => String::new(),
    };
    let head_w = width.saturating_sub(7 + receipt.width());
    let summary_style = match tv.status {
        Some(Status::Denied | Status::Refused) => t.muted().add_modifier(Modifier::CROSSED_OUT),
        _ => Style::default().fg(t.fg),
    };
    out.push(Line::from(vec![
        status_icon(tv.status, frame, t),
        Span::raw(" "),
        badge(tv.tier, t),
        Span::raw(" "),
        Span::styled(pad(&truncate(&tv.summary, head_w), head_w), summary_style),
        Span::styled(receipt, t.ghost()),
    ]));
    let note = match tv.status {
        None => Some(if tv.tier == Tier::T0 {
            "running…".to_string()
        } else {
            "waiting for you…".to_string()
        }),
        Some(Status::Denied) => Some("you declined".to_string()),
        Some(_) if !tv.result.is_empty() => Some(tv.result.clone()),
        _ => None,
    };
    if let Some(note) = note {
        let by = match tv.approved_by.as_deref() {
            Some("yolo") => "  · yolo",
            Some("session-rule") => "  · allowed for session",
            _ => "",
        };
        let color = match tv.status {
            Some(Status::Error | Status::Refused) => t.bad,
            _ => t.dim,
        };
        out.push(Line::from(vec![
            Span::styled("  └ ", t.ghost()),
            Span::styled(
                truncate(&note, width.saturating_sub(6 + by.width())),
                Style::default().fg(color),
            ),
            Span::styled(
                by.to_string(),
                Style::default().fg(if by.contains("yolo") { t.bad } else { t.teal }),
            ),
        ]));
    }
    if let Some(d) = &tv.diff {
        let see = see_from_chat(back.unwrap_or(0));
        out.extend(diff_lines(d, width, CHAT_DIFF_ROWS, Some(&see), t));
    }
    out
}

/// How a cut diff in the chat is read whole: ⌃O opens the newest step
/// with more to show, and each `[` there the one before.
pub fn see_from_chat(back: usize) -> String {
    match back {
        0 => "ctrl+o to see all".into(),
        1 => "ctrl+o then [ to see all".into(),
        n => format!("ctrl+o then [ ×{n} to see all"),
    }
}

/// Numbered, tinted diff rows.
/// More rows than `max`: a line says how many are shown and `see` how to
/// see the rest (`None`: the caller says so itself).
pub fn diff_lines(
    d: &FileDiff,
    width: usize,
    max: usize,
    see: Option<&str>,
    t: &Theme,
) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let text_w = width.saturating_sub(10);
    for l in d.lines.iter().take(max) {
        let (mark, fg, bg) = match l.kind {
            DiffKind::Add => ("+", t.good, t.add_bg),
            DiffKind::Remove => ("−", t.bad, t.del_bg),
            DiffKind::Context => (" ", t.dim, t.panel),
            DiffKind::Gap => {
                out.push(Line::from(Span::styled("    ┊", t.ghost())));
                continue;
            }
        };
        let num = l.line.map_or(String::new(), |n| n.to_string());
        let body = truncate(&l.text.replace('\t', "    "), text_w);
        out.push(Line::from(vec![
            Span::styled(format!("  {num:>4} "), t.ghost().bg(bg)),
            Span::styled(
                format!("{mark} "),
                Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                pad(&body, text_w),
                Style::default()
                    .fg(if l.kind == DiffKind::Context {
                        t.dim
                    } else {
                        t.fg
                    })
                    .bg(bg),
            ),
        ]));
    }
    let total = reeve_app::pager::diff_total(d);
    let shown = d.lines.len().min(max);
    if let (true, Some(see)) = (total > shown, see) {
        out.push(Line::from(vec![
            Span::styled(
                format!("       … {} · ", reeve_app::pager::rows_shown(shown, total)),
                t.ghost(),
            ),
            Span::styled(see.to_string(), t.muted()),
        ]));
    }
    out
}

/// The card's rows (so its height is known before drawing).
pub(crate) fn card_lines(p: &Pending, width: usize, t: &Theme) -> Vec<Line<'static>> {
    card_lines_with(p, width, CARD_DIFF_ROWS, t)
}

/// The card's rows with at most `diff_rows` of its diff, counted as such.
fn card_lines_with(p: &Pending, width: usize, diff_rows: usize, t: &Theme) -> Vec<Line<'static>> {
    let r = &p.req;
    let mut out = Vec::new();
    let code = Style::default().fg(t.code).bg(t.code_bg);
    out.push(Line::from(vec![
        Span::styled(r.tool.clone(), t.accent()),
        Span::styled(
            if r.sudo { "  as root" } else { "" },
            Style::default().fg(t.bad).add_modifier(Modifier::BOLD),
        ),
    ]));
    for chunk in wrap_hard(&r.summary, width.saturating_sub(4)) {
        out.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(format!(" {chunk} "), code),
        ]));
    }
    // A standing order in plain words: what the owner is agreeing to. Code
    // (an AUR package's PKGBUILD) is drawn as code: cut, never reflowed.
    let safety = reeve_app::safety::Card::of(r);
    for d in &safety.details {
        let d = match d {
            Detail::Code(src) => {
                out.push(Line::from(vec![
                    Span::styled("  │ ", t.ghost()),
                    Span::styled(truncate(src, width.saturating_sub(4)), code),
                ]));
                continue;
            }
            Detail::Words(w) => w,
        };
        for (i, row) in crate::draw::plain_wrap(d, width.saturating_sub(4))
            .into_iter()
            .enumerate()
        {
            out.push(Line::from(vec![
                Span::styled(if i == 0 { "  · " } else { "    " }, t.ghost()),
                Span::styled(row, t.text()),
            ]));
        }
    }
    // An order's card shows it in words; its diff is one key away.
    if let (Some(d), false) = (&r.preview, r.details.is_empty()) {
        out.push(Line::from(vec![
            Span::styled(
                format!("  · change +{} −{}  ", d.added, d.removed),
                t.ghost(),
            ),
            Span::styled("v to see the diff", t.muted()),
        ]));
    }
    if let Some(why) = &r.why {
        out.push(Line::from(vec![
            Span::styled("why  ", t.ghost()),
            Span::styled(
                truncate(why, width.saturating_sub(5)),
                t.muted().add_modifier(Modifier::ITALIC),
            ),
        ]));
    }
    if !r.reasons.is_empty() {
        let mut spans = vec![Span::styled("risk ", t.ghost())];
        for (i, reason) in r.reasons.iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(" · ", t.ghost()));
            }
            spans.push(Span::styled(
                reason.clone(),
                Style::default().fg(t.tier(r.tier)),
            ));
        }
        out.push(Line::from(spans));
    }
    if let (Some(d), true) = (&r.preview, r.details.is_empty()) {
        // How much shows, on the line that stays when the card is cut.
        let total = reeve_app::pager::diff_total(d);
        let shown = d.lines.len().min(diff_rows);
        let mut head = vec![Span::styled(
            format!("change  +{} −{}", d.added, d.removed),
            t.ghost(),
        )];
        if total > shown {
            head.push(Span::styled(
                format!("  · {} · ", reeve_app::pager::rows_shown(shown, total)),
                t.ghost(),
            ));
            head.push(Span::styled("v to see all", t.muted()));
        }
        out.push(Line::from(head));
        out.extend(diff_lines(d, width, diff_rows, None, t));
    }
    if let Some(txn) = &safety.verified {
        out.push(Line::from(vec![
            Span::styled("✓ ", Style::default().fg(t.teal)),
            Span::styled(format!("{VERIFIED_CHANGE}  "), t.ghost()),
            Span::styled(
                truncate(&txn.goal, width.saturating_sub(19)),
                Style::default().fg(t.fg),
            ),
        ]));
        for (i, c) in txn.checks.iter().enumerate() {
            out.push(Line::from(vec![
                Span::styled(
                    if i == 0 {
                        format!("  {CHECKS} ")
                    } else {
                        " ".repeat(CHECKS.len() + 3)
                    },
                    t.ghost(),
                ),
                Span::styled(truncate(c, width.saturating_sub(9)), t.muted()),
            ]));
        }
    }
    let rb = safety.rollback;
    out.push(Line::from(vec![
        if rb.safe() {
            Span::styled("↶ ", Style::default().fg(t.teal))
        } else {
            Span::styled("! ", Style::default().fg(t.warn))
        },
        Span::styled(rb.text(), t.ghost()),
    ]));
    out.push(Line::raw(""));
    let key = |k: &str| crate::board::key(k, t);
    let label = |l: &str| Span::styled(format!(" {l}   "), t.muted());
    if let Some(reason) = &p.reason {
        // Saying why not: the line, then what ⏎ and esc do.
        out.push(Line::from(vec![
            Span::styled("why not ", t.muted()),
            Span::styled(
                format!(" {}▏", truncate_left(reason, width.saturating_sub(12))),
                Style::default().fg(t.fg).bg(t.input),
            ),
        ]));
        out.push(Line::from(vec![
            key("⏎"),
            label("deny, and Reeve reads why"),
            key("esc"),
            label("back"),
        ]));
        return out;
    }
    if r.tier == Tier::T3 {
        out.push(Line::from(vec![
            Span::styled("type ", t.muted()),
            Span::styled(
                "yes",
                Style::default().fg(t.bad).add_modifier(Modifier::BOLD),
            ),
            Span::styled(" and press ⏎ to allow it   ", t.muted()),
            Span::styled(
                format!(" {:<4}", p.typed),
                Style::default().fg(t.fg).bg(t.input),
            ),
            Span::styled("   esc deny · tab say why not", t.ghost()),
        ]));
    } else {
        // The shared key table: the controller answers from it too.
        let mut spans = Vec::new();
        for k in reeve_app::approval::keys(r) {
            spans.push(key(&reeve_app::approval::key_name(k.keys[0])));
            spans.push(label(k.label));
        }
        // What `s` would allow, just above the keys.
        if let (true, Some(scope)) = (r.can_allow_session, &r.session_scope) {
            let blank = out.pop();
            out.push(Line::from(vec![
                Span::styled("s ", Style::default().fg(t.brass)),
                Span::styled("allows for the rest of this session: ", t.ghost()),
                Span::styled(truncate(scope, width.saturating_sub(38)), t.muted()),
            ]));
            out.extend(blank);
        }
        out.push(Line::from(spans));
    }
    out
}

/// The end of `s` that fits in `w` columns: what's being typed stays in view.
fn truncate_left(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n <= w {
        return s.to_string();
    }
    let tail: String = s.chars().skip(n - w.saturating_sub(1)).collect();
    format!("…{tail}")
}

/// Rows the card needs at `width`.
pub fn approval_height(p: &Pending, width: u16) -> u16 {
    card_lines(p, width.saturating_sub(4) as usize, &Theme::brass()).len() as u16 + 3
}

/// The approval card, in place of the composer: a raised surface, its
/// question breathing so it's hard to miss. T3 is washed in red.
pub fn draw_approval(f: &mut Frame, area: Rect, v: &View, p: &Pending, t: &Theme) {
    let tier_c = t.tier(p.req.tier);
    let pulse = if v.animate {
        ((v.frame as f32 / 7.0).sin() + 1.0) / 2.0
    } else {
        1.0
    };
    let fill = if p.req.tier == Tier::T3 {
        t.mix(t.input, t.bad, 0.14)
    } else {
        t.input
    };
    f.render_widget(Clear, area);
    f.render_widget(Block::default().style(Style::default().bg(t.bg)), area);
    let inner = crate::board::surface(f, area, fill, t.bg, t);
    if inner.height == 0 {
        return;
    }
    let ask = t.mix(t.warn, t.fg, 0.35 * pulse);
    let title = Line::from(vec![
        Span::styled(
            "◐ approve?  ",
            Style::default().fg(ask).add_modifier(Modifier::BOLD),
        ),
        crate::board::tier_pill(p.req.tier, t),
        Span::styled(
            format!("  {}", p.req.tier.name()),
            Style::default().fg(tier_c),
        ),
    ]);
    f.render_widget(Paragraph::new(title), Rect { height: 1, ..inner });
    let body = Rect {
        y: inner.y + 1,
        height: inner.height.saturating_sub(1),
        ..inner
    };
    let room = body.height as usize;
    let mut lines = card_lines(p, body.width as usize, t);
    // Too tall: give up diff rows first, so the card's count of them is
    // the number on screen.
    if let (true, Some(d), true) = (lines.len() > room, &p.req.preview, p.req.details.is_empty()) {
        let over = lines.len() - room;
        let fit = d.lines.len().min(CARD_DIFF_ROWS).saturating_sub(over);
        lines = card_lines_with(p, body.width as usize, fit, t);
    }
    // Keep the keys visible if the card is still taller than the room.
    let skip = lines.len().saturating_sub(room);
    let lines: Vec<Line> = if skip > 0 {
        let keys = lines.len() - 1;
        lines[..keys.saturating_sub(skip)]
            .iter()
            .cloned()
            .chain(std::iter::once(lines[keys].clone()))
            .collect()
    } else {
        lines
    };
    f.render_widget(Paragraph::new(lines), body);
}

/// The rail's receipt feed.
pub fn receipt_lines(v: &View, width: usize, t: &Theme) -> Vec<Line<'static>> {
    if v.receipts.is_empty() {
        return vec![
            Line::from(vec![
                Span::styled("◌ ", Style::default().fg(t.faint)),
                Span::styled("No actions yet.", t.muted()),
            ]),
            Line::from(Span::styled(
                "  Every change Reeve makes lands here",
                t.ghost(),
            )),
            Line::from(Span::styled(
                "  with its tier, approval, and undo.",
                t.ghost(),
            )),
            Line::raw(""),
            Line::from(vec![
                Span::styled("  T0 ", Style::default().fg(t.dim)),
                Span::styled("observe  ", t.ghost()),
                Span::styled("T1 ", Style::default().fg(t.teal)),
                Span::styled("user  ", t.ghost()),
                Span::styled("T2 ", Style::default().fg(t.amber)),
                Span::styled("system  ", t.ghost()),
                Span::styled("T3 ", Style::default().fg(t.bad)),
                Span::styled("floor", t.ghost()),
            ]),
        ];
    }
    let mut out = Vec::new();
    for r in &v.receipts {
        let icon = status_icon(Some(r.outcome.status), 0, t);
        let undone = v.is_undone(r.seq);
        let mark = if r.undoes.is_some() {
            Span::styled(" ↺", Style::default().fg(t.teal))
        } else if r.undo.is_some() && !undone && r.outcome.status == Status::Ok {
            Span::styled(" ↶", Style::default().fg(t.teal))
        } else {
            Span::raw("")
        };
        let target = if r.tool == "undo" {
            format!("undo {}", r.target())
        } else {
            r.target()
        };
        let name_w = width.saturating_sub(7 + 4 + 8 + 3);
        let target_style = if undone {
            t.ghost().add_modifier(Modifier::CROSSED_OUT)
        } else {
            t.muted()
        };
        out.push(Line::from(vec![
            Span::styled(format!("{:>4} ", format!("#{}", r.seq)), t.ghost()),
            icon,
            Span::raw(" "),
            Span::styled(
                r.tier.label().to_string(),
                Style::default().fg(t.tier(r.tier)),
            ),
            Span::raw(" "),
            Span::styled(
                pad(&truncate(&short_tool(&r.tool), 8), 8),
                Style::default().fg(t.fg),
            ),
            Span::styled(truncate(&target, name_w), target_style),
            mark,
        ]));
    }
    out
}

fn short_tool(tool: &str) -> String {
    match tool {
        "change_begin" => "begin".into(),
        "change_commit" => "verify".into(),
        _ => tool.strip_prefix("fs_").unwrap_or(tool).to_string(),
    }
}

fn wrap_hard(s: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut out = Vec::new();
    for line in s.lines() {
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            continue;
        }
        for chunk in chars.chunks(width) {
            out.push(chunk.iter().collect());
        }
        if out.len() >= 6 {
            out.truncate(6);
            out.push("… v to see all".into());
            break;
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::draw;
    use crate::view::{Speaker, View};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use reeve_core::agent::{AgentEvent, ApprovalRequest};
    use reeve_core::diff::diff;
    use reeve_observer::HostInfo;

    fn render(v: &View) -> String {
        let mut term = Terminal::new(TestBackend::new(150, 44)).unwrap();
        term.draw(|f| draw(f, v, &Theme::brass())).unwrap();
        let buf = term.backend().buffer().clone();
        (0..44)
            .map(|y| (0..150).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
            .collect()
    }

    fn req(tier: Tier) -> ApprovalRequest {
        ApprovalRequest {
            tool: "fs_edit".into(),
            summary: "edit ~/.bashrc".into(),
            tier,
            reasons: vec!["changes your files".into()],
            sudo: false,
            why: Some("add an alias".into()),
            preview: Some(diff("a\nb\n", "a\nc\n", 20)),
            undoable: true,
            can_allow_session: tier == Tier::T1,
            session_scope: (tier == Tier::T1).then(|| "writes in ~".to_string()),
            can_allow_turn: tier == Tier::T1,
            txn: None,
            command: None,
            paths: vec!["/home/u/.bashrc".into()],
            details: Vec::new(),
        }
    }

    /// However short the card is cut, its count is the rows it shows.
    #[test]
    fn a_cut_cards_count_is_what_it_shows() {
        let home = tempfile::tempdir().unwrap();
        let new: String = (0..2000).map(|i| format!("row {i}\n")).collect();
        let mut r = req(Tier::T1);
        r.preview = Some(reeve_core::diff::diff_kept(
            "",
            &new,
            400,
            Some(&home.path().join("s")),
        ));
        let p = Pending {
            req: r,
            typed: String::new(),
            reason: None,
            id: 1,
        };
        for h in [8u16, 10, 12, 14, 16, 18, 22] {
            let mut term = Terminal::new(TestBackend::new(80, h)).unwrap();
            let v = View::new(HostInfo::default());
            term.draw(|f| draw_approval(f, f.area(), &v, &p, &Theme::brass()))
                .unwrap();
            let buf = term.backend().buffer().clone();
            let s: String = (0..h)
                .map(|y| (0..80).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
                .collect();
            let drawn = s.lines().filter(|l| l.contains(" + row ")).count();
            // Too short for even the change line: no rows either.
            let said: usize = match s.split_once(" of 2,000 rows") {
                Some((a, _)) => a
                    .rsplit("· ")
                    .next()
                    .and_then(|n| n.trim().parse().ok())
                    .expect("a number"),
                None => 0,
            };
            assert_eq!(said, drawn, "height {h}:\n{s}");
            if h >= 14 {
                assert!(drawn > 0, "height {h}:\n{s}");
            }
        }
    }

    #[test]
    fn the_card_replaces_the_composer_and_shows_the_change() {
        let mut v = View::new(HostInfo::default());
        v.chat = true;
        v.push(Speaker::User, "add an alias");
        v.approval = Some(Pending {
            req: req(Tier::T1),
            typed: String::new(),
            reason: None,
            id: 0,
        });
        let s = render(&v);
        for needle in [
            "approve?",
            "T1",
            "edit ~/.bashrc",
            "add an alias",
            "+ c",
            "− b",
            "yes to the rest of this request",
            "this session",
            "allows for the rest of this session: writes in ~",
            "a copy is kept",
        ] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
        assert!(!s.contains("Ask Reeve"), "the composer should be hidden");
    }

    #[test]
    fn an_order_is_asked_about_in_plain_words() {
        let mut v = View::new(HostInfo::default());
        v.chat = true;
        v.push(Speaker::User, "clear my thumbnails every sunday");
        let mut r = req(Tier::T2);
        r.tool = "order_save".into();
        r.summary = "new standing order “Clear thumbnails”".into();
        r.details = vec![
            "Runs every Sunday at 03:00.".into(),
            "May change up to T1 (your files and user services), only by files in `~/.cache/thumbnails/**`.".into(),
        ];
        v.approval = Some(Pending {
            req: r,
            typed: String::new(),
            reason: None,
            id: 0,
        });
        let s = render(&v);
        for needle in [
            "new standing order",
            "Runs every Sunday at 03:00.",
            "approve",
            "deny",
        ] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
        assert!(
            !s.contains("− b"),
            "the plain words stand in for the file's diff"
        );
        assert!(!s.contains("yes to the rest"));
    }

    /// The key line is the shared table's (`reeve_app::approval`), the
    /// one the window's focused card answers from.
    #[test]
    fn the_key_line_is_the_shared_tables() {
        for tier in [Tier::T1, Tier::T3] {
            let mut v = View::new(HostInfo::default());
            v.chat = true;
            v.push(Speaker::User, "tidy my shell");
            let r = req(tier);
            let table = reeve_app::approval::keys(&r);
            v.approval = Some(Pending {
                req: r,
                typed: String::new(),
                reason: None,
                id: 0,
            });
            let s = render(&v);
            let line = s
                .lines()
                .find(|l| l.contains("say why not"))
                .unwrap_or_else(|| panic!("{tier:?}: no key line\n{s}"));
            if tier == Tier::T3 {
                assert!(!line.contains("approve"), "{line}");
                assert!(line.contains("esc deny"), "{line}");
                continue;
            }
            // Keys are drawn as caps (` ⏎ `): compare the words.
            let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut at = 0;
            for k in &table {
                let words = format!("{} {}", reeve_app::approval::key_name(k.keys[0]), k.label);
                let found = line[at..]
                    .find(&words)
                    .unwrap_or_else(|| panic!("{words:?} not in order in {line}"));
                at += found + words.len();
            }
        }
    }

    #[test]
    fn a_verified_change_says_so_on_the_card() {
        let mut v = View::new(HostInfo::default());
        v.chat = true;
        v.push(Speaker::User, "fix bluetooth");
        let mut r = req(Tier::T2);
        r.txn = Some(reeve_core::txn::TxnBrief {
            goal: "bluetooth works again".into(),
            checks: vec!["bluetooth.service is active".into()],
        });
        v.approval = Some(Pending {
            req: r,
            typed: String::new(),
            reason: None,
            id: 0,
        });
        let s = render(&v);
        for needle in [
            "verified change",
            "bluetooth works again",
            "bluetooth.service is active",
            "rolled back automatically",
        ] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
    }

    #[test]
    fn privacy_shows_what_was_masked_without_showing_secrets() {
        use reeve_core::privacy::{Level, Masker};
        let mut m = Masker::with(
            Level::Standard,
            Some("zypher".into()),
            Some("nexus".into()),
            &[],
        );
        m.mask("OPENAI_API_KEY=sk-proj-abcdefghijklmnopqrstuvwxyz0123 from 203.0.113.9");
        let state = reeve_core::agent::PrivacyState {
            level: m.level(),
            entries: m.entries().to_vec(),
        };
        let mut v = View::new(HostInfo::default());
        v.chat = true;
        v.apply(AgentEvent::Privacy(Box::new(state.clone())));
        v.overlays.push(crate::overlay::Overlay::Privacy(
            crate::overlay::PrivacyPanel {
                cfg: reeve_core::config::PrivacyConfig::default(),
                state: Some(state),
                local: false,
                openrouter: true,
                scroll: 0,
                note: None,
            },
        ));
        let s = render(&v);
        for needle in [
            "4 masked",
            "<secret1>",
            "sk-p…23",
            "<ip1>",
            "203.0.113.9",
            "no training on prompts",
            "strict",
        ] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
        assert!(!s.contains("abcdefghijklmnop"), "{s}");
    }

    #[test]
    fn the_floor_asks_for_a_typed_yes() {
        let mut v = View::new(HostInfo::default());
        v.chat = true;
        v.push(Speaker::User, "x");
        let mut r = req(Tier::T3);
        r.summary = "rm -rf ~".into();
        v.approval = Some(Pending {
            req: r,
            typed: "ye".into(),
            reason: None,
            id: 0,
        });
        let s = render(&v);
        assert!(
            s.contains("type yes") && s.contains("ye") && !s.contains("allow for this session"),
            "{s}"
        );
    }

    #[test]
    fn tab_says_why_not_on_the_card() {
        let mut v = View::new(HostInfo::default());
        v.chat = true;
        v.push(Speaker::User, "x");
        v.approval = Some(Pending {
            req: req(Tier::T1),
            typed: String::new(),
            reason: None,
            id: 0,
        });
        assert!(render(&v).contains("say why not"));
        v.approval.as_mut().unwrap().reason = Some("not on a weekday".into());
        let s = render(&v);
        assert!(
            s.contains("why not") && s.contains("not on a weekday"),
            "{s}"
        );
        assert!(
            s.contains("Reeve reads why") && !s.contains("approve "),
            "{s}"
        );
    }

    #[test]
    fn tool_rows_show_status_tier_and_receipt() {
        let mut v = View::new(HostInfo::default());
        v.chat = true;
        v.push(Speaker::User, "check");
        v.apply(AgentEvent::TurnStarted);
        v.apply(AgentEvent::ToolStarted {
            id: "1".into(),
            tool: "shell".into(),
            tier: Tier::T0,
            summary: "systemctl --failed".into(),
        });
        let args =
            reeve_core::receipts::Receipt::draft("s", "x", Default::default(), Tier::T0).args;
        let mut receipt = reeve_core::receipts::Receipt::draft("s", "shell", args, Tier::T0);
        receipt.seq = 7;
        receipt.approved_by = "policy".into();
        v.apply(AgentEvent::ToolFinished {
            id: "1".into(),
            status: Status::Ok,
            summary: "exit 0 · 5 units failed".into(),
            diff: None,
            output: None,
            receipt: Some(Box::new(receipt)),
        });
        let s = render(&v);
        assert!(
            s.contains("✓")
                && s.contains("systemctl --failed")
                && s.contains("#7")
                && s.contains("5 units failed"),
            "{s}"
        );
        assert_eq!(v.receipts.len(), 1);
    }
}
