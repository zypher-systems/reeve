//! Markdown that both front ends parse the same way. For now, GitHub-style
//! pipe tables: the TUI draws them from [`table`], and the window's page has
//! the same parser in JavaScript (`ui/app.js`, `parseTable`), held to it by
//! one set of fixtures, `tests/fixtures/md_tables.json`.

use std::sync::LazyLock;

/// How a column's cells line up, from its delimiter cell: `:-` left, `-:`
/// right, `:-:` centre, `-` none said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// `-`: nothing said.
    None,
    /// `:-`.
    Left,
    /// `:-:`.
    Center,
    /// `-:`.
    Right,
}

impl Align {
    /// The fixtures' name: `null`, `left`, `center` or `right`.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Left => Some("left"),
            Self::Center => Some("center"),
            Self::Right => Some("right"),
        }
    }
}

/// A pipe table: a header row, its alignments, and the body rows, each
/// padded or cut to the header's width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// The header's cells.
    pub head: Vec<String>,
    /// One per column.
    pub align: Vec<Align>,
    /// Body rows, as many cells as the header.
    pub rows: Vec<Vec<String>>,
}

impl Table {
    /// Every body cell of column `c` reads as a number or a size (`12`,
    /// `$3.50`, `4.2 GiB`, `95%`). The page right-aligns those when the
    /// delimiter says nothing; so does the terminal.
    pub fn numeric(&self, c: usize) -> bool {
        static NUM: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(r"^[\s$~≈<>+−-]*[0-9.,]+\s*[%A-Za-z/]{0,4}$").expect("valid")
        });
        !self.rows.is_empty()
            && self
                .rows
                .iter()
                .all(|r| r.get(c).is_some_and(|x| NUM.is_match(x)))
    }

    /// How column `c` is drawn: its delimiter's alignment, else right for a
    /// numeric column, else left.
    pub fn shown_align(&self, c: usize) -> Align {
        match self.align.get(c).copied().unwrap_or(Align::None) {
            Align::None if self.numeric(c) => Align::Right,
            Align::None => Align::Left,
            a => a,
        }
    }
}

/// Where pipes split `line`: a pipe splits unless a backslash escapes it or
/// it's inside a code span (a run of backticks closed by a run as long).
/// Returns the cells between splits, with `\|` read as `|`, and whether
/// the line started and ended on a split.
fn split(line: &str) -> (Vec<String>, bool, bool) {
    let chars: Vec<char> = line.chars().collect();
    let mut cells = Vec::new();
    let mut cur = String::new();
    let (mut first_split, mut last_split) = (None, None);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && chars.get(i + 1) == Some(&'|') {
            cur.push('|');
            i += 2;
            continue;
        }
        if c == '`' {
            let run = chars[i..].iter().take_while(|&&x| x == '`').count();
            if let Some(end) = closing_run(&chars, i + run, run) {
                // The span, ticks and all, is one piece of the cell; `\|`
                // inside it is still a pipe.
                let mut j = i;
                while j < end + run {
                    if chars[j] == '\\' && chars.get(j + 1) == Some(&'|') && j + 1 < end {
                        cur.push('|');
                        j += 2;
                    } else {
                        cur.push(chars[j]);
                        j += 1;
                    }
                }
                i = end + run;
                continue;
            }
            // Never closed: the ticks are text.
            cur.extend(&chars[i..i + run]);
            i += run;
            continue;
        }
        if c == '|' {
            first_split.get_or_insert(i);
            last_split = Some(i);
            cells.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
        i += 1;
    }
    cells.push(cur);
    let starts = first_split == Some(0);
    let ends = !chars.is_empty() && last_split == Some(chars.len() - 1);
    (cells, starts, ends)
}

/// The start of the next run of exactly `n` backticks at or after `from`.
fn closing_run(chars: &[char], from: usize, n: usize) -> Option<usize> {
    let mut i = from;
    while i < chars.len() {
        if chars[i] == '`' {
            let run = chars[i..].iter().take_while(|&&x| x == '`').count();
            if run == n {
                return Some(i);
            }
            i += run;
        } else {
            i += 1;
        }
    }
    None
}

