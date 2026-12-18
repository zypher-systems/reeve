//! The pager: an approval's whole diff, or everything a tool said, read a
//! page at a time. Both front ends drive this one: the TUI's `v` and ⌃O,
//! the window's "See all N rows" and "Show full output". It only reads:
//! nothing in here answers an approval, and closing it leaves the card
//! where it was.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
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
/// Columns the TUI draws before an output row's text: the hit's mark.
pub const GUTTER_TEXT: usize = 2;
/// Columns the TUI draws before a diff row's text: the hit's mark, the
/// line number and the sign.
pub const GUTTER_DIFF: usize = 9;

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
            text: visible(l.text),
        }
    }

    fn text(at: usize, text: String) -> Row {
        Row {
            at,
            kind: RowKind::Text,
            line: None,
            text: visible(text),
        }
    }
}

/// `s` with nothing in it a terminal would act on: each control
/// character but tab (which [`Pager::pieces`] expands) as its visible
/// picture (ESC as ␛, DEL as ␡; the C1 set as �). A tool's output or a
/// file's diff can hold escape sequences, and the TUI writes rows into
/// the terminal's cells as they are: unshown, they could clear the screen,
/// set the title or the clipboard. The window shows the same pictures.
pub fn visible(s: String) -> String {
    if !s.chars().any(|c| c != '\t' && c.is_control()) {
        return s;
    }
    s.chars()
        .map(|c| match c {
            '\t' => c,
            '\u{0}'..='\u{1f}' => char::from_u32(0x2400 + c as u32).unwrap_or('\u{fffd}'),
            '\u{7f}' => '\u{2421}',
            c if c.is_control() => '\u{fffd}',
            c => c,
        })
        .collect()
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
    /// Rows the TUI showed last frame (some maybe in part); the window
    /// sets it to [`CHUNK`].
    pub shown: Cell<usize>,
    /// Columns the TUI wraps rows at, gutter included: its body's width.
    /// 0, the window's: no wrapping here (the page wraps rows itself).
    pub wrap: Cell<usize>,
    /// Screen lines the TUI's body holds: how far a page moves.
    pub lines: Cell<usize>,
    /// Wrapped lines of row `top` scrolled past: a row taller than the
    /// screen is read a line at a time like the rest.
    pub skip: usize,
    /// The search, as typed.
    pub query: String,
    /// The search is being typed.
    pub typing: bool,
    /// The row the search found.
    pub hit: Option<usize>,
    /// What to say: no match, a file that couldn't be read, rows not kept.
    pub note: Option<String>,
    /// Where the kept file's rows start, so a page far down it isn't read
    /// from the top.
    index: Option<reeve_core::paged::Index>,
    /// Screen lines each row takes, by row, at the width in front:
    /// a long row is wrapped once, not on every line scrolled.
    heights: RefCell<(usize, HashMap<usize, usize>)>,
    /// [`Pager::last_pos`] for (wrap, room).
    last: Cell<Option<(usize, usize, usize, usize)>>,
    /// The (wrap, room) the position was last fitted to: see
    /// [`Pager::refit`].
    fit: (usize, usize),
    /// Counts up with every page read, across pagers: the window resends
    /// the rows only when it moves.
    pub serial: u64,
}

/// The next page's [`Pager::serial`].
fn next_serial() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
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

/// For each chat entry, how many steps back from the newest the pager's
/// "open the newest" (the TUI's ⌃O) and then "older" (`[`) take to reach
/// it: 0 is the one it opens. `None`: no tool call with more to show.
pub fn steps_back(entries: &[crate::view::Entry]) -> Vec<Option<usize>> {
    let mut left = entries
        .iter()
        .filter(|e| e.tool.as_ref().is_some_and(has_more))
        .count();
    entries
        .iter()
        .map(|e| {
            e.tool.as_ref().filter(|t| has_more(t)).map(|_| {
                left -= 1;
                left
            })
        })
        .collect()
}

