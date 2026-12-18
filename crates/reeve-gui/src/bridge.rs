//! The controller thread: the window's counterpart of the TUI's loop. It
//! owns the shared controller and its `View`, hands it the worker's
//! messages and the window's requests, samples the machine once a second,
//! and sends the window a new `State` whenever the picture changes.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use reeve_app::App;
use reeve_app::editsave::{EditSaved, Editing};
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
        /// The card's own number (see `reeve_app::view::Pending::id`).
        id: u64,
        decision: String,
        typed: String,
        reason: Option<String>,
    },
    /// The sudo password, and whether to keep it a few minutes; `None`
    /// refuses.
    Password(Option<(String, bool)>),
    /// A button in an area: `{"do": "undo", "seq": 12}` and the like (see
    /// [`action`]).
    Act(serde_json::Value),
    /// Search everything (the TUI's ⌃K) for this.
    Search(String),
    /// Go to the search result at this index.
    Pick(usize),
    /// Save the file open in the window's editor (`None`: close it).
    EditSave(Option<String>),
}

/// The event that opens the window's editor.
pub const EDIT_EVENT: &str = "edit";
/// The event that opens the keyboard-shortcuts sheet (the TUI's `/help`).
pub const HELP_EVENT: &str = "help";

/// Open the Settings page: connections, reeved and the drafter, and
/// privacy, each the panel the TUI shows for it. `focus` is the section
/// to bring into view.
pub fn open_settings(app: &mut App, view: &mut View, focus: &str) {
    view.overlays.clear();
    // The panel pushed last is the one in focus (see `area::section`).
    let order: [&str; 3] = match focus {
        "observer" => ["privacy", "connections", "observer"],
        "privacy" => ["observer", "connections", "privacy"],
        _ => ["observer", "privacy", "connections"],
    };
    for part in order {
        match part {
            "observer" => app.open_observer(view),
            "privacy" => app.open_privacy(view),
            _ => app.command(view, "/providers"),
        }
    }
}

/// The Settings page shows all three panels. One opened on its own (from
/// search, a typed `/observer`, or after the TUI's flow closed the rest)
/// gets the other two, slipped in underneath so it keeps the focus.
fn settle_settings(app: &mut App, view: &mut View) {
    use reeve_app::overlay::Overlay;
    if !view.overlays.iter().any(crate::area::is_settings) {
        return;
    }
    let has = |view: &View, f: fn(&Overlay) -> bool| view.overlays.iter().any(f);
    let missing: Vec<&str> = [
        (
            "connections",
            has(view, |o| matches!(o, Overlay::Providers(_))),
        ),
        ("observer", has(view, |o| matches!(o, Overlay::Observer(_)))),
        ("privacy", has(view, |o| matches!(o, Overlay::Privacy(_)))),
    ]
    .into_iter()
    .filter(|(_, there)| !there)
    .map(|(name, _)| name)
    .collect();
    for part in missing {
        match part {
            "observer" => app.open_observer(view),
            "privacy" => app.open_privacy(view),
            _ => app.command(view, "/providers"),
        }
        if let Some(o) = view.overlays.pop() {
            view.overlays.insert(0, o);
        }
    }
}

/// What the editor shows.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct EditOpen {
    pub title: String,
    pub path: String,
    pub text: String,
}

/// The event that answers a save from the window's editor.
pub const EDIT_SAVED_EVENT: &str = "edit-saved";

/// How a save from the window's editor went. Only `ok` closes the editor;
/// otherwise it keeps the draft and shows `message`. After a `conflict`
/// the next save writes over the version the conflict saw.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct EditResult {
    pub ok: bool,
    pub conflict: bool,
    pub message: Option<String>,
}

/// Take a file the controller wants edited, read it, and say what to show.
fn edit_request(app: &App, view: &mut View) -> Option<Result<(Editing, EditOpen), String>> {
    Some(app.edit_open(view)?.map(|o| {
        let open = EditOpen {
            title: o.title,
            path: o.path.display().to_string(),
            text: o.text,
        };
        (o.editing, open)
    }))
}

