//! Long text kept on disk for the pager: a diff past what a card shows, a
//! tool's whole output. It's written once beside the session's scratch
//! folder (see [`dir`]) and read back a page at a time, so a 100,000-row
//! diff costs the front ends a page, not the whole thing. It's pruned with
//! scratch after a week.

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
        let path = fresh(&dir(scratch)?, ext);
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
    fn a_row_never_splits() {
        let home = tempfile::tempdir().unwrap();
        let mut s = Sink::create(&home.path().join("s1"), "rows").unwrap();
        s.push("one\ntwo").unwrap();
        let (p, n) = s.finish().unwrap();
        assert_eq!(n, 1);
        assert_eq!(rows(&p, 0, 5).unwrap(), vec!["one two"]);
    }
}