/// A table row's cells, trimmed: split on pipes that aren't escaped and
/// aren't inside a code span, without the empty cells outside a leading or
/// trailing pipe.
pub fn cells(line: &str) -> Vec<String> {
    let (mut cells, starts, ends) = split(line.trim());
    if ends && cells.len() > 1 {
        cells.pop();
    }
    if starts && cells.len() > 1 {
        cells.remove(0);
    }
    cells.into_iter().map(|c| c.trim().to_string()).collect()
}

/// The alignments of a delimiter row (`|:--|-:|`), or `None` when `line`
/// isn't one. GitHub's short delimiters count: one dash is enough.
pub fn rule(line: &str) -> Option<Vec<Align>> {
    let line = line.trim();
    if line.is_empty() || line.contains('\\') || line.contains('`') {
        return None;
    }
    cells(line)
        .iter()
        .map(|c| {
            let left = c.starts_with(':');
            let right = c.len() > 1 && c.ends_with(':');
            let dashes = c.trim_start_matches(':').trim_end_matches(':');
            (!dashes.is_empty() && dashes.chars().all(|x| x == '-')).then_some(
                match (left, right) {
                    (true, true) => Align::Center,
                    (true, false) => Align::Left,
                    (false, true) => Align::Right,
                    (false, false) => Align::None,
                },
            )
        })
        .collect()
}

/// A table starting at `lines[at]`: a row that starts with `|`, a
/// delimiter row with as many cells, then the rows that start with `|`.
/// Returns it and the index of the first line after it.
pub fn table(lines: &[&str], at: usize) -> Option<(Table, usize)> {
    let head_line = lines.get(at)?;
    if !head_line.trim_start().starts_with('|') {
        return None;
    }
    let head = cells(head_line);
    let align = rule(lines.get(at + 1)?)?;
    if align.len() != head.len() {
        return None;
    }
    let mut rows = Vec::new();
    let mut i = at + 2;
    while let Some(l) = lines.get(i) {
        if !l.trim_start().starts_with('|') {
            break;
        }
        let mut r = cells(l);
        r.resize(head.len(), String::new());
        rows.push(r);
        i += 1;
    }
    Some((Table { head, align, rows }, i))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_delimiters_make_a_table() {
        let (t, next) = table(&["| a | b |", "|:-|-:|", "| 1 | 2 |", "after"], 0).unwrap();
        assert_eq!(t.head, ["a", "b"]);
        assert_eq!(t.align, [Align::Left, Align::Right]);
        assert_eq!(t.rows, [["1", "2"]]);
        assert_eq!(next, 3);
    }

    #[test]
    fn pipes_in_code_and_escaped_pipes_stay_in_their_cell() {
        assert_eq!(cells(r"| `a|b` | c \| d |"), ["`a|b`", "c | d"]);
        // An unclosed tick is text, and the pipe after it splits.
        assert_eq!(cells("| `a | b |"), ["`a", "b"]);
        // A trailing escaped pipe is content, not the row's edge.
        assert_eq!(cells(r"| a | b \|"), ["a", "b |"]);
    }

    #[test]
    fn a_rule_with_the_wrong_width_is_no_table() {
        assert!(table(&["| a | b |", "|---|"], 0).is_none());
        assert!(table(&["a | b", "|---|---|"], 0).is_none());
        assert!(rule("| x |").is_none());
        assert!(rule("|::|").is_none());
    }

    #[test]
    fn numbers_and_sizes_line_up_right() {
        let (t, _) = table(&["| disk | free |", "|---|---|", "| / | 4.2 GiB |"], 0).unwrap();
        assert_eq!(t.shown_align(0), Align::Left);
        assert_eq!(t.shown_align(1), Align::Right);
    }
}
