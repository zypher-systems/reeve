//! Saving a file from a front end's own editor (the window's), where the
//! TUI hands the file to `$EDITOR`.
//!
//! `$EDITOR` owns its own write: vim, nano and the rest warn when the file
//! changed on disk since they read it. An editor drawn by Reeve has to do
//! that itself, so a save here writes only over what was opened: a file
//! changed, created or deleted meanwhile is refused, the draft is kept, and
//! the next save writes over the version the refusal saw (and no other).
//! The write is atomic, and the receipt's "before" is the bytes actually
//! replaced, not the ones first opened.

use std::path::{Path, PathBuf};

use reeve_core::memory::Layer;

use crate::controller::App;
use crate::view::View;

/// A file open in a front end's own editor.
#[derive(Debug, Clone, PartialEq)]
pub enum Editing {
    /// An order or skill file, and what it held when opened (or when a
    /// refused save last looked).
    File(PathBuf, Option<Vec<u8>>),
    /// A memory note, and what it held likewise.
    Note(Layer, String, Option<Vec<u8>>),
}

/// What the editor shows when it opens.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    pub editing: Editing,
    pub title: String,
    pub path: PathBuf,
    pub text: String,
}

/// How a save went.
#[derive(Debug, Clone, PartialEq)]
pub enum EditSaved {
    /// Written, checked and receipted: the editor closes.
    Saved,
    /// The file isn't what was opened. Nothing written; the editor keeps
    /// the draft, and saving again writes over the version seen here.
    Conflict(String),
    /// Nothing written (or not known to be): the editor keeps the draft
    /// and its baseline, so a retry is checked the same way.
    Failed(String),
}

/// Why [`write_unchanged`] wrote nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum Refused {
    /// The file holds `now` (`None`: it's gone), not what was opened.
    Changed { now: Option<Vec<u8>>, why: String },
    /// It couldn't be read or written.
    Failed(String),
}

/// What a file holds now (`None`: there's no file). Any other read error
/// is an error: an unreadable file is never taken for an absent one.
fn current(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Write `text` to `path` atomically, only if it still holds `opened`
/// (`None`: there was no file). Returns what it held, for the receipt.
pub fn write_unchanged(
    path: &Path,
    opened: Option<&[u8]>,
    text: &[u8],
) -> Result<Option<Vec<u8>>, Refused> {
    let now = current(path).map_err(Refused::Failed)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    if now.as_deref() != opened {
        let what = match (opened, &now) {
            (Some(_), None) => "was deleted",
            (None, Some(_)) => "was created",
            _ => "changed",
        };
        let again = if now.is_none() {
            "Saving again writes it back with your text"
        } else {
            "Saving again writes over that change"
        };
        return Err(Refused::Changed {
            why: format!(
                "{name} {what} since you opened it, so nothing was saved. Your text is still \
                 here. {again}; Cancel and open it again to see what's there now."
            ),
            now,
        });
    }
    // Keep the file's own mode; a new one is private, as Reeve writes them.
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).map_or(0o600, |m| m.permissions().mode() & 0o7777)
    };
    reeve_core::undo::write_atomic(path, text, Some(mode))
        .map_err(|e| Refused::Failed(format!("{}: {e}", path.display())))?;
    Ok(now)
}

impl App {
    /// The file the controller wants edited, read, for the front end's
    /// own editor. A file that can't be read (other than not being there)
    /// isn't opened: an empty editor saved over it would wipe it.
    pub fn edit_open(&self, view: &mut View) -> Option<Result<Opened, String>> {
        let (editing, title, path) = if let Some(path) = view.edit_file.take() {
            let title = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (Editing::File(path.clone(), None), title, path)
        } else if let Some((layer, id)) = view.edit_request.take() {
            let path = self.memory.path(layer, &id);
            (Editing::Note(layer, id.clone(), None), id, path)
        } else {
            return None;
        };
        let before = match current(&path) {
            Ok(b) => b,
            Err(e) => return Some(Err(format!("couldn't open {e}"))),
        };
        let text = before
            .as_deref()
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default();
        let editing = match editing {
            Editing::File(p, _) => Editing::File(p, before),
            Editing::Note(l, id, _) => Editing::Note(l, id, before),
        };
        Some(Ok(Opened {
            editing,
            title,
            path,
            text,
        }))
    }