impl Pager {
    fn new(title: String, about: About, source: Source) -> Pager {
        let mut p = Pager {
            title: visible(title),
            about,
            total: 0,
            source,
            top: 0,
            page: Vec::new(),
            shown: Cell::new(PAGE),
            wrap: Cell::new(0),
            lines: Cell::new(PAGE),
            skip: 0,
            query: String::new(),
            typing: false,
            hit: None,
            note: None,
            index: None,
            heights: RefCell::new((0, HashMap::new())),
            last: Cell::new(None),
            fit: (0, PAGE),
            serial: 0,
        };
        p.total = match &p.source {
            Source::Diff { rows, file: None } => rows.len(),
            Source::Diff {
                file: Some(f),
                rows,
            } => match reeve_core::paged::index(f) {
                Ok(ix) => {
                    let n = ix.rows;
                    p.index = Some(ix);
                    n
                }
                Err(_) => {
                    p.note =
                        Some("the full diff is gone from scratch; these are the rows kept".into());
                    rows.len()
                }
            },
            Source::File(f) => match reeve_core::paged::index(f) {
                Ok(ix) => {
                    let n = ix.rows;
                    p.index = Some(ix);
                    n
                }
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

    /// `n` rows of a kept file from row `from`, by its index.
    fn file_rows(
        &self,
        f: &std::path::Path,
        from: usize,
        n: usize,
    ) -> std::io::Result<Vec<String>> {
        match &self.index {
            Some(ix) => reeve_core::paged::rows_at(f, ix, from, n),
            None => reeve_core::paged::rows(f, from, n),
        }
    }

    /// Read the page at `top`.
    fn load(&mut self) {
        let from = self.top;
        self.serial = next_serial();
        self.page = match &self.source {
            Source::Diff { file: Some(f), .. } => match self.file_rows(f, from, CHUNK) {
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
            Source::File(f) => match self.file_rows(f, from, CHUNK) {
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

    /// Row `i`: borrowed from the page when it's there.
    fn row_at(&self, i: usize) -> Option<Cow<'_, Row>> {
        if let Some(r) = i.checked_sub(self.top).and_then(|k| self.page.get(k)) {
            return Some(Cow::Borrowed(r));
        }
        self.read(i, 1).into_iter().next().map(Cow::Owned)
    }

    /// Screen lines row `i` takes (1 past the end).
    fn height_at(&self, i: usize) -> usize {
        if self.wrap.get() == 0 {
            return 1;
        }
        if let Some(h) = self.cached(i) {
            return h;
        }
        self.row_at(i).map_or(1, |r| self.height(&r))
    }

    /// Row `i`'s height, when known at this width.
    fn cached(&self, i: usize) -> Option<usize> {
        let c = self.heights.borrow();
        (c.0 == self.wrap.get())
            .then(|| c.1.get(&i).copied())
            .flatten()
    }

    /// `n` rows from row `from`, without moving the page.
    fn read(&self, from: usize, n: usize) -> Vec<Row> {
        match &self.source {
            Source::Diff { file: Some(f), .. } => self
                .file_rows(f, from, n)
                .unwrap_or_default()
                .iter()
                .enumerate()
                .map(|(i, r)| Row::diff(from + i, DiffLine::decode(r)))
                .collect(),
            Source::Diff { rows, file: None } => rows
                .iter()
                .enumerate()
                .skip(from)
                .take(n)
                .map(|(i, l)| Row::diff(i, l.clone()))
                .collect(),
            Source::File(f) => self
                .file_rows(f, from, n)
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(i, r)| Row::text(from + i, r))
                .collect(),
            Source::Lines(l) => l
                .iter()
                .enumerate()
                .skip(from)
                .take(n)
                .map(|(i, t)| Row::text(i, t.clone()))
                .collect(),
        }
    }

    /// A row's text as the TUI draws it: tabs as four spaces, wrapped to
    /// the columns it has beside its gutter. One piece when not wrapping.
    pub fn pieces(&self, r: &Row) -> Vec<String> {
        let w = self.wrap.get();
        if r.kind == RowKind::Gap {
            return vec![String::new()];
        }
        let text = r.text.replace('\t', "    ");
        if w == 0 {
            return vec![text];
        }
        wrap_cols(&text, cols(r, w))
    }

    /// [`Pager::pieces`] from piece `from`, at most `n` of them: what a
    /// screen shows of a long row, without cutting up the rest of it.
    pub fn pieces_from(&self, r: &Row, from: usize, n: usize) -> Vec<String> {
        let w = self.wrap.get();
        if r.kind == RowKind::Gap || w == 0 {
            return self.pieces(r).into_iter().skip(from).take(n).collect();
        }
        let mut out = Vec::new();
        walk(&r.text, cols(r, w), |k, c| {
            if k >= from + n {
                return false;
            }
            if k >= from {
                if out.len() <= k - from {
                    out.push(String::new());
                }
                out[k - from].push(c);
            }
            true
        });
        if out.is_empty() && from == 0 && n > 0 {
            out.push(String::new());
        }
        out
    }

    /// Screen lines a row takes.
    pub fn height(&self, r: &Row) -> usize {
        let w = self.wrap.get();
        if w == 0 {
            return 1;
        }
        if let Some(h) = self.cached(r.at) {
            return h;
        }
        let h = if r.kind == RowKind::Gap {
            1
        } else {
            let mut last = 0;
            walk(&r.text, cols(r, w), |k, _| {
                last = k;
                true
            });
            last + 1
        };
        let mut c = self.heights.borrow_mut();
        if c.0 != w {
            *c = (w, HashMap::new());
        }
        c.1.insert(r.at, h);
        h
    }

    /// Screen lines a page holds.
    fn room(&self) -> usize {
        if self.wrap.get() == 0 {
            self.shown.get().max(1)
        } else {
            self.lines.get().max(1)
        }
    }

    /// The furthest the screen can start (row, lines of it skipped): the
    /// last screenful ends on the last row's last line.
    fn last_pos(&self) -> (usize, usize) {
        let room = self.room();
        let wrap = self.wrap.get();
        if wrap == 0 {
            return (self.total.saturating_sub(room), 0);
        }
        if let Some((w, r, top, skip)) = self.last.get() {
            if (w, r) == (wrap, room) {
                return (top, skip);
            }
        }
        // Every row is a line at least: the last `room` rows are enough.
        let from = self.total.saturating_sub(room);
        let mut need = room;
        let mut pos = (0, 0);
        for r in self.read(from, self.total - from).iter().rev() {
            let h = self.height(r);
            if h >= need {
                pos = (r.at, h - need);
                break;
            }
            need -= h;
        }
        self.last.set(Some((wrap, room, pos.0, pos.1)));
        pos
    }

    /// Show from line `skip` of row `top`, no further than the last page.
    fn set(&mut self, top: usize, skip: usize) {
        let (top, skip) = (top, skip).min(self.last_pos());
        self.skip = skip;
        self.fit = (self.wrap.get(), self.room());
        if top == self.top && !self.page.is_empty() {
            return;
        }
        // The TUI moving down within the page drops the rows scrolled past
        // and reads no more until the page runs short (the window always
        // gets a whole page from `top`).
        let ahead = top
            .checked_sub(self.top)
            .filter(|&d| d > 0 && d < self.page.len());
        if let Some(d) = ahead.filter(|_| self.wrap.get() > 0) {
            let left = self.page.len() - d;
            if left >= CHUNK / 2 || self.top + self.page.len() >= self.total {
                self.page.drain(..d);
                self.top = top;
                self.serial = next_serial();
                return;
            }
        }
        self.top = top;
        self.load();
    }

    /// The TUI's size changed since the position was set (the terminal
    /// was resized): keep the same text at the top, and no further than
    /// the last page, at the new size. True when it moved.
    pub fn refit(&mut self) -> bool {
        let now = (self.wrap.get(), self.room());
        if now == self.fit {
            return false;
        }
        let before = (self.top, self.skip);
        let (old, new) = (self.fit.0, now.0);
        let mut skip = self.skip;
        if skip > 0 && old > 0 && new > 0 {
            if let Some(r) = self.row_at(self.top) {
                let text = r.text.replace('\t', "    ");
                // The character the top line starts with, then its line now.
                let at: usize = wrap_cols(&text, cols(&r, old))
                    .iter()
                    .take(skip)
                    .map(|p| p.chars().count())
                    .sum();
                let mut seen = 0;
                skip = 0;
                for (k, p) in wrap_cols(&text, cols(&r, new)).iter().enumerate() {
                    seen += p.chars().count();
                    if seen > at {
                        skip = k;
                        break;
                    }
                    skip = k;
                }
            }
        }
        self.set(self.top, skip);
        (self.top, self.skip) != before
    }

    /// Show from row `top` (kept on the last page).
    pub fn go(&mut self, top: usize) {
        self.set(top, 0);
    }

    /// The last page.
    pub fn end(&mut self) {
        let (top, skip) = self.last_pos();
        self.set(top, skip);
    }

    /// Move `by` screen lines, down or (negative) up: a row at a time
    /// when they don't wrap.
    pub fn scroll(&mut self, by: isize) {
        let (mut top, mut skip) = (self.top, self.skip);
        if by >= 0 {
            let last = self.last_pos();
            for _ in 0..by {
                if (top, skip) >= last {
                    break;
                }
                let h = self.height_at(top);
                if skip + 1 < h {
                    skip += 1;
                } else {
                    top += 1;
                    skip = 0;
                }
            }
        } else {
            for _ in 0..by.unsigned_abs() {
                if skip > 0 {
                    skip -= 1;
                } else if top > 0 {
                    top -= 1;
                    skip = self.height_at(top).saturating_sub(1);
                } else {
                    break;
                }
            }
        }
        self.set(top, skip);
    }

    /// Take the TUI's size from the pager this one replaces.
    pub fn sized_as(&self, other: &Pager) {
        self.shown.set(other.shown.get());
        self.wrap.set(other.wrap.get());
        self.lines.set(other.lines.get());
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
                self.bring_into_view(i, &q);
            }
            None => {
                self.hit = None;
                self.note = Some(format!("no row has “{}”", query.trim()));
            }
        }
    }

    /// Wrapped, a long row's match can sit below the screen: move so the
    /// line it's on shows, a third of the way down when it can.
    fn bring_into_view(&mut self, i: usize, q: &str) {
        if self.wrap.get() == 0 {
            return;
        }
        let Some(r) = self.row_at(i) else {
            return;
        };
        let pieces = self.pieces(&r);
        let piece = match_piece(&pieces, q).unwrap_or(0);
        // Screen lines from the top of the screen to the match.
        let mut down = 0usize;
        for k in self.top..i {
            down += self.height_at(k);
        }
        let at = (down + piece).checked_sub(self.skip);
        let room = self.room();
        if at.is_none_or(|a| a >= room) {
            self.set(i, piece.saturating_sub(room / 3));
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
        let page = self.room() as isize;
        match k.code {
            KeyCode::Esc | KeyCode::Char('q') => return Step::Close,
            KeyCode::Char('c') if ctrl => return Step::Close,
            KeyCode::Up | KeyCode::Char('k') => self.scroll(-1),
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Enter => self.scroll(1),
            KeyCode::PageUp | KeyCode::Char('b') => self.scroll(-page),
            KeyCode::PageDown | KeyCode::Char(' ') => self.scroll(page),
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

/// Columns beside a row's gutter, at `wrap`.
fn cols(r: &Row, wrap: usize) -> usize {
    let gutter = if r.kind == RowKind::Text {
        GUTTER_TEXT
    } else {
        GUTTER_DIFF
    };
    wrap.saturating_sub(gutter).max(1)
}

/// [`wrap_cols`] of `text` with its tabs as four spaces, a character at
/// a time: `on(piece, c)` for each, until it says stop.
fn walk(text: &str, cols: usize, mut on: impl FnMut(usize, char) -> bool) {
    let (mut k, mut w, mut any) = (0, 0, false);
    let chars = text.chars().flat_map(|c| match c {
        '\t' => std::iter::repeat_n(' ', 4),
        c => std::iter::repeat_n(c, 1),
    });
    for c in chars {
        let cw = width(c);
        if w + cw > cols && any {
            k += 1;
            w = 0;
        }
        if !on(k, c) {
            return;
        }
        any = true;
        w += cw;
    }
}

/// The columns a character takes: a control character (none should
/// reach here, see [`visible`]) is drawn as one.
fn width(c: char) -> usize {
    use unicode_width::UnicodeWidthChar;
    if c.is_control() {
        1
    } else {
        c.width().unwrap_or(0)
    }
}

/// `text` cut into pieces of at most `cols` display columns (a wide
/// character never split). Empty text is one empty piece.
pub fn wrap_cols(text: &str, cols: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut w = 0;
    for c in text.chars() {
        let cw = width(c);
        if w + cw > cols && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
            w = 0;
        }
        cur.push(c);
        w += cw;
    }
    out.push(cur);
    out
}

/// The piece the (lowercased) query starts in, case aside.
fn match_piece(pieces: &[String], q: &str) -> Option<usize> {
    // Lowercase char by char, remembering which piece each byte is from.
    let mut low = String::new();
    let mut from = Vec::new();
    for (k, p) in pieces.iter().enumerate() {
        for c in p.chars() {
            for l in c.to_lowercase() {
                let at = low.len();
                low.push(l);
                from.extend(std::iter::repeat_n(k, low.len() - at));
            }
        }
    }
    low.find(q).map(|b| from[b])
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

    /// The TUI wraps rows: a 600-column command reads to its last
    /// character, a line at a time, and End lands on its last line.
    #[test]
    fn a_long_row_wraps_and_scrolls_a_line_at_a_time() {
        let mut pend = pending(None);
        let long: String = (0..60).map(|i| format!("word{i:05} ")).collect();
        assert_eq!(long.chars().count(), 600);
        pend.req.command = Some(format!("{long}\nafter"));
        let mut p = Pager::for_approval(&pend);
        p.wrap.set(72);
        p.lines.set(4);
        let pieces = p.pieces(&p.page[0]);
        assert_eq!(
            pieces.len(),
            600usize.div_ceil(70),
            "70 columns beside the gutter"
        );
        assert_eq!(pieces.concat(), long, "nothing lost");
        assert!(pieces.iter().all(|x| x.chars().count() <= 70));
        // Down moves within the row first.
        p.on_key(key(KeyCode::Down));
        assert_eq!((p.top, p.skip), (0, 1));
        p.on_key(key(KeyCode::PageDown));
        assert_eq!((p.top, p.skip), (0, 5));
        // The last page ends on the row after it: 9 + 1 lines, 4 shown.
        p.on_key(key(KeyCode::End));
        assert_eq!((p.top, p.skip), (0, 6));
        p.on_key(key(KeyCode::Down));
        assert_eq!((p.top, p.skip), (0, 6), "no further");
        p.on_key(key(KeyCode::Up));
        assert_eq!((p.top, p.skip), (0, 5));
        p.on_key(key(KeyCode::Home));
        assert_eq!((p.top, p.skip), (0, 0));
        // Up from the top of a row lands on the last line of the one before.
        let mut many = pending(None);
        many.req.command = Some(format!("short\n{long}\nshort"));
        let mut p = Pager::for_approval(&many);
        p.wrap.set(72);
        p.lines.set(4);
        p.go(2);
        assert_eq!((p.top, p.skip), (1, 6), "kept on the last page");
        p.scroll(-10);
        assert_eq!((p.top, p.skip), (0, 0));
        p.scroll(3);
        assert_eq!((p.top, p.skip), (1, 2));
        p.scroll(-3);
        assert_eq!((p.top, p.skip), (0, 0));
    }

    /// A search hit far along a wrapped row: the line it's on shows.
    #[test]
    fn a_search_brings_the_matching_line_of_a_long_row_into_view() {
        let mut pend = pending(None);
        let long: String = (0..60).map(|i| format!("word{i:05} ")).collect();
        pend.req.command = Some(format!("top\n{long}"));
        let mut p = Pager::for_approval(&pend);
        p.wrap.set(72);
        p.lines.set(3);
        p.shown.set(2);
        p.find("WORD00055", false);
        assert_eq!(p.hit, Some(1));
        let pieces = p.pieces(&p.page[1 - p.top]);
        let line = pieces.iter().position(|x| x.contains("word00055")).unwrap();
        assert_eq!(line, 7);
        assert_eq!(p.top, 1);
        assert!(
            p.skip <= line && line < p.skip + 3,
            "line {line} from {}",
            p.skip
        );
    }

    #[test]
    fn wrapping_counts_columns_not_bytes() {
        assert_eq!(wrap_cols("", 5), vec![String::new()]);
        assert_eq!(wrap_cols("abcdefg", 3), vec!["abc", "def", "g"]);
        // Wide characters take two columns and are never split.
        assert_eq!(wrap_cols("日本語です", 4), vec!["日本", "語で", "す"]);
        assert_eq!(match_piece(&["ab".into(), "CD".into()], "cd"), Some(1));
        assert_eq!(match_piece(&["ab".into()], "x"), None);
    }

    /// A tool's output with escape sequences in it: nothing a terminal
    /// would act on reaches a row (the TUI writes rows into its cells as
    /// they are), and each takes the one column it's drawn in.
    #[test]
    fn control_characters_are_shown_not_sent() {
        let home = tempfile::tempdir().unwrap();
        let out = "before\nlog: \x1b]52;c;aGFja2Vk\x07 \x1b]0;pwned\x07 \x1b[2J\x1b[31mRED\x08\x00\x7f\u{9b}x\tend\nafter\n";
        let f = reeve_core::paged::keep_text(&home.path().join("s"), out).unwrap();
        let t = ToolView {
            id: "c1".into(),
            tool: "shell".into(),
            tier: Tier::T0,
            summary: "printf \x1b]0;t\x07".into(),
            status: None,
            result: String::new(),
            diff: None,
            output: Some(f),
            seq: None,
            undoable: false,
            approved_by: None,
        };
        let p = Pager::for_tool(&t).unwrap();
        assert_eq!(
            p.page[1].text,
            "log: ␛]52;c;aGFja2Vk␇ ␛]0;pwned␇ ␛[2J␛[31mRED␈␀␡\u{fffd}x\tend"
        );
        assert!(!p.title.chars().any(char::is_control), "{:?}", p.title);
        for r in &p.page {
            assert!(!r.text.chars().any(|c| c != '\t' && c.is_control()));
        }
        // A file's diff, too.
        let d = reeve_core::diff::diff_kept("", "a\x1b[2Jb\n", 400, None);
        let p = Pager::for_approval(&pending(Some(d)));
        assert_eq!(p.page[0].text, "a␛[2Jb");
        // Clean text is left as it is.
        assert_eq!(visible("plain\ttext".into()), "plain\ttext");
        // Counted as drawn, should one slip through.
        assert_eq!(
            wrap_cols("\x1b\x1b\x1b\x1b", 2),
            vec!["\x1b\x1b", "\x1b\x1b"]
        );
    }

    /// The height and the screenful of a row are worked out without
    /// cutting up all of it, and agree with the whole cut.
    #[test]
    fn a_rows_lines_agree_however_theyre_counted() {
        let mut pend = pending(None);
        pend.req.command = Some(String::new());
        let p = Pager::for_approval(&pend);
        for (wrap, text) in [
            (10, ""),
            (10, "abcdefgh"),
            (10, "abcdefghi"),
            (7, "日本語です日本語です"),
            (8, "a\tb\tc\td"),
            (5, "x"),
            (3, "abcdef"),
        ] {
            p.wrap.set(wrap);
            let r = Row::text(1000 + wrap + text.len(), text.into());
            let all = p.pieces(&r);
            assert_eq!(p.height(&r), all.len(), "{text:?} at {wrap}");
            for from in 0..all.len() {
                for n in 1..=all.len() {
                    let want: Vec<String> = all.iter().skip(from).take(n).cloned().collect();
                    assert_eq!(p.pieces_from(&r, from, n), want, "{text:?} {from} {n}");
                }
            }
        }
    }

    /// One very long line (minified JSON, say): its height is worked out
    /// once, and paging down it reads to its end.
    #[test]
    fn a_huge_single_line_scrolls_to_its_end() {
        let home = tempfile::tempdir().unwrap();
        let body: String = (0..20_000).map(|i| format!("{i:07},")).collect();
        let out = format!("head\n{body}\ntail\n");
        let f = reeve_core::paged::keep_text(&home.path().join("s"), &out).unwrap();
        let t = ToolView {
            id: "c1".into(),
            tool: "shell".into(),
            tier: Tier::T0,
            summary: "cat app.min.js".into(),
            status: None,
            result: String::new(),
            diff: None,
            output: Some(f),
            seq: None,
            undoable: false,
            approved_by: None,
        };
        let mut p = Pager::for_tool(&t).unwrap();
        p.wrap.set(82);
        p.lines.set(20);
        // 160,000 characters, 80 a line.
        p.on_key(key(KeyCode::Down));
        assert_eq!((p.top, p.skip), (1, 0));
        assert_eq!(p.cached(1), Some(2000), "the long row's height is kept");
        let mut last = (usize::MAX, 0);
        while (p.top, p.skip) != last {
            last = (p.top, p.skip);
            p.on_key(key(KeyCode::PageDown));
        }
        assert_eq!((p.top, p.skip), (1, 1981), "the last page ends on tail");
        let shown = p.pieces_from(&p.page[0], p.skip, 20);
        assert_eq!(shown.last().unwrap(), &body[159_920..]);
        assert_eq!(p.page[1].text, "tail");
    }

    /// The TUI's terminal resized: the same text stays at the top, and a
    /// wider screen that now holds it all shows it all.
    #[test]
    fn a_resize_keeps_the_place_and_fills_the_screen() {
        let mut pend = pending(None);
        let long: String = (0..2000)
            .map(|i| char::from(b'a' + (i % 26) as u8))
            .collect();
        pend.req.command = Some(format!("first\n{long}\nlast"));
        let mut p = Pager::for_approval(&pend);
        p.wrap.set(40 + GUTTER_TEXT);
        p.lines.set(5);
        assert!(!p.refit() || (p.top, p.skip) == (0, 0));
        for _ in 0..40 {
            p.scroll(1);
        }
        assert_eq!((p.top, p.skip), (1, 39));
        // Narrower: line 39 at 40 columns starts at character 1,560: line 78 at 20.
        p.wrap.set(20 + GUTTER_TEXT);
        assert!(p.refit());
        assert_eq!((p.top, p.skip), (1, 78));
        assert!(!p.refit(), "nothing more to do at the same size");
        // Back to 40 columns: line 39 again.
        p.wrap.set(40 + GUTTER_TEXT);
        assert!(p.refit());
        assert_eq!((p.top, p.skip), (1, 39));
        // Wide and tall enough that all 12 lines fit: the screen fills.
        p.wrap.set(200 + GUTTER_TEXT);
        p.lines.set(20);
        assert!(p.refit());
        assert_eq!((p.top, p.skip), (0, 0));
    }

    #[test]
    fn counts_read_well() {
        assert_eq!(rows_shown(10, 214), "10 of 214 rows");
        assert_eq!(see_all(2000), "See all 2,000 rows");
        assert_eq!(group(1234567), "1,234,567");
        assert_eq!(group(999), "999");
    }
}
