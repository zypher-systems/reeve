//! Long text kept on disk for the pager: a diff past what a card shows, a
//! tool's whole output. It's written once beside the session's scratch
//! folder (see [`dir`]) and read back a page at a time, so a 100,000-row
//! diff costs the front ends a page, not the whole thing. It's pruned with
//! scratch after a week, and a session's folder keeps its newest files
//! within [`BUDGET`] (see [`trim`]).

use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

/// The pager's folder for a session's scratch folder, made if missing:
/// beside it (`scratch/<session>.pager`), not in it, so nothing written
/// to scratch without asking can change what the owner reads here.
/// Pruned with the rest of scratch.
pub fn dir(scratch: &Path) -> io::Result<PathBuf> {
    let d = match (scratch.parent(), scratch.file_name()) {
        (Some(up), Some(name)) => up.join(format!("{}.pager", name.to_string_lossy())),
        _ => scratch.join(".pager"),
    };
    std::fs::create_dir_all(&d)?;
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(d)
}

/// A name no other kept file in this run has.
fn fresh(dir: &Path, ext: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    dir.join(format!("{}-{n}.{ext}", std::process::id()))
}

/// Rows written one at a time, one line each.
pub struct Sink {
    w: BufWriter<File>,
    path: PathBuf,
    rows: usize,
}

impl Sink {
    /// A new file in `scratch`'s pager folder.
    pub fn create(scratch: &Path, ext: &str) -> io::Result<Sink> {
        let d = dir(scratch)?;
        // Room for this one: the oldest go past the budget.
        let _ = trim(&d, BUDGET);
        let path = fresh(&d, ext);
        let f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        Ok(Sink {
            w: BufWriter::new(f),
            path,
            rows: 0,
        })
    }

    /// One row. A line break inside it would split it in two, so it's
    /// written as a space.
    pub fn push(&mut self, row: &str) -> io::Result<()> {
        if row.contains(['\n', '\r']) {
            self.w
                .write_all(row.replace(['\n', '\r'], " ").as_bytes())?;
        } else {
            self.w.write_all(row.as_bytes())?;
        }
        self.w.write_all(b"\n")?;
        self.rows += 1;
        Ok(())
    }

    /// Done: where it is and how many rows it holds.
    pub fn finish(mut self) -> io::Result<(PathBuf, usize)> {
        self.w.flush()?;
        Ok((self.path, self.rows))
    }
}

/// Keep `text` whole, a row per line.
pub fn keep_text(scratch: &Path, text: &str) -> io::Result<PathBuf> {
    let mut s = Sink::create(scratch, "txt")?;
    for line in text.lines() {
        s.push(line)?;
    }
    Ok(s.finish()?.0)
}

/// `n` rows from row `from` (0-based).
pub fn rows(path: &Path, from: usize, n: usize) -> io::Result<Vec<String>> {
    BufReader::new(File::open(path)?)
        .lines()
        .skip(from)
        .take(n)
        .collect()
}

/// Rows between the marks an [`Index`] keeps.
pub const EVERY: usize = 256;

/// Where some rows of a kept file start, so a page far down it is read
/// from near there, not from the top: a mark every [`EVERY`] rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    /// Rows in all.
    pub rows: usize,
    /// The byte row `k * EVERY` starts at.
    marks: Vec<u64>,
}

/// Count a file's rows and mark where every [`EVERY`]th starts.
pub fn index(path: &Path) -> io::Result<Index> {
    let mut r = BufReader::new(File::open(path)?);
    let (mut rows, mut at, mut marks) = (0usize, 0u64, Vec::new());
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = r.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        if rows % EVERY == 0 {
            marks.push(at);
        }
        at += n as u64;
        rows += 1;
    }
    Ok(Index { rows, marks })
}

/// [`rows`], starting from the nearest mark before `from`.
pub fn rows_at(path: &Path, ix: &Index, from: usize, n: usize) -> io::Result<Vec<String>> {
    use std::io::{Seek, SeekFrom};
    let k = (from / EVERY).min(ix.marks.len().saturating_sub(1));
    let mut f = File::open(path)?;
    let start = ix.marks.get(k).copied().unwrap_or(0);
    f.seek(SeekFrom::Start(start))?;
    let skip = if ix.marks.is_empty() {
        from
    } else {
        from - k * EVERY
    };
    BufReader::new(f).lines().skip(skip).take(n).collect()
}