/// A save (`Some(text)`) or a close (`None`) from the window's editor.
/// The file is written only over what was opened (see
/// `reeve_app::editsave`); on any refusal `editing` stays, for a retry.
fn edit_save(
    app: &App,
    view: &mut View,
    editing: &mut Option<Editing>,
    text: Option<String>,
) -> Option<EditResult> {
    let Some(text) = text else {
        *editing = None;
        return None;
    };
    let Some(e) = editing.as_mut() else {
        // Nothing behind this editor (it was replaced, or the controller
        // restarted): say so, and keep the text where it is.
        return Some(EditResult {
            ok: false,
            conflict: false,
            message: Some(
                "This file isn't open any more, so nothing was saved. Copy your text, \
                 then Cancel and open it again."
                    .into(),
            ),
        });
    };
    Some(match app.edit_save(view, e, &text) {
        EditSaved::Saved => {
            *editing = None;
            EditResult {
                ok: true,
                conflict: false,
                message: None,
            }
        }
        EditSaved::Conflict(why) => {
            // The conflict's version is now the baseline: none means it's gone.
            let again = if e.baseline().is_none() {
                "Saving again writes it back with your text"
            } else {
                "Saving again writes over that change"
            };
            EditResult {
                ok: false,
                conflict: true,
                message: Some(format!(
                    "{why} Your text is still here. {again}; Cancel and open it again to see \
                     what's there now."
                )),
            }
        }
        EditSaved::Failed(why) => EditResult {
            ok: false,
            conflict: false,
            message: Some(format!("Nothing was saved: {why}")),
        },
    })
}

/// The event that carries search results.
pub const SEARCH_EVENT: &str = "search";

/// A search result as the window shows it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Found {
    pub group: &'static str,
    pub title: String,
    pub detail: String,
    pub place: String,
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
///
/// `socket` is the sender the one-window socket hands `show` requests to.
/// The socket is bound only once this window has taken the front-end lock:
/// a window refused because another front end is open must not answer for
/// the window that opens after it (see `single`).
pub fn spawn(start: Start, handle: AppHandle, cmds: Receiver<Cmd>, socket: Sender<Cmd>) {
    thread::Builder::new()
        .name("reeve-controller".into())
        .spawn(move || run(start, &handle, &cmds, socket))
        .expect("start the controller thread");
}

fn send(handle: &AppHandle, s: &state::State) {
    // A window that's gone can't be told anything; the loop ends on quit.
    let _ = handle.emit(STATE_EVENT, s);
}

