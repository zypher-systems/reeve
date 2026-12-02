//! The controller thread: the window's counterpart of the TUI's loop. It
//! owns the shared controller and its `View`, hands it the worker's
//! messages and the window's requests, samples the machine once a second,
//! and sends the window a new `State` whenever the picture changes.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use reeve_app::App;
use reeve_app::overlay::Action;
use reeve_app::view::View;
use reeve_core::agent::Decision;
use reeve_core::config::Config;
use reeve_observer::Sampler;

use crate::state;

/// The event the window listens to.
pub const STATE_EVENT: &str = "state";
/// A one-line note for the window (why a request was refused).
pub const NOTICE_EVENT: &str = "notice";

/// What the window asks of the controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cmd {
    /// The page loaded (or reloaded): send the state even if unchanged.
    Hello,
    /// Open a sidebar item by id (`chat`, `board`, `needs`, …).
    Open(String),
    /// Send a message to Reeve.
    Send(String),
    /// Stop the running turn.
    Stop,
    /// Start a new session.
    NewSession,
    /// Answer the approval card: `approve`, `allow_change`, `allow_turn`,
    /// `allow_session` or `deny` (with an optional reason), and for the
    /// safeguard floor the confirmation typed.
    Answer {
        decision: String,
        typed: String,
        reason: Option<String>,
    },
    /// The sudo password, and whether to keep it a few minutes; `None`
    /// refuses.
    Password(Option<(String, bool)>),
}

/// The decision a button names.
pub fn decision(name: &str, reason: Option<String>) -> Option<Decision> {
    Some(match name {
        "approve" => Decision::Approve,
        "allow_change" => Decision::AllowChange,
        "allow_turn" => Decision::AllowTurn,
        "allow_session" => Decision::AllowSession,
        "deny" => Decision::Deny(reason.filter(|r| !r.trim().is_empty())),
        _ => return None,
    })
}

/// How Reeve starts in this window: its config and home, or why it can't.
pub type Start = Result<(Config, PathBuf), String>;

/// Start the controller thread.
pub fn spawn(start: Start, handle: AppHandle, cmds: Receiver<Cmd>) {
    thread::Builder::new()
        .name("reeve-controller".into())
        .spawn(move || run(start, &handle, &cmds))
        .expect("start the controller thread");
}

fn send(handle: &AppHandle, s: &state::State) {
    // A window that's gone can't be told anything; the loop ends on quit.
    let _ = handle.emit(STATE_EVENT, s);
}

fn run(start: Start, handle: &AppHandle, cmds: &Receiver<Cmd>) {
    let started = start.and_then(|(cfg, home)| App::start(cfg, home, "gui"));
    let (mut app, mut view, ui_rx) = match started {
        Ok(s) => s,
        Err(why) => return blocked(why, handle, cmds),
    };
    let mut sampler = Sampler::new();
    view.sample(sampler.sample());
    let mut last_sample = Instant::now();
    let mut last: Option<state::State> = None;
    loop {
        while let Ok(msg) = ui_rx.try_recv() {
            app.receive(&mut view, msg);
        }
        if last_sample.elapsed() >= Duration::from_secs(1) {
            view.sample(sampler.sample());
            last_sample = Instant::now();
            app.poll_observer(&mut view);
            app.refresh_board(&mut view);
        }
        // Editing in $EDITOR is the terminal's way; the window gets its
        // own editors with the areas that use them.
        view.edit_file = None;
        view.edit_request = None;

        let now = state::of(&view);
        if last.as_ref() != Some(&now) {
            send(handle, &now);
            last = Some(now);
        }
        if view.quit {
            handle.exit(0);
            return;
        }
        // Wait for the window, but not past the next message or sample.
        match cmds.recv_timeout(Duration::from_millis(50)) {
            Ok(Cmd::Hello) => last = None,
            Ok(cmd) => {
                if let Err(why) = handle_cmd(&mut app, &mut view, cmd) {
                    let _ = handle.emit(NOTICE_EVENT, why);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Do what the window asked. An error is said in the window.
fn handle_cmd(app: &mut App, view: &mut View, cmd: Cmd) -> Result<(), String> {
    match cmd {
        Cmd::Hello => {}
        Cmd::Open(id) => {
            // Opening a screen clears what's on top, and sudo's question
            // must be answered, not dropped.
            if app.pw_reply.is_some() {
                return Err("Answer sudo's password question first.".into());
            }
            let screen = state::screen_for(&id).ok_or_else(|| format!("no such area: {id}"))?;
            app.go(view, screen);
        }
        Cmd::Send(text) => {
            app.send_message(view, text)?;
            app.go(view, reeve_app::view::Screen::Chat);
        }
        Cmd::Stop => app.stop(view),
        Cmd::NewSession => app.new_session(view),
        Cmd::Answer {
            decision: name,
            typed,
            reason,
        } => {
            let d = decision(&name, reason).ok_or_else(|| format!("no such answer: {name}"))?;
            app.answer_approval(view, d, &typed)?;
        }
        Cmd::Password(answer) => {
            if app.pw_reply.is_none() {
                return Err("sudo isn't asking for a password".into());
            }
            app.perform(view, Action::Password(answer));
        }
    }
    Ok(())
}

/// Reeve can't run here: keep telling the window why.
fn blocked(why: String, handle: &AppHandle, cmds: &Receiver<Cmd>) {
    let s = state::blocked(why);
    send(handle, &s);
    while let Ok(cmd) = cmds.recv() {
        if cmd == Cmd::Hello {
            send(handle, &s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_button_names_its_decision() {
        assert_eq!(decision("approve", None), Some(Decision::Approve));
        assert_eq!(decision("allow_change", None), Some(Decision::AllowChange));
        assert_eq!(decision("allow_turn", None), Some(Decision::AllowTurn));
        assert_eq!(
            decision("allow_session", None),
            Some(Decision::AllowSession)
        );
        assert_eq!(
            decision("deny", Some("not on a weekday".into())),
            Some(Decision::Deny(Some("not on a weekday".into())))
        );
        assert_eq!(
            decision("deny", Some("  ".into())),
            Some(Decision::Deny(None)),
            "a blank reason is none"
        );
        assert_eq!(decision("yolo", None), None);
    }
}
