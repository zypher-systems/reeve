//! Editing an order, skill or note in `$EDITOR`.
//!
//! The editor works on a private copy, never on the file itself, and the
//! copy is saved with the window's save (`reeve_app::editsave`): only over
//! what was opened, atomically, through links, and receipted with the bytes
//! it really replaced. Editing the file in place left the receipt holding
//! the version from before the editor opened, so if the file changed while
//! it was open (and the editor's own warning was waved through), undo put
//! that old version back and lost the change made in between.
//!
//! When a save is refused the terminal asks what to do, as the window keeps
//! its editor open: save over it, edit again, or drop the text. A draft that
//! can't be saved or asked about is left on disk, and its path is shown.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use reeve_app::App;
use reeve_app::editsave::EditSaved;

use crate::view::{Speaker, View};

/// What to do after a save was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Save the text again: over the change seen (a conflict), or simply
    /// retry (a failed write).
    Save,
    /// Back into the editor with the text.
    Edit,
    /// Drop the text.
    Discard,
}

/// Why a save was refused, for the question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The file changed (or went, or appeared) while it was open.
    Conflict { why: String, gone: bool },
    /// It couldn't be written, or the draft couldn't be read.
    Failed(String),
}

/// Open what the controller asked for in an editor and save the result.
/// `editor` runs the editor on the draft's path; `ask` asks the owner what
/// to do about a refused save (`None`: no answer, keep the draft).
pub fn edit(
    app: &App,
    view: &mut View,
    editor: &mut dyn FnMut(&Path) -> Result<(), String>,
    ask: &mut dyn FnMut(&Refusal) -> Option<Answer>,
) {
    let opened = match app.edit_open(view) {
        None => return,
        Some(Err(e)) => {
            view.push(Speaker::Error, e);
            return;
        }
        Some(Ok(o)) => o,
    };
    let mut editing = opened.editing;
    let name = opened
        .path
        .file_name()
        .map_or_else(|| "draft".into(), |n| n.to_os_string());
    // Private (0700), and named like the file so the editor knows the kind.
    let dir = match tempfile::Builder::new().prefix("reeve-edit-").tempdir() {
        Ok(d) => d,
        Err(e) => {
            view.push(Speaker::Error, format!("couldn't make a draft: {e}"));
            return;
        }
    };
    let draft = dir.path().join(name);
    let start = editing.baseline().unwrap_or_default().to_vec();
    if let Err(e) = std::fs::write(&draft, &start) {
        view.push(Speaker::Error, format!("couldn't make a draft: {e}"));
        return;
    }
    let mut run_editor = true;
    loop {
        if run_editor {
            if let Err(e) = editor(&draft) {
                // The editor never ran (or the draft is as it was): no text
                // of the owner's to keep.
                if std::fs::read(&draft).is_ok_and(|b| b == start) {
                    view.push(Speaker::Error, e);
                    return;
                }
                return keep(view, dir, &draft, &e);
            }
        }
        let refusal = match std::fs::read(&draft).map(String::from_utf8) {
            Err(e) => Refusal::Failed(format!("couldn't read the draft: {e}")),
            Ok(Err(_)) => Refusal::Failed("the text isn't UTF-8, so it wasn't saved".into()),
            Ok(Ok(text)) if Some(text.as_bytes()) == editing.baseline() => {
                // Nothing to write over what's there (the text as opened, or
                // what a refused save saw since).
                app.edit_untouched(view, &editing);
                return;
            }
            Ok(Ok(text)) => match app.edit_save(view, &mut editing, &text) {
                EditSaved::Saved => return,
                EditSaved::Conflict(why) => Refusal::Conflict {
                    why,
                    gone: editing.baseline().is_none(),
                },
                EditSaved::Failed(why) => Refusal::Failed(why),
            },
        };
        match ask(&refusal) {
            Some(Answer::Save) => run_editor = false,
            Some(Answer::Edit) => run_editor = true,
            Some(Answer::Discard) => {
                let what = match &refusal {
                    Refusal::Conflict { why, .. } | Refusal::Failed(why) => why,
                };
                view.push(Speaker::System, format!("{what} Your text was dropped."));
                return;
            }
            None => {
                let what = match &refusal {
                    Refusal::Conflict { why, .. } | Refusal::Failed(why) => why.clone(),
                };
                return keep(view, dir, &draft, &what);
            }
        }
    }
}

/// Leave the draft where it is and say where.
fn keep(view: &mut View, dir: tempfile::TempDir, draft: &Path, why: &str) {
    let _kept: PathBuf = dir.keep();
    view.push(
        Speaker::Error,
        format!(
            "{why} Nothing was saved; your text is in {}.",
            draft.display()
        ),
    );
}