fn run(start: Start, handle: &AppHandle, cmds: &Receiver<Cmd>, socket: Sender<Cmd>) {
    let home = start.as_ref().ok().map(|(_, h)| h.clone());
    let started = start.and_then(|(cfg, home)| App::start(cfg, home, "gui"));
    let (mut app, mut view, ui_rx) = match started {
        Ok(s) => s,
        Err(why) => return blocked(why, handle, cmds),
    };
    if let Some(home) = home {
        crate::single::listen(&home, socket, handle.clone());
    }
    let mut sampler = Sampler::new();
    view.sample(sampler.sample());
    let mut last_sample = Instant::now();
    let mut last: Option<state::State> = None;
    let mut hits: Vec<reeve_app::overlay::Hit> = Vec::new();
    let mut editing: Option<Editing> = None;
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
        settle_settings(&mut app, &mut view);
        // The TUI's `/help` (from search): the window's own sheet.
        if matches!(
            view.overlays.last(),
            Some(reeve_app::overlay::Overlay::Help)
        ) {
            view.overlays.pop();
            let _ = handle.emit(HELP_EVENT, ());
        }
        // Where the TUI hands a file to $EDITOR, the window opens its own.
        match edit_request(&app, &mut view) {
            Some(Ok((e, open))) => {
                editing = Some(e);
                let _ = handle.emit(EDIT_EVENT, open);
            }
            Some(Err(why)) => {
                let _ = handle.emit(NOTICE_EVENT, why);
            }
            None => {}
        }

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
            Ok(Cmd::Search(q)) => {
                let panel = reeve_app::overlay::EverythingPanel {
                    query: q,
                    items: app.everything(&view),
                    sel: 0,
                };
                hits = panel.matches().into_iter().take(14).collect();
                let found: Vec<Found> = hits
                    .iter()
                    .map(|h| Found {
                        group: h.group,
                        title: h.title.clone(),
                        detail: h.detail.clone(),
                        place: h.place.clone(),
                    })
                    .collect();
                let _ = handle.emit(SEARCH_EVENT, found);
            }
            Ok(Cmd::Pick(i)) => match hits.get(i).map(|h| h.action.clone()) {
                Some(a) if app.pw_reply.is_none() => app.perform(&mut view, a),
                Some(_) => {
                    let _ = handle.emit(NOTICE_EVENT, "Answer sudo's password question first.");
                }
                None => {}
            },
            Ok(Cmd::EditSave(text)) => {
                if let Some(r) = edit_save(&app, &mut view, &mut editing, text) {
                    let _ = handle.emit(EDIT_SAVED_EVENT, r);
                }
            }
            Ok(cmd) => match handle_cmd(&mut app, &mut view, cmd) {
                Ok(Some(said)) => {
                    let _ = handle.emit(NOTICE_EVENT, said);
                }
                Ok(None) => {}
                Err(why) => {
                    let _ = handle.emit(NOTICE_EVENT, why);
                }
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Do what the window asked. An error is said in the window.
/// Do what the window asked; `Some` is a line to show it.
fn handle_cmd(app: &mut App, view: &mut View, cmd: Cmd) -> Result<Option<String>, String> {
    match cmd {
        Cmd::Hello => {}
        Cmd::Open(id) => {
            // Opening a screen clears what's on top, and sudo's question
            // must be answered, not dropped.
            if app.pw_reply.is_some() {
                return Err("Answer sudo's password question first.".into());
            }
            if id == "settings" {
                open_settings(app, view, "connections");
                return Ok(None);
            }
            let screen = state::screen_for(&id).ok_or_else(|| format!("no such area: {id}"))?;
            app.go(view, screen);
        }
        Cmd::Send(text) => {
            // A command typed whole (`/observer`) does what it does in the
            // TUI, rather than going to the model as words.
            if let Some(c) = reeve_app::overlay::COMMANDS
                .iter()
                .find(|c| c.name == text.trim())
            {
                if app.pw_reply.is_some() {
                    return Err("Answer sudo's password question first.".into());
                }
                app.perform(view, Action::Command(c.name));
                return Ok(None);
            }
            app.send_message(view, text)?;
            app.go(view, reeve_app::view::Screen::Chat);
        }
        Cmd::Stop => app.stop(view),
        Cmd::NewSession => app.new_session(view),
        Cmd::Answer {
            id,
            decision: name,
            typed,
            reason,
        } => {
            let d = decision(&name, reason).ok_or_else(|| format!("no such answer: {name}"))?;
            app.answer_approval(view, id, d, &typed)?;
        }
        Cmd::Password(answer) => {
            if app.pw_reply.is_none() {
                return Err("sudo isn't asking for a password".into());
            }
            app.perform(view, Action::Password(answer));
        }
        Cmd::Act(v) => return act(app, view, &v),
        // Answered in the loop, which keeps the results.
        Cmd::Search(_) | Cmd::Pick(_) | Cmd::EditSave(_) => {}
    }
    Ok(None)
}

fn text(v: &serde_json::Value, key: &str) -> Result<String, String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(str::to_string)
        .ok_or_else(|| format!("missing {key}"))
}

/// The `reeve` binary: beside this one (a package installs both in
/// /usr/bin), else the first on PATH.
pub fn reeve_binary() -> Option<PathBuf> {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("reeve")))
        .filter(|f| f.is_file());
    beside.or_else(|| {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|d| d.join("reeve"))
            .find(|f| f.is_file())
    })
}

