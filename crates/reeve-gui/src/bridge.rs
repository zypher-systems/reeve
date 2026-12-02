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
use reeve_core::config::Config;
use reeve_observer::Sampler;

use crate::state;

/// The event the window listens to.
pub const STATE_EVENT: &str = "state";

/// What the window asks of the controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cmd {
    /// The page loaded (or reloaded): send the state even if unchanged.
    Hello,
    /// Open a sidebar item by id (`chat`, `board`, `needs`, …).
    Open(String),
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
            Ok(Cmd::Open(id)) => {
                if let Some(screen) = state::screen_for(&id) {
                    app.go(&mut view, screen);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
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
