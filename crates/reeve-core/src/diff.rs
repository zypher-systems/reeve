//! Line diffs for approval cards and receipts. Shown to the person, never
//! sent to the model (it knows what it wrote).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};

/// What kind of row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffKind {
    /// Unchanged context.
    Context,
    /// Added.
    Add,
    /// Removed.
    Remove,
    /// Lines skipped between hunks.
    Gap,
}

/// One row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    /// Kind.
    pub kind: DiffKind,
    /// Line number in the new text (old text for removals).
    pub line: Option<usize>,
    /// Text without its newline.
    pub text: String,
}

/// A change to one file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiff {
    /// Lines added.
    pub added: usize,
    /// Lines removed.
    pub removed: usize,
    /// Rows to show, with two lines of context.
    pub lines: Vec<DiffLine>,
    /// More rows existed than were kept.
    pub truncated: bool,
    /// Every row, gaps included: `lines.len()` unless truncated.
    #[serde(default)]
    pub total: usize,
    /// Where every row is kept when they didn't all fit (see
    /// [`diff_kept`]), for the pager. Not sent to the window.
    #[serde(skip)]
    pub full: Option<PathBuf>,
}

impl DiffLine {
    /// One line of a kept diff: kind, number, a tab, the text.
    pub fn encode(&self) -> String {
        let k = match self.kind {
            DiffKind::Context => ' ',
            DiffKind::Add => '+',
            DiffKind::Remove => '-',
            DiffKind::Gap => '~',
        };
        let n = self.line.map(|n| n.to_string()).unwrap_or_default();
        format!("{k}{n}\t{}", self.text)
    }

    /// Back from [`DiffLine::encode`]; anything else reads as context.
    pub fn decode(row: &str) -> DiffLine {
        let (head, text) = row.split_once('\t').unwrap_or(("", row));
        let mut c = head.chars();
        let kind = match c.next() {
            Some('+') => DiffKind::Add,
            Some('-') => DiffKind::Remove,
            Some('~') => DiffKind::Gap,
            _ => DiffKind::Context,
        };
        DiffLine {
            kind,
            line: c.as_str().parse().ok(),
            text: text.to_string(),
        }
    }
}

/// Diff `old` → `new`, keeping at most `max_rows` rows.
pub fn diff(old: &str, new: &str, max_rows: usize) -> FileDiff {
    diff_kept(old, new, max_rows, None)
}

/// [`diff`], and when the rows don't all fit, every row is kept in the
/// pager's folder under `scratch` ([`FileDiff::full`]). Rows past the
/// first `max_rows` go straight to the file, never into memory.
pub fn diff_kept(old: &str, new: &str, max_rows: usize, scratch: Option<&Path>) -> FileDiff {
    let d = TextDiff::configure()
        .deadline(Instant::now() + Duration::from_millis(250))
        .diff_lines(old, new);
    let mut out = FileDiff::default();
    // Opened at the first row that doesn't fit; `None` once it failed.
    let mut sink: Option<Option<crate::paged::Sink>> = None;
    let mut row = |out: &mut FileDiff, l: DiffLine| {
        out.total += 1;
        if out.lines.len() < max_rows {
            out.lines.push(l);
            return;
        }
        out.truncated = true;
        let Some(scratch) = scratch else { return };
        let s = sink.get_or_insert_with(|| {
            let mut s = crate::paged::Sink::create(scratch, "diff").ok()?;
            for kept in &out.lines {
                s.push(&kept.encode()).ok()?;
            }
            Some(s)
        });
        if let Some(w) = s.as_mut() {
            if w.push(&l.encode()).is_err() {
                *s = None;
            }
        }
    };
    for (gi, group) in d.grouped_ops(2).iter().enumerate() {
        if gi > 0 {
            row(
                &mut out,
                DiffLine {
                    kind: DiffKind::Gap,
                    line: None,
                    text: String::new(),
                },
            );
        }
        for op in group {
            for change in d.iter_changes(op) {
                let (kind, line) = match change.tag() {
                    ChangeTag::Equal => (DiffKind::Context, change.new_index()),
                    ChangeTag::Insert => {
                        out.added += 1;
                        (DiffKind::Add, change.new_index())
                    }
                    ChangeTag::Delete => {
                        out.removed += 1;
                        (DiffKind::Remove, change.old_index())
                    }
                };
                row(
                    &mut out,
                    DiffLine {
                        kind,
                        line: line.map(|i| i + 1),
                        text: change.value().trim_end_matches(['\n', '\r']).to_string(),
                    },
                );
            }
        }
    }
    if let Some(Some(s)) = sink {
        out.full = s.finish().ok().map(|(p, _)| p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_context() {
        let old = "a\nb\nc\nd\ne\nf\ng\n";
        let new = "a\nb\nC\nd\ne\nf\ng\nh\n";
        let d = diff(old, new, 100);
        assert_eq!((d.added, d.removed), (2, 1));
        assert!(
            d.lines
                .iter()
                .any(|l| l.kind == DiffKind::Add && l.text == "C" && l.line == Some(3))
        );
        assert!(
            d.lines
                .iter()
                .any(|l| l.kind == DiffKind::Remove && l.text == "c")
        );
        let short = diff(old, new, 2);
        assert!(short.truncated && short.lines.len() == 2);
        assert_eq!(short.total, d.lines.len());
        assert!(short.full.is_none(), "nowhere to keep it");
    }

    #[test]
    fn rows_past_the_cap_are_kept_whole_for_the_pager() {
        let home = tempfile::tempdir().unwrap();
        let new: String = (0..2000).map(|i| format!("row {i}\n")).collect();
        let d = diff_kept("", &new, 400, Some(&home.path().join("s")));
        assert_eq!((d.lines.len(), d.total, d.added), (400, 2000, 2000));
        assert!(d.truncated);
        let p = d.full.clone().expect("kept");
        assert_eq!(crate::paged::count(&p).unwrap(), 2000);
        let last = crate::paged::rows(&p, 1999, 5).unwrap();
        assert_eq!(
            DiffLine::decode(&last[0]),
            DiffLine {
                kind: DiffKind::Add,
                line: Some(2000),
                text: "row 1999".into()
            }
        );
        let first = crate::paged::rows(&p, 0, 1).unwrap();
        assert_eq!(DiffLine::decode(&first[0]), d.lines[0]);
        // A diff that fits keeps nothing.
        let small = diff_kept("a\n", "b\n", 400, Some(&home.path().join("s")));
        assert!(small.full.is_none() && !small.truncated);
        assert_eq!(small.total, small.lines.len());
    }

    #[test]
    fn rows_survive_the_round_trip() {
        for l in [
            DiffLine {
                kind: DiffKind::Gap,
                line: None,
                text: String::new(),
            },
            DiffLine {
                kind: DiffKind::Remove,
                line: Some(7),
                text: "\ttabbed\tline".into(),
            },
            DiffLine {
                kind: DiffKind::Context,
                line: Some(1),
                text: String::new(),
            },
        ] {
            assert_eq!(DiffLine::decode(&l.encode()), l);
        }
    }

    #[test]
    fn a_new_file_is_all_additions() {
        let d = diff("", "x\ny\n", 10);
        assert_eq!((d.added, d.removed), (2, 0));
    }
}