/// What a button in an area asks for, as the controller's action. Only
/// these can be asked for; anything else is refused.
pub fn action(v: &serde_json::Value) -> Result<Action, String> {
    use crate::area::{finding_status_named, layer_named};
    let what = text(v, "do")?;
    // Ids become file names: one plain name, nothing that could lead out
    // of its folder (`known` then checks the thing exists).
    let id = || {
        let id = text(v, "id")?;
        if reeve_core::names::is_component(&id) {
            Ok(id)
        } else {
            Err(format!("{id:?} isn't an id"))
        }
    };
    // Finding ids aren't file names (`disk-full:/home`): the store names
    // its files itself, and `known` checks the finding exists.
    let finding_id = || text(v, "id");
    let layer = || {
        let l = text(v, "layer")?;
        layer_named(&l).ok_or_else(|| format!("no such memory layer: {l}"))
    };
    let conn = || text(v, "connection");
    Ok(match what.as_str() {
        "undo" => Action::Undo(v.get("seq").and_then(|x| x.as_u64()).ok_or("missing seq")?),
        "verify_receipts" => Action::VerifyReceipts,
        "finding" => {
            let st = text(v, "status")?;
            Action::FindingStatus(
                finding_id()?,
                finding_status_named(&st).ok_or_else(|| format!("no such status: {st}"))?,
            )
        }
        "diagnose" => Action::Diagnose(finding_id()?),
        "use_fix" => Action::UseProposal(finding_id()?),
        "order_toggle" => Action::OrderToggle(
            id()?,
            v.get("on").and_then(|x| x.as_bool()).ok_or("missing on")?,
        ),
        "order_run" => Action::OrderRun(id()?),
        "order_delete" => Action::OrderDelete(id()?),
        "order_sudoers" => Action::OrderSudoers(id()?),
        "order_form" => Action::OrderForm(text(v, "id").ok()),
        "memory_accept" => Action::MemoryAccept(layer()?, id()?),
        "memory_retire" => Action::MemoryRetire(layer()?, id()?),
        "memory_delete" => Action::MemoryDelete(layer()?, id()?),
        "skill_delete" => Action::SkillDelete(id()?),
        // Opened in the window's own editor (see `edit_request`).
        "memory_edit" => Action::MemoryEdit(layer()?, id()?),
        "skill_edit" => Action::SkillEdit(id()?),
        "order_edit" => Action::OrderEdit(id()?),
        "survey" => Action::Survey,
        "reflect" => Action::Reflect,
        "system_report" => Action::SystemReport(
            v.get("days")
                .and_then(|x| x.as_u64())
                .and_then(|d| u32::try_from(d).ok())
                .filter(|d| (1..=90).contains(d))
                .ok_or("days must be 1 to 90")?,
        ),
        "export_spend" => Action::ExportSpend,
        "open_report" => Action::OpenReport,
        "use" => Action::Use(conn()?),
        "verify" => Action::Verify(conn()?),
        "save_key" => Action::SaveKey {
            connection: conn()?,
            secret: text(v, "secret")?,
            then_use: v.get("then_use").and_then(|x| x.as_bool()).unwrap_or(false),
        },
        "forget_key" => Action::ForgetKey(conn()?),
        "models" => Action::OpenModels(conn()?),
        "choose_model" => Action::ChooseModel {
            connection: conn()?,
            model: text(v, "model")?,
        },
        // reeved and the drafter (the TUI's `/observer`).
        "uninstall_daemon" => Action::UninstallDaemon,
        "drafter_model" => Action::DrafterModel(text(v, "connection").unwrap_or_default()),
        "choose_drafter_model" => Action::ChooseDrafterModel {
            connection: conn()?,
            model: text(v, "model")?,
        },
        "close" => Action::Close,
        other => return Err(format!("the window can't ask for {other}")),
    })
}

/// The drafter's settings from the page, checked as the TUI's panel would
/// keep them: a known connection, sane amounts, a real severity.
fn drafter(
    cfg: &Config,
    v: &serde_json::Value,
) -> Result<reeve_core::config::DrafterConfig, String> {
    let d: crate::area::Drafter =
        serde_json::from_value(v.get("drafter").cloned().ok_or("missing drafter")?)
            .map_err(|e| format!("bad drafter settings: {e}"))?;
    if !["info", "warning", "critical"].contains(&d.min_severity.as_str()) {
        return Err(format!("no such severity: {}", d.min_severity));
    }
    for (name, x) in [
        ("daily budget", d.daily_usd),
        ("per draft", d.per_draft_usd),
    ] {
        if !x.is_finite() || !(0.0..=1000.0).contains(&x) {
            return Err(format!("the {name} must be between $0 and $1000"));
        }
    }
    if d.max_drafts_per_day > 1000 {
        return Err("at most 1000 drafts a day".into());
    }
    if let Some(c) = &d.connection {
        if !cfg.connections.contains_key(c) {
            return Err(format!("there's no connection called {c}"));
        }
    }
    let was = &cfg.observer.drafter;
    // A new connection drops a model chosen for the old one, as in the TUI.
    let model = if d.connection == was.connection {
        d.model
    } else {
        None
    };
    let round = |x: f64| (x * 100.0).round() / 100.0;
    Ok(reeve_core::config::DrafterConfig {
        enabled: d.enabled,
        connection: d.connection,
        model,
        daily_usd: round(d.daily_usd),
        per_draft_usd: round(d.per_draft_usd),
        max_drafts_per_day: d.max_drafts_per_day,
        min_severity: d.min_severity,
    })
}