/// Keep the newest files in a session's pager folder, as many as fit in
/// `budget` bytes, and remove the rest: a long, busy session's outputs
/// don't fill the disk before scratch's weekly prune. A pager open on a
/// removed file says it's gone.
pub fn trim(dir: &Path, budget: u64) -> io::Result<()> {
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| {
                (
                    m.modified().unwrap_or(std::time::UNIX_EPOCH),
                    m.len(),
                    e.path(),
                )
            })
        })
        .collect();
    // Newest first; ties by name, which counts up within a run.
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.2.cmp(&a.2)));
    let mut used = 0u64;
    for (_, len, path) in files {
        used = used.saturating_add(len);
        if used > budget {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

/// The most a session's pager folder keeps (see [`trim`]).
pub const BUDGET: u64 = 256 << 20;

/// How many rows the file holds.
pub fn count(path: &Path) -> io::Result<usize> {
    let mut n = 0;
    for l in BufReader::new(File::open(path)?).lines() {
        l?;
        n += 1;
    }
    Ok(n)
}

/// The next row after `from` (or the one before it, going `back`) that
/// `hit` accepts, wrapping round the end; `from` itself is checked last.
pub fn find(
    path: &Path,
    from: usize,
    back: bool,
    hit: impl Fn(&str) -> bool,
) -> io::Result<Option<usize>> {
    let (mut first, mut last) = (None, None);
    let (mut after, mut before) = (None, None);
    for (i, l) in BufReader::new(File::open(path)?).lines().enumerate() {
        if !hit(&l?) {
            continue;
        }
        first.get_or_insert(i);
        last = Some(i);
        if i > from && after.is_none() {
            after = Some(i);
        }
        if i < from {
            before = Some(i);
        }
    }
    Ok(if back {
        before.or(last)
    } else {
        after.or(first)
    })
}

/// The same search over rows held in memory.
pub fn find_in<T>(items: &[T], from: usize, back: bool, hit: impl Fn(&T) -> bool) -> Option<usize> {
    let n = items.len();
    if n == 0 {
        return None;
    }
    (1..=n)
        .map(|k| {
            if back {
                (from + n * 2 - k) % n
            } else {
                (from + k) % n
            }
        })
        .find(|&i| hit(&items[i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_kept_whole_and_read_a_page_at_a_time() {
        let home = tempfile::tempdir().unwrap();
        let text: String = (0..2000).map(|i| format!("line {i}\n")).collect();
        let p = keep_text(&home.path().join("s1"), &text).unwrap();
        assert!(p.starts_with(home.path().join("s1.pager")));
        assert_eq!(count(&p).unwrap(), 2000);
        assert_eq!(rows(&p, 1998, 10).unwrap(), vec!["line 1998", "line 1999"]);
        assert_eq!(rows(&p, 0, 2).unwrap(), vec!["line 0", "line 1"]);
        let mode = {
            use std::os::unix::fs::PermissionsExt;
            std::fs::metadata(home.path().join("s1.pager"))
                .unwrap()
                .permissions()
                .mode()
        };
        assert_eq!(mode & 0o077, 0, "only the owner reads it");
    }

    #[test]
    fn search_wraps_both_ways() {
        let home = tempfile::tempdir().unwrap();
        let p = keep_text(&home.path().join("s1"), "a\nneedle 1\nb\nneedle 3\nc\n").unwrap();
        let hit = |l: &str| l.contains("needle");
        assert_eq!(find(&p, 0, false, hit).unwrap(), Some(1));
        assert_eq!(find(&p, 1, false, hit).unwrap(), Some(3));
        assert_eq!(find(&p, 3, false, hit).unwrap(), Some(1), "wraps");
        assert_eq!(find(&p, 3, true, hit).unwrap(), Some(1));
        assert_eq!(find(&p, 1, true, hit).unwrap(), Some(3), "wraps back");
        assert_eq!(find(&p, 0, false, |l| l == "zzz").unwrap(), None);
        let v = ["a", "needle", "b", "needle"];
        assert_eq!(find_in(&v, 1, false, |l| l.contains("needle")), Some(3));
        assert_eq!(find_in(&v, 3, false, |l| l.contains("needle")), Some(1));
        assert_eq!(find_in(&v, 1, true, |l| l.contains("needle")), Some(3));
        assert_eq!(find_in::<&str>(&[], 0, false, |_| true), None);
    }

    #[test]
    fn the_index_reads_any_page_as_rows_does() {
        let home = tempfile::tempdir().unwrap();
        let text: String = (0..2000).map(|i| format!("line {i}\n")).collect();
        let p = keep_text(&home.path().join("s1"), &text).unwrap();
        let ix = index(&p).unwrap();
        assert_eq!(ix.rows, 2000);
        for from in [0, 1, 255, 256, 257, 1000, 1999, 2000, 5000] {
            assert_eq!(
                rows_at(&p, &ix, from, 7).unwrap(),
                rows(&p, from, 7).unwrap(),
                "{from}"
            );
        }
        // No newline at the end, and nothing at all.
        std::fs::write(&p, "a\nb").unwrap();
        let ix = index(&p).unwrap();
        assert_eq!(
            (ix.rows, rows_at(&p, &ix, 1, 5).unwrap()),
            (2, vec!["b".to_string()])
        );
        std::fs::write(&p, "").unwrap();
        let ix = index(&p).unwrap();
        assert_eq!((ix.rows, rows_at(&p, &ix, 0, 5).unwrap()), (0, vec![]));
    }

    /// A busy session's outputs stay within the budget: the oldest go.
    #[test]
    fn the_pager_folder_keeps_the_newest_within_its_budget() {
        let home = tempfile::tempdir().unwrap();
        let scratch = home.path().join("s1");
        let kb: String = "x".repeat(1023) + "\n";
        let mut kept = Vec::new();
        for _ in 0..10 {
            kept.push(keep_text(&scratch, &kb).unwrap());
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let d = dir(&scratch).unwrap();
        trim(&d, 3 * 1024).unwrap();
        let left: Vec<bool> = kept.iter().map(|p| p.exists()).collect();
        assert_eq!(
            left,
            [vec![false; 7], vec![true; 3]].concat(),
            "the newest three stay"
        );
        // Creating a file trims too (the budget is large: nothing goes).
        keep_text(&scratch, "y\n").unwrap();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 4);
    }

    #[test]
    fn a_row_never_splits() {
        let home = tempfile::tempdir().unwrap();
        let mut s = Sink::create(&home.path().join("s1"), "rows").unwrap();
        s.push("one\ntwo").unwrap();
        let (p, n) = s.finish().unwrap();
        assert_eq!(n, 1);
        assert_eq!(rows(&p, 0, 5).unwrap(), vec!["one two"]);
    }
}
