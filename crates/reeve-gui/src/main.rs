//! `reeve-gui`: Reeve in a window. The same controller and worker as the
//! TUI (`reeve-app`), drawn by a web view. Only one front end runs at a
//! time; a window opened while the TUI runs says so.

#![forbid(unsafe_code)]

mod area;
mod bridge;
mod keys;
mod single;
mod smoke;
mod state;
mod tray;

use std::process::ExitCode;
use std::sync::mpsc;

use reeve_core::config;

use bridge::Cmd;

/// The page loaded: send it the state.
#[tauri::command]
fn hello(cmds: tauri::State<'_, mpsc::Sender<Cmd>>) {
    let _ = cmds.send(Cmd::Hello);
}

/// Open a sidebar item.
#[tauri::command]
fn open(id: String, cmds: tauri::State<'_, mpsc::Sender<Cmd>>) {
    let _ = cmds.send(Cmd::Open(id));
}

/// Send a message to Reeve, and say whether it was taken: the composer
/// clears its box only on `Ok` (a question held through New session is
/// taken). `composer`: sent from the composer. Waited for off the main
/// thread.
#[tauri::command]
async fn send(
    text: String,
    composer: Option<bool>,
    cmds: tauri::State<'_, mpsc::Sender<Cmd>>,
) -> Result<(), bridge::Refused> {
    let cmds = cmds.inner().clone();
    // Only the composer keeps refused text to send again; anything else
    // (an area's "Ask Reeve") gets no "send again" hint.
    let composer = composer.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || bridge::ask_send(&cmds, text, composer))
        .await
        .unwrap_or_else(|_| {
            Err(bridge::Refused {
                message: "Reeve couldn't take that message. Nothing was sent.".into(),
                busy: false,
            })
        })
}

/// "Load earlier": more of the session's chat.
#[tauri::command]
fn chat_earlier(cmds: tauri::State<'_, mpsc::Sender<Cmd>>) {
    let _ = cmds.send(Cmd::ChatEarlier);
}

/// "Show all": the whole output of the tool call at chat entry `n`.
/// Waited for off the main thread.
#[tauri::command]
async fn full_result(
    n: usize,
    call: String,
    cmds: tauri::State<'_, mpsc::Sender<Cmd>>,
) -> Result<String, String> {
    let cmds = cmds.inner().clone();
    tauri::async_runtime::spawn_blocking(move || bridge::ask_full_result(&cmds, n, call))
        .await
        .unwrap_or_else(|_| Err("Reeve isn't running in this window.".into()))
}

/// Stop the running turn.
#[tauri::command]
fn stop(cmds: tauri::State<'_, mpsc::Sender<Cmd>>) {
    let _ = cmds.send(Cmd::Stop);
}

/// Start a new session.
#[tauri::command]
fn new_session(cmds: tauri::State<'_, mpsc::Sender<Cmd>>) {
    let _ = cmds.send(Cmd::NewSession);
}

/// Answer the approval card.
#[tauri::command]
fn answer(
    id: u64,
    decision: String,
    typed: Option<String>,
    reason: Option<String>,
    cmds: tauri::State<'_, mpsc::Sender<Cmd>>,
) {
    let _ = cmds.send(Cmd::Answer {
        id,
        decision,
        typed: typed.unwrap_or_default(),
        reason,
    });
}

/// The sudo password (`None`: cancel). It goes straight to the controller,
/// which hands it to sudo through askpass; nothing here keeps it.
#[tauri::command]
fn password(secret: Option<String>, remember: bool, cmds: tauri::State<'_, mpsc::Sender<Cmd>>) {
    let _ = cmds.send(Cmd::Password(secret.map(|s| (s, remember))));
}

/// A button in an area (see `bridge::action`).
#[tauri::command]
fn act(action: serde_json::Value, cmds: tauri::State<'_, mpsc::Sender<Cmd>>) {
    let _ = cmds.send(Cmd::Act(action));
}

/// Search everything; the results come back as a "search" event.
#[tauri::command]
fn search(query: String, round: u64, cmds: tauri::State<'_, mpsc::Sender<Cmd>>) {
    let _ = cmds.send(Cmd::Search { query, round });
}

/// Go to a search result: row `index` of the results numbered `round`.
#[tauri::command]
fn pick(index: usize, round: u64, cmds: tauri::State<'_, mpsc::Sender<Cmd>>) {
    let _ = cmds.send(Cmd::Pick { index, round });
}

/// Save the file in the window's editor (`None`: close it unsaved).
#[tauri::command]
fn edit_save(text: Option<String>, cmds: tauri::State<'_, mpsc::Sender<Cmd>>) {
    let _ = cmds.send(Cmd::EditSave(text));
}

/// Reeve's config and home, made private as `reeve` does.
fn start() -> bridge::Start {
    let home = config::home_dir();
    config::private_dir(&home).map_err(|e| format!("{}: {e}", home.display()))?;
    let cfg = config::load_at(&home).map_err(|e| e.to_string())?;
    Ok((cfg, home))
}

fn main() -> ExitCode {
    // sudo runs this binary too: as the askpass link, and as `reeve-gui
    // root` for the root file helper (both are `current_exe()`), exactly
    // as it runs `reeve`. Neither reads Reeve's config or opens a window.
    let argv0 = std::env::args().next().unwrap_or_default();
    if std::path::Path::new(&argv0)
        .file_name()
        .is_some_and(|n| n == reeve_core::sudo::HELPER_NAME)
    {
        return ExitCode::from(reeve_core::sudo::helper_main() as u8);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut area: Option<String> = None;
    match args.first().map(String::as_str) {
        Some("root") => return ExitCode::from(reeve_core::root::root_main() as u8),
        // For packages and the installer to check what's installed without
        // opening a window.
        Some("--version" | "-V") => {
            println!("reeve-gui {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        // The tray icon, started by its user unit beside reeved.
        Some("tray") => return tray::main(),
        // Open on a sidebar item (`needs`, `chat`, `settings`, …).
        Some("--open") => match args.get(1) {
            Some(a) if single::valid_area(a) => area = Some(a.clone()),
            _ => {
                eprintln!("reeve-gui: --open needs an area: chat, board, needs, settings, …");
                return ExitCode::FAILURE;
            }
        },
        _ => {}
    }

    // A window is open already: it comes forward instead.
    let home = config::home_dir();
    if single::forward(&home, area.as_deref().unwrap_or("")) {
        return ExitCode::SUCCESS;
    }

    let (tx, rx) = mpsc::channel::<Cmd>();
    let socket_tx = tx.clone();
    if let Some(a) = area {
        let _ = tx.send(Cmd::Open(a));
    }
    let result = tauri::Builder::default()
        .manage(tx)
        .invoke_handler(tauri::generate_handler![
            hello,
            open,
            send,
            stop,
            new_session,
            answer,
            password,
            act,
            search,
            pick,
            edit_save,
            chat_earlier,
            full_result,
            keys::keys
        ])
        .setup(move |app| {
            smoke::console(app.handle());
            bridge::spawn(start(), app.handle().clone(), rx, socket_tx);
            Ok(())
        })
        .run(tauri::generate_context!());
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("reeve-gui: {e}");
            ExitCode::FAILURE
        }
    }
}