/// Privacy settings from the page; your own terms stay as config has them.
fn privacy(
    cfg: &Config,
    v: &serde_json::Value,
) -> Result<reeve_core::config::PrivacyConfig, String> {
    let level = |key: &str| {
        let l = text(v, key)?;
        if ["off", "standard", "strict"].contains(&l.as_str()) {
            Ok(l)
        } else {
            Err(format!("no such masking level: {l}"))
        }
    };
    let flag = |key: &str| {
        v.get(key)
            .and_then(|x| x.as_bool())
            .ok_or(format!("missing {key}"))
    };
    Ok(reeve_core::config::PrivacyConfig {
        level: level("level")?,
        background: level("background")?,
        no_training: flag("no_training")?,
        zdr: flag("zdr")?,
        terms: cfg.privacy.terms.clone(),
    })
}

/// The order, skill, note or finding a button names exists, so an id from
/// the page only ever reaches something Reeve already has.
fn known(app: &App, v: &serde_json::Value) -> Result<(), String> {
    let what = text(v, "do")?;
    // A model is chosen for a connection Reeve has (a stale page can name
    // one removed since); the drafter's empty name means the main one.
    if matches!(
        what.as_str(),
        "choose_model" | "choose_drafter_model" | "drafter_model"
    ) {
        let c = text(v, "connection").unwrap_or_default();
        let blank_ok = what == "drafter_model" && c.is_empty();
        if !blank_ok && !app.cfg.connections.contains_key(&c) {
            return Err(format!("there's no connection called {c} any more"));
        }
    }
    let Ok(id) = text(v, "id") else {
        return Ok(());
    };
    let finding = matches!(what.as_str(), "finding" | "diagnose" | "use_fix");
    if !finding && !reeve_core::names::is_component(&id) {
        return Err(format!("{id:?} isn't an id"));
    }
    let exists = match what.as_str() {
        "order_toggle" | "order_run" | "order_delete" | "order_edit" | "order_sudoers"
        | "order_form" => reeve_core::orders::Orders::new(&app.home)
            .path(&id)
            .is_file(),
        "skill_delete" | "skill_edit" => reeve_core::skills::Skills::new(&app.home)
            .path(&id)
            .is_file(),
        "memory_accept" | "memory_retire" | "memory_delete" | "memory_edit" => {
            let layer = text(v, "layer")?;
            let layer = crate::area::layer_named(&layer)
                .ok_or_else(|| format!("no such memory layer: {layer}"))?;
            app.memory.path(layer, &id).is_file()
        }
        "finding" | "diagnose" | "use_fix" => reeve_core::findings::FindingStore::new(&app.home)
            .get(&id)
            .is_some(),
        _ => true,
    };
    if exists {
        Ok(())
    } else {
        Err(format!("there's no {id} here any more"))
    }
}

