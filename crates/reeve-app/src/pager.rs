//! The pager: an approval's whole diff, or everything a tool said, read a
//! page at a time. Both front ends drive this one: the TUI's `v` and ⌃O,
//! the window's "See all N rows" and "Show full output". It only reads:
//! nothing in here answers an approval, and closing it leaves the card
//! where it was.

use std::cell::Cell;
use std::path::PathBuf;

use reeve_core::diff::{DiffKind, DiffLine, FileDiff};

use crate::key::{KeyCode, KeyEvent, KeyModifiers};
use crate::view::{Pending, ToolView};

/// Rows read from disk at a time: the window's page, and more than any
/// terminal is tall.
pub const CHUNK: usize = 500;
/// Rows a page moves until the TUI has drawn one (and said how tall).
const PAGE: usize = 20;
/// Longest search.
const QUERY_MAX: usize = 200;

/// What a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RowKind {
    /// Unchanged context.
    Context,
    /// Added.
    Add,
    /// Removed.
    Remove,
    /// Lines skipped between hunks.
    Gap,
    /// A line of output.
    Text,
}

/// One row as both front ends draw it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Row {
    /// Its row number in the whole, from 0.
    pub at: usize,
    pub kind: RowKind,
    /// The file's line number, for a diff.
    pub line: Option<usize>,
    pub text: String,
}

impl Row {
    fn diff(at: usize, l: DiffLine) -> Row {
        Row {
            at,
            kind: match l.kind {
                DiffKind::Context => RowKind::Context,
                DiffKind::Add => RowKind::Add,
                DiffKind::Remove => RowKind::Remove,
                DiffKind::Gap => RowKind::Gap,
            },
            line: l.line,
            text: l.text,
        }
    }

    fn text(at: usize, text: String) -> Row {
        Row {
            at,
            kind: RowKind::Text,
            line: None,
            text,
        }
    }
}

/// What the pager was opened on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum About {
    /// The approval card with this number.
    Approval(u64),
    /// The chat's tool call with this provider id.
    Tool(String),
}

/// Where the rows come from.
#[derive(Debug, Clone, PartialEq)]
enum Source {
    /// A diff: every row in the file when one was kept, else the rows held.
    Diff {
        rows: Vec<DiffLine>,
        file: Option<PathBuf>,
    },
    /// Lines of output, kept on disk.
    File(PathBuf),
    /// Lines held (an approval's full request).
    Lines(Vec<String>),
}

/// The pager.
#[derive(Debug, Clone)]
pub struct Pager {
    /// What it shows, in a few words.
    pub title: String,
    pub about: About,
    source: Source,
    /// Rows in all.
    pub total: usize,
    /// The first row on screen.
    pub top: usize,
    /// Rows from `top` on, at most [`CHUNK`].
    pub page: Vec<Row>,
    /// Rows the TUI showed last frame: how far a page moves.
    pub shown: Cell<usize>,
    /// The search, as typed.
    pub query: String,
    /// The search is being typed.
    pub typing: bool,
    /// The row the search found.
    pub hit: Option<usize>,
    /// What to say: no match, a file that couldn't be read, rows not kept.
    pub note: Option<String>,
}

/// What a key did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Stay open.
    Stay,
    /// Close it.
    Close,
    /// The tool call before this one (chat results only).
    Older,
    /// The tool call after this one.
    Newer,
}

/// `10 of 214 rows`: how much of a diff a card shows.
pub fn rows_shown(shown: usize, total: usize) -> String {
    format!("{} of {} rows", group(shown), group(total))
}

/// The window's button on a diff: `See all 214 rows`.
pub fn see_all(total: usize) -> String {
    format!("See all {} rows", group(total))
}

/// The window's button on a tool's result.
pub const SHOW_OUTPUT: &str = "Show full output";

