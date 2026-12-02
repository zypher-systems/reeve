//! One front end at a time. The TUI and the GUI run the same controller
//! over the same `~/.reeve`, and two of them at once would each answer
//! approvals and write receipts for sessions the other doesn't know about.
//! Whichever starts first holds `~/.reeve/frontend.lock` until it exits
//! (or dies: the kernel drops the lock with the process); a second one is
//! told which front end is open and doesn't start.

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// The lock file, under Reeve's home.
pub fn path(home: &Path) -> PathBuf {
    home.join("frontend.lock")
}

/// Held for as long as a front end runs.
#[derive(Debug)]
pub struct FrontLock {
    _file: fs::File,
}

/// Take the lock for `front` (`tui`, `gui`), or say who holds it.
pub fn take(home: &Path, front: &str) -> Result<FrontLock, String> {
    let p = path(home);
    let mut f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(&p)
        .map_err(|e| format!("{}: {e}", p.display()))?;
    if rustix::fs::flock(&f, rustix::fs::FlockOperation::NonBlockingLockExclusive).is_err() {
        let mut held = String::new();
        let _ = f.read_to_string(&mut held);
        return Err(busy_message(&held));
    }
    // Who holds it, for the next one to say. Best effort: the lock is what
    // counts, not this line.
    let _ = f.set_len(0);
    let _ = f.seek(SeekFrom::Start(0));
    let _ = writeln!(f, "{front} {}", std::process::id());
    Ok(FrontLock { _file: f })
}

/// What a second front end says, from the holder's line (`gui 4242`).
fn busy_message(held: &str) -> String {
    let mut words = held.split_whitespace();
    let who = match words.next() {
        Some("tui") => "Reeve's TUI",
        Some("gui") => "Reeve's window",
        _ => "Another Reeve",
    };
    match words.next().and_then(|p| p.parse::<u32>().ok()) {
        Some(pid) => format!(
            "{who} is already open (process {pid}). Reeve runs one front end at a time: close it and start this one again."
        ),
        None => format!(
            "{who} is already open. Reeve runs one front end at a time: close it and start this one again."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_front_end_is_told_who_is_open() {
        let dir = tempfile::tempdir().unwrap();
        let held = take(dir.path(), "tui").unwrap();
        // flock is per open file, so a second open in this process is
        // refused just as another process would be.
        let err = take(dir.path(), "gui").unwrap_err();
        assert!(err.contains("Reeve's TUI is already open"), "{err}");
        assert!(
            err.contains(&format!("process {}", std::process::id())),
            "{err}"
        );
        drop(held);
        let again = take(dir.path(), "gui");
        assert!(again.is_ok(), "free once the first one is gone");
    }

    #[test]
    fn the_lock_file_is_the_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let _l = take(dir.path(), "gui").unwrap();
        let mode = fs::metadata(path(dir.path())).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn an_unreadable_holder_line_still_reads_well() {
        assert!(busy_message("").starts_with("Another Reeve is already open."));
        assert!(busy_message("gui x").starts_with("Reeve's window is already open."));
    }
}