/// A button in an area. Most map straight to the controller's actions;
/// a few need the window's own handling first.
fn act(app: &mut App, view: &mut View, v: &serde_json::Value) -> Result<Option<String>, String> {
    let what = text(v, "do")?;
    match what.as_str() {
        // The spend panel reloads for a range when its area reopens.
        "spend_range" => {
            let r = text(v, "range")?;
            let range =
                crate::area::range_named(&r).ok_or_else(|| format!("no such range: {r}"))?;
            if let Some(reeve_app::overlay::Overlay::Spend(p)) = view.overlays.first_mut() {
                p.range = range;
            }
            app.open_tile(view, reeve_app::view::Tile::Spend);
        }
        "yolo" => app.toggle_yolo(view),
        // What the update badge says (the TUI's `/update`).
        "update_note" => app.command(view, "/update"),
        "models_show_all" => {
            let on = v.get("on").and_then(|x| x.as_bool()).ok_or("missing on")?;
            if let Some(reeve_app::overlay::Overlay::Models(m)) = view
                .overlays
                .iter_mut()
                .rev()
                .find(|o| matches!(o, reeve_app::overlay::Overlay::Models(_)))
            {
                m.show_all = on;
                m.sel = 0;
            }
        }
        "save_drafter" => {
            let d = drafter(&app.cfg, v)?;
            app.perform(view, Action::SaveDrafter(d));
        }
        "save_privacy" => {
            let p = privacy(&app.cfg, v)?;
            app.perform(view, Action::SavePrivacy(p));
        }
        // reeved is `reeve daemon run`: a unit written for this binary
        // would open a window instead. Start it with `reeve`.
        "install_daemon" => {
            let reeve = reeve_binary().ok_or(
                "reeved comes with the reeve command, which isn't installed here: install the reeve package (or run install.sh), then start reeved",
            )?;
            let custom = std::env::var_os("REEVE_HOME").map(PathBuf::from);
            let said = reeve_observer::service::install(&reeve, custom.as_deref())?;
            app.poll_observer(view);
            return Ok(Some(said));
        }
        // The order form: its values from the window's controls, an example
        // to start from, and save, all on the shared form.
        "order_values" | "order_example" | "order_save" => {
            let Some(reeve_app::overlay::Overlay::OrderForm(f)) = view
                .overlays
                .iter_mut()
                .rev()
                .find(|o| matches!(o, reeve_app::overlay::Overlay::OrderForm(_)))
            else {
                return Err("the order form isn't open".into());
            };
            match what.as_str() {
                "order_values" => {
                    let values: crate::area::FormValues =
                        serde_json::from_value(v.get("values").cloned().ok_or("missing values")?)
                            .map_err(|e| format!("bad form values: {e}"))?;
                    f.set(values.into());
                }
                "order_example" => {
                    let i = v
                        .get("index")
                        .and_then(|x| x.as_u64())
                        .ok_or("missing index")?;
                    let i = usize::try_from(i).map_err(|_| "no such example")?;
                    if i > reeve_core::orders::EXAMPLES.len() {
                        return Err("no such example".into());
                    }
                    f.start_from(i);
                }
                _ => {
                    let a = f.save();
                    app.perform(view, a);
                }
            }
        }
        "add_connection" => {
            // The TUI's own form checks it, so both front ends accept and
            // refuse the same connections.
            let kind = text(v, "kind")?;
            let mut form = reeve_app::overlay::AddForm::new();
            form.kind = reeve_app::overlay::KINDS
                .iter()
                .position(|(k, _)| *k == kind)
                .ok_or_else(|| format!("no such kind: {kind}"))?;
            form.name = text(v, "name")?;
            form.base_url = text(v, "base_url").unwrap_or_default();
            if form.base_url.trim().is_empty() {
                form.base_url = reeve_app::overlay::template_url(&kind);
            }
            form.model = text(v, "model").unwrap_or_default();
            match form.submit() {
                a @ Action::AddConnection { .. } => app.perform(view, a),
                _ => {
                    return Err(form
                        .error
                        .unwrap_or_else(|| "that connection doesn't work".into()));
                }
            }
            // The TUI asks for the key next in a panel of its own; the
            // window has its own key field, so that panel goes.
            if matches!(
                view.overlays.last(),
                Some(reeve_app::overlay::Overlay::Key(_))
            ) {
                view.overlays.pop();
            }
        }
        _ => {
            known(app, v)?;
            let a = action(v)?;
            let in_settings = matches!(crate::area::of(view), Some(crate::area::Area::Settings(_)));
            let focus = view
                .overlays
                .iter()
                .rev()
                .find_map(crate::area::section)
                .unwrap_or("connections");
            let closes_picker = matches!(a, Action::Close | Action::ChooseModel { .. });
            // Done with the drafter's picker: the page stays on the observer.
            let drafter_picker = matches!(
                view.overlays.last(),
                Some(reeve_app::overlay::Overlay::Models(m)) if m.for_drafter
            );
            let back_to_observer = matches!(a, Action::ChooseDrafterModel { .. })
                || (matches!(a, Action::Close) && drafter_picker);
            app.perform(view, a);
            // The TUI's setup flow ends in the chat; in the window, a change
            // made in Settings stays in Settings (a chosen model closes the
            // picker, nothing more).
            if in_settings
                && app.pw_reply.is_none()
                && !matches!(crate::area::of(view), Some(crate::area::Area::Settings(_)))
            {
                open_settings(app, view, focus);
            }
            if closes_picker {
                view.overlays
                    .retain(|o| !matches!(o, reeve_app::overlay::Overlay::Models(_)));
            }
            if back_to_observer {
                if let Some(i) = view
                    .overlays
                    .iter()
                    .position(|o| matches!(o, reeve_app::overlay::Overlay::Observer(_)))
                {
                    let o = view.overlays.remove(i);
                    view.overlays.push(o);
                }
            }
        }
    }
    Ok(None)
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
    fn the_editor_keeps_its_draft_until_a_save_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let (app, mut view, _rx) =
            App::start(Config::default(), dir.path().to_path_buf(), "gui").unwrap();
        let orders = reeve_core::orders::Orders::new(dir.path());
        std::fs::create_dir_all(orders.dir()).unwrap();
        let path = orders.path("nightly");
        std::fs::write(&path, "opened").unwrap();
        view.edit_file = Some(path.clone());
        let (e, open) = edit_request(&app, &mut view).unwrap().unwrap();
        assert_eq!(open.text, "opened");
        let mut editing = Some(e);

        // Changed meanwhile: a conflict, the file untouched, still open.
        std::fs::write(&path, "theirs").unwrap();
        let r = edit_save(&app, &mut view, &mut editing, Some("mine".into())).unwrap();
        assert!(!r.ok && r.conflict, "{r:?}");
        let m = r.message.unwrap();
        assert!(m.contains("changed since you opened it"), "{m}");
        assert!(m.contains("Saving again writes over that change"), "{m}");
        assert_eq!(std::fs::read(&path).unwrap(), b"theirs");
        assert!(editing.is_some(), "the draft can still be saved");

        // A write that fails: not ok, not a conflict, still open.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let r = edit_save(&app, &mut view, &mut editing, Some("mine".into())).unwrap();
        assert!(!r.ok && !r.conflict, "{r:?}");
        assert!(editing.is_some());
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, "theirs").unwrap();

        // Saved over the version the conflict showed: closes.
        let r = edit_save(&app, &mut view, &mut editing, Some("mine".into())).unwrap();
        assert!(r.ok, "{r:?}");
        assert!(editing.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"mine");

        // A save with nothing open is refused, not dropped.
        let r = edit_save(&app, &mut view, &mut editing, Some("x".into())).unwrap();
        assert!(!r.ok && r.message.is_some());
        assert_eq!(std::fs::read(&path).unwrap(), b"mine");

        // Cancel closes, writing nothing.
        view.edit_file = Some(path.clone());
        let mut editing = Some(edit_request(&app, &mut view).unwrap().unwrap().0);
        assert_eq!(edit_save(&app, &mut view, &mut editing, None), None);
        assert!(editing.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"mine");
    }

    #[test]
    fn an_unreadable_file_isnt_opened_empty() {
        let dir = tempfile::tempdir().unwrap();
        let (app, mut view, _rx) =
            App::start(Config::default(), dir.path().to_path_buf(), "gui").unwrap();
        let orders = reeve_core::orders::Orders::new(dir.path());
        std::fs::create_dir_all(orders.path("odd")).unwrap();
        view.edit_file = Some(orders.path("odd"));
        assert!(matches!(edit_request(&app, &mut view), Some(Err(_))));
    }

    #[test]
    fn a_button_maps_to_its_action_and_nothing_else() {
        use serde_json::json;
        assert_eq!(
            action(&json!({"do": "undo", "seq": 12})),
            Ok(Action::Undo(12))
        );
        assert_eq!(
            action(&json!({"do": "finding", "id": "f1", "status": "dismissed"})),
            Ok(Action::FindingStatus(
                "f1".into(),
                reeve_core::findings::FindingStatus::Dismissed
            ))
        );
        assert_eq!(
            action(&json!({"do": "memory_retire", "layer": "runbooks", "id": "n1"})),
            Ok(Action::MemoryRetire(
                reeve_core::memory::Layer::Runbooks,
                "n1".into()
            ))
        );
        assert!(action(&json!({"do": "undo"})).is_err(), "no receipt named");
        assert!(action(&json!({"do": "finding", "id": "f1", "status": "gone"})).is_err());
        // A finding's id may hold a path: it names a finding, not a file.
        assert!(
            action(&json!({"do": "finding", "id": "disk-full:/home", "status": "dismissed"}))
                .is_ok()
        );
        assert!(action(&json!({"do": "system_report", "days": 0})).is_err());
        assert!(action(&json!({"do": "system_report", "days": 400})).is_err());
        // Stopping reeved, as the TUI's `/observer` can (the page asks first).
        assert_eq!(
            action(&json!({"do": "uninstall_daemon"})),
            Ok(Action::UninstallDaemon)
        );
        // The window can't reach actions it has no business with.
        assert!(action(&json!({"do": "save_settings_file"})).is_err());
        // Starting reeved goes through `reeve`, never this binary's path.
        assert!(action(&json!({"do": "install_daemon"})).is_err());
        assert!(action(&json!({"do": "memory_edit", "layer": "nowhere", "id": "x"})).is_err());
        assert!(action(&json!({})).is_err());
        // Ids are one plain file name, whatever the page sends.
        for bad in ["/home/me/.bashrc", "../../x", "..", ".hidden", "a/b", ""] {
            assert!(
                action(&json!({"do": "order_run", "id": bad})).is_err(),
                "{bad:?}"
            );
            assert!(
                action(&json!({"do": "skill_edit", "id": bad})).is_err(),
                "{bad:?}"
            );
            assert!(
                action(&json!({"do": "memory_delete", "layer": "facts", "id": bad})).is_err(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn drafter_and_privacy_settings_are_checked() {
        use serde_json::json;
        let mut cfg = Config::default();
        cfg.privacy.terms = vec!["acme".into()];
        let names: Vec<String> = cfg.connections.keys().cloned().collect();
        let known = names.first().cloned().expect("a default connection");
        let d = |patch: serde_json::Value| {
            let mut base = json!({
                "enabled": true, "connection": null, "model": null, "daily_usd": 0.25,
                "per_draft_usd": 0.05, "max_drafts_per_day": 10, "min_severity": "warning"
            });
            for (k, v) in patch.as_object().unwrap() {
                base[k] = v.clone();
            }
            drafter(&cfg, &json!({ "drafter": base }))
        };
        let ok = d(json!({ "daily_usd": 0.333 })).unwrap();
        assert!(
            ok.enabled && (ok.daily_usd - 0.33).abs() < 1e-9,
            "cents, as the TUI steps"
        );
        assert!(d(json!({ "min_severity": "loud" })).is_err());
        assert!(d(json!({ "daily_usd": -1.0 })).is_err());
        assert!(d(json!({ "per_draft_usd": 5000.0 })).is_err());
        assert!(d(json!({ "connection": "nowhere" })).is_err());
        // A new connection drops a model chosen for the old one.
        let moved = d(json!({ "connection": known, "model": "x/y" })).unwrap();
        assert_eq!(moved.model, None);
        let p = privacy(
            &cfg,
            &json!({ "level": "strict", "background": "off", "no_training": false, "zdr": true }),
        )
        .unwrap();
        assert_eq!(
            (
                p.level.as_str(),
                p.background.as_str(),
                p.no_training,
                p.zdr
            ),
            ("strict", "off", false, true)
        );
        assert_eq!(
            p.terms,
            vec!["acme".to_string()],
            "your own words stay as config has them"
        );
        assert!(
            privacy(
                &cfg,
                &json!({ "level": "max", "background": "off", "no_training": true, "zdr": true })
            )
            .is_err()
        );
        assert!(privacy(&cfg, &json!({ "level": "off", "background": "off" })).is_err());
    }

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