    /// Save the editor's text over the file it opened, then check and
    /// receipt it as after `$EDITOR`. On a conflict `editing` takes the
    /// version the conflict saw as its baseline, so saving again writes
    /// over that version and still refuses any later change.
    pub fn edit_save(&self, view: &mut View, editing: &mut Editing, text: &str) -> EditSaved {
        let (path, opened) = match editing {
            Editing::File(p, b) => (p.clone(), b),
            Editing::Note(l, id, b) => (self.memory.path(*l, id), b),
        };
        let before = match write_unchanged(&path, opened.as_deref(), text.as_bytes()) {
            Ok(before) => before,
            Err(Refused::Changed { now, why }) => {
                *opened = now;
                return EditSaved::Conflict(why);
            }
            Err(Refused::Failed(why)) => return EditSaved::Failed(why),
        };
        match editing {
            Editing::File(path, _) => {
                if path.starts_with(reeve_core::skills::Skills::new(&self.home).dir()) {
                    self.skill_edited(view, path, before);
                } else {
                    self.order_edited(view, path, before);
                }
            }
            Editing::Note(layer, id, _) => {
                let before = before.map(|b| String::from_utf8_lossy(&b).into_owned());
                self.edited(view, *layer, id, before);
            }
        }
        EditSaved::Saved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_writes_only_over_what_was_opened() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("f.toml");
        std::fs::write(&p, "one").unwrap();
        // Changed meanwhile: refused, the change kept, and what's there now
        // handed back as the next baseline.
        std::fs::write(&p, "two").unwrap();
        match write_unchanged(&p, Some(b"one"), b"mine") {
            Err(Refused::Changed { now, why }) => {
                assert_eq!(now.as_deref(), Some(&b"two"[..]));
                assert!(why.contains("changed since you opened it"), "{why}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        // Against that version it writes, and says what it replaced.
        assert_eq!(
            write_unchanged(&p, Some(b"two"), b"mine"),
            Ok(Some(b"two".to_vec()))
        );
        assert_eq!(std::fs::read(&p).unwrap(), b"mine");
        // Deleted meanwhile: refused, not recreated.
        std::fs::remove_file(&p).unwrap();
        match write_unchanged(&p, Some(b"mine"), b"again") {
            Err(Refused::Changed { now: None, why }) => assert!(why.contains("was deleted")),
            other => panic!("{other:?}"),
        }
        assert!(!p.exists());
        // Created meanwhile, where there was none: refused.
        std::fs::write(&p, "theirs").unwrap();
        assert!(matches!(
            write_unchanged(&p, None, b"mine"),
            Err(Refused::Changed { now: Some(_), .. })
        ));
        assert_eq!(std::fs::read(&p).unwrap(), b"theirs");
    }

    #[test]
    fn a_save_keeps_the_files_mode_and_leaves_no_temp_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("n.md");
        std::fs::write(&p, "a").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o640)).unwrap();
        write_unchanged(&p, Some(b"a"), b"b").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"b");
        assert_eq!(
            std::fs::metadata(&p).unwrap().permissions().mode() & 0o7777,
            0o640
        );
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("n.md")]);
    }

    #[test]
    fn a_failed_write_writes_nothing_and_keeps_the_baseline() {
        // A directory where the file was: neither readable as a file nor
        // replaceable. The save fails; nothing is taken for "absent".
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.toml");
        std::fs::create_dir(&p).unwrap();
        assert!(matches!(
            write_unchanged(&p, Some(b"x"), b"y"),
            Err(Refused::Failed(_))
        ));
        assert!(p.is_dir());
    }
}