/// `2,000`.
fn group(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Rows a diff has in all (an older one, sent before `total` was kept,
/// counts what it holds).
pub fn diff_total(d: &FileDiff) -> usize {
    d.total.max(d.lines.len())
}

/// A tool call has something more to show than its card does.
pub fn has_more(t: &ToolView) -> bool {
    t.output.is_some() || t.diff.as_ref().is_some_and(|d| !d.lines.is_empty())
}

impl Pager {
    fn new(title: String, about: About, source: Source) -> Pager {
        let mut p = Pager {
            title,
            about,
            total: 0,
            source,
            top: 0,
            page: Vec::new(),
            shown: Cell::new(PAGE),
            query: String::new(),
            typing: false,
            hit: None,
            note: None,
        };
        p.total = match &p.source {
            Source::Diff { rows, file: None } => rows.len(),
            Source::Diff {
                file: Some(f),
                rows,
            } => reeve_core::paged::count(f).unwrap_or_else(|_| {
                p.note = Some("the full diff is gone from scratch; these are the rows kept".into());
                rows.len()
            }),
            Source::File(f) => match reeve_core::paged::count(f) {
                Ok(n) => n,
                Err(e) => {
                    p.note = Some(format!("couldn't read the output: {e}"));
                    0
                }
            },
            Source::Lines(l) => l.len(),
        };
        // The file couldn't be read: what's held is what there is.
        if p.note.is_some() {
            if let Source::Diff { file, .. } = &mut p.source {
                *file = None;
            }
        }
        p.load();
        p
    }

    /// An approval card's whole diff, or with none its whole request.
    pub fn for_approval(p: &Pending) -> Pager {
        let r = &p.req;
        let about = About::Approval(p.id);
        if let Some(d) = &r.preview {
            let mut pg = Pager::new(
                format!("{} · {} rows", r.summary, group(diff_total(d))),
                about,
                Source::Diff {
                    rows: d.lines.clone(),
                    file: d.full.clone(),
                },
            );
            if d.truncated && d.full.is_none() && pg.note.is_none() {
                pg.note = Some(format!(
                    "only the first {} rows were kept",
                    group(d.lines.len())
                ));
            }
            return pg;
        }
        let mut lines: Vec<String> = r
            .command
            .as_deref()
            .unwrap_or(&r.summary)
            .lines()
            .map(str::to_string)
            .collect();
        if !r.paths.is_empty() {
            lines.push(String::new());
            lines.extend(r.paths.iter().cloned());
        }
        if !r.details.is_empty() {
            lines.push(String::new());
            lines.extend(r.details.iter().map(|d| {
                d.strip_prefix(reeve_core::pacman::CODE)
                    .unwrap_or(d)
                    .to_string()
            }));
        }
        Pager::new(r.summary.clone(), about, Source::Lines(lines))
    }

    /// A tool call in the chat: its whole diff, else everything it said.
    pub fn for_tool(t: &ToolView) -> Option<Pager> {
        let about = About::Tool(t.id.clone());
        if let Some(d) = t.diff.as_ref().filter(|d| !d.lines.is_empty()) {
            return Some(Pager::new(
                format!("{} · {} rows", t.summary, group(diff_total(d))),
                about,
                Source::Diff {
                    rows: d.lines.clone(),
                    file: d.full.clone(),
                },
            ));
        }
        let f = t.output.clone()?;
        Some(Pager::new(
            format!("{} · output", t.summary),
            about,
            Source::File(f),
        ))
    }

    /// Read the page at `top`.
    fn load(&mut self) {
        let from = self.top;
        self.page = match &self.source {
            Source::Diff { file: Some(f), .. } => match reeve_core::paged::rows(f, from, CHUNK) {
                Ok(rows) => rows
                    .iter()
                    .enumerate()
                    .map(|(i, r)| Row::diff(from + i, DiffLine::decode(r)))
                    .collect(),
                Err(e) => {
                    self.note = Some(format!("couldn't read the diff: {e}"));
                    Vec::new()
                }
            },
            Source::Diff { rows, file: None } => rows
                .iter()
                .enumerate()
                .skip(from)
                .take(CHUNK)
                .map(|(i, l)| Row::diff(i, l.clone()))
                .collect(),
            Source::File(f) => match reeve_core::paged::rows(f, from, CHUNK) {
                Ok(rows) => rows
                    .into_iter()
                    .enumerate()
                    .map(|(i, r)| Row::text(from + i, r))
                    .collect(),
                Err(e) => {
                    self.note = Some(format!("couldn't read the output: {e}"));
                    Vec::new()
                }
            },
            Source::Lines(l) => l
                .iter()
                .enumerate()
                .skip(from)
                .take(CHUNK)
                .map(|(i, t)| Row::text(i, t.clone()))
                .collect(),
        };
    }

    /// The first row of the last page.
    fn last_top(&self) -> usize {
        self.total.saturating_sub(self.shown.get().max(1))
    }

    /// Show from row `top` (kept on the last page).
    pub fn go(&mut self, top: usize) {
        let top = top.min(self.last_top());
        if top != self.top || self.page.is_empty() {
            self.top = top;
            self.load();
        }
    }

    /// The last page.
    pub fn end(&mut self) {
        self.go(usize::MAX);
    }

    /// Rows shown: `rows 1–20 of 2,000`.
    pub fn position(&self) -> String {
        if self.total == 0 {
            return "nothing to show".into();
        }
        let last = (self.top + self.shown.get().max(1)).min(self.total);
        format!(
            "rows {}–{} of {}",
            group(self.top + 1),
            group(last),
            group(self.total)
        )
    }

    /// Search for `query` (case aside) from the row after the last hit (or
    /// the top), or before it going `back`, wrapping round. The page moves
    /// to what it finds.
    pub fn find(&mut self, query: &str, back: bool) {
        let q = query.trim().to_lowercase();
        self.query = query.chars().take(QUERY_MAX).collect();
        if q.is_empty() {
            self.hit = None;
            self.note = None;
            return;
        }
        let from = self.hit.unwrap_or_else(|| {
            // From the top, the top row itself counts.
            if back {
                self.top
            } else {
                self.top.wrapping_sub(1)
            }
        });
        let has = |t: &str| t.to_lowercase().contains(&q);
        let found = match &self.source {
            Source::Diff { file: Some(f), .. } => {
                reeve_core::paged::find(f, from, back, |r| has(&DiffLine::decode(r).text)).ok()
            }
            Source::File(f) => reeve_core::paged::find(f, from, back, has).ok(),
            Source::Diff { rows, file: None } => {
                Some(start_find(rows, from, back, |l| has(&l.text)))
            }
            Source::Lines(l) => Some(start_find(l, from, back, |t| has(t))),
        }
        .flatten();
        match found {
            Some(i) => {
                self.hit = Some(i);
                self.note = None;
                // The hit a third of the way down, so what leads to it shows.
                let lead = self.shown.get() / 3;
                if i < self.top || i >= self.top + self.shown.get() {
                    self.go(i.saturating_sub(lead));
                }
            }
            None => {
                self.hit = None;
                self.note = Some(format!("no row has “{}”", query.trim()));
            }
        }
    }

    /// A key, the TUI's.
    pub fn on_key(&mut self, k: KeyEvent) -> Step {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if self.typing {
            match k.code {
                KeyCode::Enter => {
                    self.typing = false;
                    self.hit = None;
                    let q = self.query.clone();
                    self.find(&q, false);
                }
                KeyCode::Esc => self.typing = false,
                KeyCode::Backspace => {
                    self.query.pop();
                }
                KeyCode::Char(c) if !ctrl => {
                    if self.query.chars().count() < QUERY_MAX {
                        self.query.push(c);
                    }
                }
                _ => {}
            }
            return Step::Stay;
        }
        let page = self.shown.get().max(1);
        match k.code {
            KeyCode::Esc | KeyCode::Char('q') => return Step::Close,
            KeyCode::Char('c') if ctrl => return Step::Close,
            KeyCode::Up | KeyCode::Char('k') => self.go(self.top.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Enter => self.go(self.top + 1),
            KeyCode::PageUp | KeyCode::Char('b') => self.go(self.top.saturating_sub(page)),
            KeyCode::PageDown | KeyCode::Char(' ') => self.go(self.top + page),
            KeyCode::Home | KeyCode::Char('g') => self.go(0),
            KeyCode::End | KeyCode::Char('G') => self.end(),
            KeyCode::Char('/') => {
                self.typing = true;
                self.query.clear();
                self.hit = None;
                self.note = None;
            }
            KeyCode::Char('n') => {
                let q = self.query.clone();
                self.find(&q, false);
            }
            KeyCode::Char('N') => {
                let q = self.query.clone();
                self.find(&q, true);
            }
            KeyCode::Char('[') if matches!(self.about, About::Tool(_)) => return Step::Older,
            KeyCode::Char(']') if matches!(self.about, About::Tool(_)) => return Step::Newer,
            _ => {}
        }
        Step::Stay
    }

    /// Pasted text goes into the search being typed.
    pub fn on_paste(&mut self, s: &str) {
        if self.typing {
            crate::overlay::paste_line(&mut self.query, s, QUERY_MAX);
        }
    }
}

/// [`reeve_core::paged::find_in`], where `from` may be "before the first
/// row" (`usize::MAX`, from `0.wrapping_sub(1)`).
fn start_find<T>(items: &[T], from: usize, back: bool, hit: impl Fn(&T) -> bool) -> Option<usize> {
    if from == usize::MAX {
        // Forward from before the start: the first row counts.
        return items.iter().position(hit);
    }
    reeve_core::paged::find_in(items, from, back, hit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_core::agent::ApprovalRequest;
    use reeve_core::policy::Tier;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    pub(crate) fn big(home: &std::path::Path, rows: usize) -> FileDiff {
        let new: String = (0..rows).map(|i| format!("row {i}\n")).collect();
        reeve_core::diff::diff_kept("", &new, 400, Some(&home.join("s")))
    }

    pub(crate) fn pending(preview: Option<FileDiff>) -> Pending {
        Pending {
            req: ApprovalRequest {
                tool: "fs_write".into(),
                summary: "rewrite ~/big.txt".into(),
                tier: Tier::T1,
                reasons: vec!["changes your files".into()],
                sudo: false,
                why: None,
                preview,
                undoable: true,
                can_allow_session: false,
                session_scope: None,
                can_allow_turn: true,
                command: None,
                paths: vec![],
                txn: None,
                details: vec![],
            },
            typed: String::new(),
            reason: None,
            id: 42,
        }
    }

    #[test]
    fn a_two_thousand_row_diff_reads_to_its_end() {
        let home = tempfile::tempdir().unwrap();
        let d = big(home.path(), 2000);
        assert_eq!(d.lines.len(), 400, "the card holds 400");
        let mut p = Pager::for_approval(&pending(Some(d)));
        assert_eq!(p.total, 2000);
        assert_eq!(p.about, About::Approval(42));
        assert!(p.title.contains("2,000 rows"), "{}", p.title);
        p.shown.set(20);
        // Page down until it stops moving.
        let mut last = usize::MAX;
        while p.top != last {
            last = p.top;
            p.on_key(key(KeyCode::PageDown));
        }
        assert_eq!(p.top, 1980);
        let shown: Vec<&str> = p.page.iter().take(20).map(|r| r.text.as_str()).collect();
        assert_eq!(shown.last(), Some(&"row 1999"));
        assert_eq!(p.page[19].line, Some(2000));
        assert_eq!(p.page[19].kind, RowKind::Add);
        assert_eq!(p.position(), "rows 1,981–2,000 of 2,000");
        p.on_key(key(KeyCode::Home));
        assert_eq!(p.page[0].text, "row 0");
        p.on_key(key(KeyCode::End));
        assert_eq!(p.top, 1980);
    }

    #[test]
    fn search_finds_past_the_cap_and_wraps() {
        let home = tempfile::tempdir().unwrap();
        let mut p = Pager::for_approval(&pending(Some(big(home.path(), 2000))));
        p.shown.set(30);
        for c in "/ROW 1777".chars() {
            p.on_key(key(KeyCode::Char(c)));
        }
        assert!(p.typing);
        p.on_key(key(KeyCode::Enter));
        assert!(!p.typing);
        assert_eq!(p.hit, Some(1777));
        assert!(p.top <= 1777 && 1777 < p.top + 30, "the hit is on screen");
        assert_eq!(
            p.page
                .iter()
                .find(|r| r.at == 1777)
                .map(|r| r.text.as_str()),
            Some("row 1777")
        );
        // Only one row has it: n comes back round to it.
        p.on_key(key(KeyCode::Char('n')));
        assert_eq!(p.hit, Some(1777));
        p.find("row 5", false);
        assert_eq!(p.hit, Some(5));
        p.find("row 5", false);
        assert_eq!(p.hit, Some(50));
        p.find("row 5", true);
        assert_eq!(p.hit, Some(5));
        p.find("row 5", true);
        assert_eq!(p.hit, Some(599), "back past the start wraps to the end");
        p.find("nowhere", false);
        assert_eq!(p.hit, None);
        assert!(p.note.as_deref().unwrap().contains("nowhere"));
    }

    #[test]
    fn esc_closes_the_search_then_the_pager() {
        let mut p = Pager::for_approval(&pending(None));
        p.on_key(key(KeyCode::Char('/')));
        assert_eq!(p.on_key(key(KeyCode::Esc)), Step::Stay, "ends the typing");
        assert!(!p.typing);
        assert_eq!(p.on_key(key(KeyCode::Esc)), Step::Close);
        // Answer keys do nothing here.
        let mut p = Pager::for_approval(&pending(None));
        for c in ['y', 'a', 's'] {
            assert_eq!(p.on_key(key(KeyCode::Char(c))), Step::Stay);
        }
    }

    #[test]
    fn a_request_with_no_diff_shows_its_whole_command() {
        let mut pend = pending(None);
        pend.req.command = Some((0..30).map(|i| format!("step {i}\n")).collect());
        pend.req.details = vec![format!("{}a line of code", reeve_core::pacman::CODE)];
        let p = Pager::for_approval(&pend);
        assert_eq!(p.total, 32);
        assert_eq!(p.page[29].text, "step 29");
        assert_eq!(p.page[31].text, "a line of code");
        assert_eq!(p.page[0].kind, RowKind::Text);
    }

    #[test]
    fn a_tool_result_shows_everything_it_said() {
        let home = tempfile::tempdir().unwrap();
        let out: String = (0..3000).map(|i| format!("out {i}\n")).collect();
        let f = reeve_core::paged::keep_text(&home.path().join("s"), &out).unwrap();
        let t = ToolView {
            id: "c1".into(),
            tool: "shell".into(),
            tier: Tier::T0,
            summary: "journalctl -b".into(),
            status: Some(reeve_core::receipts::Status::Ok),
            result: "exit 0".into(),
            diff: None,
            output: Some(f),
            seq: Some(3),
            undoable: false,
            approved_by: None,
        };
        assert!(has_more(&t));
        let mut p = Pager::for_tool(&t).unwrap();
        assert_eq!((p.total, p.about.clone()), (3000, About::Tool("c1".into())));
        p.end();
        assert_eq!(p.page.last().unwrap().text, "out 2999");
        assert_eq!(p.on_key(key(KeyCode::Char('['))), Step::Older);
        let none = ToolView { output: None, ..t };
        assert!(!has_more(&none) && Pager::for_tool(&none).is_none());
    }

    #[test]
    fn a_missing_file_says_so_and_shows_what_was_held() {
        let home = tempfile::tempdir().unwrap();
        let mut d = big(home.path(), 900);
        std::fs::remove_file(d.full.as_ref().unwrap()).unwrap();
        d.total = 900;
        let mut p = Pager::for_approval(&pending(Some(d)));
        assert_eq!(p.total, 400);
        assert!(p.note.is_some());
        p.end();
        assert_eq!(p.page.last().unwrap().text, "row 399");
    }

    #[test]
    fn counts_read_well() {
        assert_eq!(rows_shown(10, 214), "10 of 214 rows");
        assert_eq!(see_all(2000), "See all 2,000 rows");
        assert_eq!(group(1234567), "1,234,567");
        assert_eq!(group(999), "999");
    }
}