/// Ask on the terminal (the TUI has handed it to the editor and not taken
/// it back yet). No answer (end of input, an error) is `None`.
pub fn ask_terminal(r: &Refusal) -> Option<Answer> {
    let stdin = io::stdin();
    let mut err = io::stderr();
    loop {
        let (why, save) = match r {
            Refusal::Conflict { why, gone: true } => (why, "s: save it back with your text"),
            Refusal::Conflict { why, gone: false } => (why, "s: save over that change"),
            Refusal::Failed(why) => (why, "s: try the save again"),
        };
        let _ = write!(
            err,
            "\r\n{why}\r\n{save} · e: edit your text again · d: drop your text\r\n> "
        );
        let _ = err.flush();
        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {}
        }
        match line.trim() {
            "s" | "S" => return Some(Answer::Save),
            "e" | "E" => return Some(Answer::Edit),
            "d" | "D" => return Some(Answer::Discard),
            _ => {}
        }
    }
}

/// Run `$VISUAL`, `$EDITOR` or nano on `path`, as the shell would.
pub fn run_editor(path: &Path) -> Result<(), String> {
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .unwrap_or_else(|_| "nano".into());
    std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("{editor} \"$1\""))
        .arg("sh")
        .arg(path)
        .status()
        .map(|_| ())
        .map_err(|e| format!("couldn't run {editor}: {e}"))
}

/// The editing that's waiting on the controller, if any.
pub fn wanted(view: &View) -> bool {
    view.edit_file.is_some() || view.edit_request.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_core::config::Config;
    use reeve_core::receipts::ReceiptBook;

    fn start(home: &Path) -> (App, View) {
        let (app, view, _rx) = App::start(Config::default(), home.to_path_buf(), "tui").unwrap();
        (app, view)
    }

    /// The pre-image the newest receipt's undo puts back.
    fn last_pre(home: &Path) -> Option<Vec<u8>> {
        let r = ReceiptBook::new(home).recent(1).pop().expect("a receipt");
        let Some(reeve_core::undo::Undo::Files { changes }) = r.undo else {
            panic!("a file receipt");
        };
        changes[0].pre.as_ref().map(|b| {
            reeve_core::undo::UndoStore::new(home)
                .get(&b.sha256)
                .unwrap()
        })
    }

    #[test]
    fn a_change_made_while_the_editor_was_open_is_caught_and_receipted() {
        let dir = tempfile::tempdir().unwrap();
        let (app, mut view) = start(dir.path());
        let orders = reeve_core::orders::Orders::new(dir.path());
        std::fs::create_dir_all(orders.dir()).unwrap();
        let path = orders.path("nightly").unwrap();
        std::fs::write(&path, "opened").unwrap();
        view.edit_file = Some(path.clone());

        // Someone else writes the file while the editor is open; the owner
        // saves their text.
        let mut runs = 0;
        let mut editor = |draft: &Path| {
            runs += 1;
            assert_ne!(draft, path, "the editor works on a copy");
            assert_eq!(std::fs::read(draft).unwrap(), b"opened");
            std::fs::write(&path, "theirs").unwrap();
            std::fs::write(draft, "mine").unwrap();
            Ok(())
        };
        let mut asked = Vec::new();
        let mut ask = |r: &Refusal| {
            asked.push(r.clone());
            // Not written over unasked: the other change is still there.
            assert_eq!(std::fs::read(&path).unwrap(), b"theirs");
            assert!(ReceiptBook::new(dir.path()).recent(1).is_empty());
            Some(Answer::Save)
        };
        edit(&app, &mut view, &mut editor, &mut ask);
        assert_eq!(runs, 1);
        assert!(
            matches!(&asked[..], [Refusal::Conflict { why, gone: false }]
                if why.contains("changed since you opened it")),
            "{asked:?}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"mine");
        // Undo puts back what the save really replaced, not what was opened.
        assert_eq!(last_pre(dir.path()).as_deref(), Some(&b"theirs"[..]));
    }

    #[test]
    fn a_plain_edit_saves_and_receipts_what_was_there() {
        let dir = tempfile::tempdir().unwrap();
        let (app, mut view) = start(dir.path());
        let skills = reeve_core::skills::Skills::new(dir.path());
        std::fs::create_dir_all(skills.dir()).unwrap();
        let path = skills.path("tidy").unwrap();
        std::fs::write(&path, "opened").unwrap();
        view.edit_file = Some(path.clone());
        edit(
            &app,
            &mut view,
            &mut |d: &Path| std::fs::write(d, "mine").map_err(|e| e.to_string()),
            &mut |r: &Refusal| panic!("asked: {r:?}"),
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"mine");
        assert_eq!(last_pre(dir.path()).as_deref(), Some(&b"opened"[..]));
        assert!(view.edit_file.is_none());
    }

    #[test]
    fn no_change_writes_nothing_and_a_drop_keeps_their_change() {
        let dir = tempfile::tempdir().unwrap();
        let (app, mut view) = start(dir.path());
        let orders = reeve_core::orders::Orders::new(dir.path());
        std::fs::create_dir_all(orders.dir()).unwrap();
        let path = orders.path("nightly").unwrap();
        std::fs::write(&path, "opened").unwrap();

        // Closed without a change: nothing written, nothing receipted.
        view.edit_file = Some(path.clone());
        edit(
            &app,
            &mut view,
            &mut |_: &Path| {
                std::fs::write(&path, "theirs").unwrap();
                Ok(())
            },
            &mut |r: &Refusal| panic!("asked: {r:?}"),
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"theirs");
        assert!(ReceiptBook::new(dir.path()).recent(1).is_empty());

        // Deleted while open, then the text dropped: not written back.
        view.edit_file = Some(path.clone());
        let mut asked = Vec::new();
        edit(
            &app,
            &mut view,
            &mut |d: &Path| {
                std::fs::remove_file(&path).unwrap();
                std::fs::write(d, "mine").map_err(|e| e.to_string())
            },
            &mut |r: &Refusal| {
                asked.push(r.clone());
                Some(Answer::Discard)
            },
        );
        assert!(
            matches!(&asked[..], [Refusal::Conflict { gone: true, .. }]),
            "{asked:?}"
        );
        assert!(!path.exists());
        assert!(ReceiptBook::new(dir.path()).recent(1).is_empty());
    }

    #[test]
    fn a_failed_save_can_be_edited_again_and_an_unanswered_one_keeps_the_draft() {
        let dir = tempfile::tempdir().unwrap();
        let (app, mut view) = start(dir.path());
        let orders = reeve_core::orders::Orders::new(dir.path());
        std::fs::create_dir_all(orders.dir()).unwrap();
        let path = orders.path("nightly").unwrap();
        std::fs::write(&path, "opened").unwrap();
        view.edit_file = Some(path.clone());

        // The first save fails (a directory took the file's place); the
        // owner edits again after it's put right, and that save goes through.
        let mut runs = 0;
        let mut editor = |d: &Path| {
            runs += 1;
            if runs == 1 {
                std::fs::remove_file(&path).unwrap();
                std::fs::create_dir(&path).unwrap();
                std::fs::write(d, "mine").unwrap();
            } else {
                // The draft is still the owner's text.
                assert_eq!(std::fs::read(d).unwrap(), b"mine");
                std::fs::write(d, "mine, again").unwrap();
            }
            Ok(())
        };
        let mut ask = |r: &Refusal| {
            assert!(matches!(r, Refusal::Failed(_)), "{r:?}");
            std::fs::remove_dir(&path).unwrap();
            std::fs::write(&path, "opened").unwrap();
            Some(Answer::Edit)
        };
        edit(&app, &mut view, &mut editor, &mut ask);
        assert_eq!(runs, 2);
        assert_eq!(std::fs::read(&path).unwrap(), b"mine, again");

        // No answer: nothing written, and the draft left where it's shown.
        view.edit_file = Some(path.clone());
        edit(
            &app,
            &mut view,
            &mut |d: &Path| {
                std::fs::write(&path, "theirs").unwrap();
                std::fs::write(d, "kept").map_err(|e| e.to_string())
            },
            &mut |_: &Refusal| None,
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"theirs");
        let said = view
            .entries
            .iter()
            .rev()
            .find(|e| e.who == Speaker::Error)
            .map(|e| e.text.clone())
            .unwrap();
        let kept = said
            .split("your text is in ")
            .nth(1)
            .unwrap()
            .trim_end_matches('.');
        let kept = PathBuf::from(kept);
        assert_eq!(std::fs::read(&kept).unwrap(), b"kept");
        std::fs::remove_dir_all(kept.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_linked_skill_is_saved_through_its_link() {
        let dir = tempfile::tempdir().unwrap();
        let (app, mut view) = start(dir.path());
        let skills = reeve_core::skills::Skills::new(dir.path());
        std::fs::create_dir_all(skills.dir()).unwrap();
        let real = dir.path().join("dotfiles.md");
        std::fs::write(&real, "opened").unwrap();
        let path = skills.path("tidy").unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        view.edit_file = Some(path.clone());
        edit(
            &app,
            &mut view,
            &mut |d: &Path| std::fs::write(d, "mine").map_err(|e| e.to_string()),
            &mut |r: &Refusal| panic!("asked: {r:?}"),
        );
        assert!(std::fs::symlink_metadata(&path).unwrap().is_symlink());
        assert_eq!(std::fs::read(&real).unwrap(), b"mine");
    }
}
