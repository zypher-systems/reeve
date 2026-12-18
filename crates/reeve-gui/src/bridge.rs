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
#[derive(Debug, Clone)]
pub enum Cmd {
    /// The page loaded (or reloaded): send the state even if unchanged.
    Hello,
    /// Open a sidebar item by id (`chat`, `board`, `needs`, …).
    Open(String),
    /// Send a message to Reeve. `reply` hears whether it was taken: the
    /// composer clears its box only then (see [`ask_send`]). `composer`: the
    /// text came from the composer, which keeps it on a refusal, so a busy
    /// refusal there says to send again when done. Anything else (an area's
    /// "Ask Reeve") has no box to send again from, and gets no such hint.
    Send {
        text: String,
        composer: bool,
        reply: Option<Reply>,
    },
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
    /// Search everything (the TUI's ⌃K) for this. `round` numbers the
    /// window's queries, newest highest; the results carry it back.
    Search { query: String, round: u64 },
    /// Go to the search result at this index of result set `round`.
    Pick { index: usize, round: u64 },
    /// Save the file open in the window's editor (`None`: close it).
    EditSave(Option<String>),
    /// "Load earlier": send the window [`state::CHAT_ENTRIES`] more of the
    /// session's chat.
    ChatEarlier,
    /// "Show all": the whole output of the tool call at chat entry `n`,
    /// which must be call `call` (see [`state::full_result`]).
    FullResult {
        n: usize,
        call: String,
        reply: Sender<Result<String, String>>,
    },
}

/// Ask the controller for a tool call's whole output and wait for it. No
/// answer (the controller is gone) is an error, said in the window.
pub fn ask_full_result(cmds: &Sender<Cmd>, n: usize, call: String) -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let gone = || "Reeve isn't running in this window.".to_string();
    cmds.send(Cmd::FullResult { n, call, reply: tx })
        .map_err(|_| gone())?;
    rx.recv().unwrap_or_else(|_| Err(gone()))
}

/// Where the answer to the window's send goes.
#[derive(Debug, Clone)]
pub struct Reply(pub Sender<Result<(), Refused>>);

/// Why a message wasn't taken. The window keeps the text in its box.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Refused {
    pub message: String,
    /// Refused because a turn is running: the composer says to send it
    /// again when Reeve is done (the state's `busy_hinted`), as the TUI does.
    pub busy: bool,
}

impl Refused {
    fn because(message: impl Into<String>) -> Self {
        Refused {
            message: message.into(),
            busy: false,
        }
    }
}

/// Hand `text` to the controller and wait for its answer. No answer (the
/// controller is gone, or dropped the request) is a refusal, never a send,
/// so the window never clears text that went nowhere.
pub fn ask_send(cmds: &Sender<Cmd>, text: String, composer: bool) -> Result<(), Refused> {
    let (tx, rx) = std::sync::mpsc::channel();
    let gone = || Refused::because("Reeve isn't running in this window. Nothing was sent.");
    cmds.send(Cmd::Send {
        text,
        composer,
        reply: Some(Reply(tx)),
    })
    .map_err(|_| gone())?;
    rx.recv().unwrap_or_else(|_| Err(gone()))
}

/// Send what the window's composer sent: a command typed whole, or a
/// message for Reeve. Refused, the text stays in the window's box.
fn send_text(app: &mut App, view: &mut View, text: String, composer: bool) -> Result<(), Refused> {
    // A command typed whole (`/observer`) does what it does in the TUI,
    // rather than going to the model as words.
    if let Some(c) = reeve_app::overlay::COMMANDS
        .iter()
        .find(|c| c.name == text.trim())
    {
        if app.pw_reply.is_some() {
            return Err(Refused::because("Answer sudo's password question first."));
        }
        app.perform(view, Action::Command(c.name));
        return Ok(());
    }
    app.send_message(view, text).map_err(|message| {
        // Refused mid-turn: only the composer's text waits to be sent
        // again, so only it says so.
        if view.busy && composer {
            view.busy_hinted = true;
        }
        Refused {
            message,
            busy: view.busy,
        }
    })?;
    app.go(view, reeve_app::view::Screen::Chat);
    Ok(())
}

/// The event that opens the window's editor.
pub const EDIT_EVENT: &str = "edit";
/// The event that opens the keyboard-shortcuts sheet (the TUI's `/help`).
pub const HELP_EVENT: &str = "help";

/// Open the Settings page: connections, reeved and the drafter, and
/// privacy, each the panel the TUI shows for it. `focus` is the section
/// to bring into view.
pub fn open_settings(app: &mut App, view: &mut View, focus: &str) {
    use reeve_app::settings::Section;
    app.clear_overlays(view);
    // The panel pushed last is the one in focus (see `area::section`).
    // The form (the TUI's `/settings`) goes first, under the rest, unless
    // the section asked for is one only it has.
    let own = Section::named(focus).filter(|s| {
        !matches!(
            s,
            Section::Connections | Section::Observer | Section::Privacy
        )
    });
    if own.is_none() {
        app.open_settings(view);
    }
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
    if let Some(s) = own {
        app.open_settings(view);
        if let Some(reeve_app::overlay::Overlay::Settings(p)) = view.overlays.last_mut() {
            p.show(s);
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
    // The page shows what's saved now, not what was loaded when it opened.
    app.reload_settings(view);
    let has = |view: &View, f: fn(&Overlay) -> bool| view.overlays.iter().any(f);
    let missing: Vec<&str> = [
        (
            "connections",
            has(view, |o| matches!(o, Overlay::Providers(_))),
        ),
        ("observer", has(view, |o| matches!(o, Overlay::Observer(_)))),
        ("privacy", has(view, |o| matches!(o, Overlay::Privacy(_)))),
        ("form", has(view, |o| matches!(o, Overlay::Settings(_)))),
    ]
    .into_iter()
    .filter(|(_, there)| !there)
    .map(|(name, _)| name)
    .collect();
    for part in missing {
        match part {
            "observer" => app.open_observer(view),
            "privacy" => app.open_privacy(view),
            "form" => app.open_settings(view),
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
/// The event that names the item a search pick opened, for the window to
/// select and scroll to (the TUI draws the panel's own selection).
pub const REVEAL_EVENT: &str = "reveal";

/// One query's results, as the window gets them.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Results {
    /// The query's number, from the window.
    pub round: u64,
    pub hits: Vec<Found>,
}

/// The search results the window was last sent, by query number. A pick
/// names the set it was made from, so a pick made from rows on screen
/// never lands on a newer set's row at the same place (the newer query's
/// "ask", say), and each set is picked from at most once.
#[derive(Debug, Default)]
pub struct Searches {
    /// The newest query answered, and what it found. `None` once picked.
    last: Option<(u64, Vec<reeve_app::overlay::Hit>)>,
    /// The newest query answered (or picked), so an older one arriving late
    /// is dropped rather than answered over it.
    newest: Option<u64>,
}

impl Searches {
    /// Keep `hits` as query `round`'s results, and say what to send. `None`
    /// for a query older than one already answered: it's dropped.
    pub fn answer(&mut self, round: u64, hits: Vec<reeve_app::overlay::Hit>) -> Option<Results> {
        if self.newest.is_some_and(|n| round <= n) {
            return None;
        }
        self.newest = Some(round);
        let found = hits
            .iter()
            .map(|h| Found {
                group: h.group,
                title: h.title.clone(),
                detail: h.detail.clone(),
                place: h.place.clone(),
            })
            .collect();
        self.last = Some((round, hits));
        Some(Results { round, hits: found })
    }

    /// The action of row `index` in result set `round`, taken once. `None`
    /// when that set isn't the newest sent, was already picked from, or has
    /// no such row.
    pub fn pick(&mut self, round: u64, index: usize) -> Option<Action> {
        match self.last.take() {
            Some((g, hits)) if g == round => hits.into_iter().nth(index).map(|h| h.action),
            other => {
                self.last = other;
                None
            }
        }
    }
}

/// A search result as the window shows it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Found {
    pub group: &'static str,
    pub title: String,
    pub detail: String,
    pub place: String,
}

/// Carry out row `index` of search result set `round`, and note what it
/// opened for the window to select. Refused while sudo is asking, and for a
/// set that's been replaced or already picked from.
pub fn pick(
    app: &mut App,
    view: &mut View,
    searches: &mut Searches,
    reveal: &mut Option<crate::area::Reveal>,
    round: u64,
    index: usize,
) -> Result<(), &'static str> {
    let Some(a) = searches.pick(round, index) else {
        return Err("Those results were out of date. Search again.");
    };
    if app.pw_reply.is_some() {
        return Err("Answer sudo's password question first.");
    }
    app.perform(view, a.clone());
    *reveal = crate::area::reveal(&a, view);
    Ok(())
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
pub fn spawn(
    start: Start,
    handle: AppHandle,
    cmds: Receiver<Cmd>,
    socket: Sender<Cmd>,
    remember: reeve_app::remember::Remembered,
) {
    thread::Builder::new()
        .name("reeve-controller".into())
        .spawn(move || run(start, &handle, &cmds, socket, remember))
        .expect("start the controller thread");
}

fn send(handle: &AppHandle, s: &state::State) {
    // A window that's gone can't be told anything; the loop ends on quit.
    let _ = handle.emit(STATE_EVENT, s);
}

fn run(
    start: Start,
    handle: &AppHandle,
    cmds: &Receiver<Cmd>,
    socket: Sender<Cmd>,
    remember: reeve_app::remember::Remembered,
) {
    let home = start.as_ref().ok().map(|(_, h)| h.clone());
    let started = start.and_then(|(cfg, home)| App::start(cfg, home, "gui"));
    let (mut app, mut view, ui_rx) = match started {
        Ok(s) => s,
        Err(why) => return blocked(why, handle, cmds),
    };
    // The window's saves and the controller's are one set, flushed at exit.
    app.remember = remember;
    if let Some(home) = home {
        crate::single::listen(&home, socket, handle.clone());
    }
    let mut sampler = Sampler::new();
    view.sample(sampler.sample());
    let mut last_sample = Instant::now();
    let mut last: Option<state::State> = None;
    // The pager page the window has the rows of.
    let mut sent_page: Option<u64> = None;
    let mut searches = Searches::default();
    // What the last pick opened, sent after the state that shows it.
    let mut reveal: Option<crate::area::Reveal> = None;
    let mut editing: Option<Editing> = None;
    // Where the chat the window is sent starts: the tail, then anchored
    // further back with each "Load earlier" (so what was loaded stays as
    // new entries come), back to the tail with a reloaded page or a new
    // session.
    let mut chat_from = state::ChatFrom::Tail;
    let mut session = view.session_id.clone();
    loop {
        while let Ok(msg) = ui_rx.try_recv() {
            app.receive(&mut view, msg);
        }
        if last_sample.elapsed() >= Duration::from_secs(1) {
            view.sample(sampler.sample());
            last_sample = Instant::now();
            app.poll_observer(&mut view);
            app.refresh_board(&mut view);
            // omarchy-theme-set, or an edited theme file.
            app.refresh_appearance(&mut view);
        }
        settle_settings(&mut app, &mut view);
        // The TUI's `/help` (from search): the window's own sheet.
        if matches!(
            view.overlays.last(),
            Some(reeve_app::overlay::Overlay::Help(_))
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

        if view.session_id != session {
            session = view.session_id.clone();
            chat_from = state::ChatFrom::Tail;
        }
        let mut now = state::of_chat(&view, chat_from);
        if last.as_ref() != Some(&now) {
            // The pager's rows go only with a page the window hasn't had.
            let page = now.pager.as_ref().map(|p| p.page);
            if page.is_some() && page != sent_page {
                state::with_rows(&mut now, &view);
            }
            send(handle, &now);
            sent_page = page;
            if let Some(p) = now.pager.as_mut() {
                p.rows = None;
            }
            last = Some(now);
        }
        if let Some(r) = reveal.take() {
            let _ = handle.emit(REVEAL_EVENT, r);
        }
        if view.quit {
            handle.exit(0);
            return;
        }
        // Wait for the window, but not past the next message or sample.
        match cmds.recv_timeout(Duration::from_millis(50)) {
            Ok(Cmd::Hello) => {
                last = None;
                sent_page = None;
                chat_from = state::ChatFrom::Tail;
                // A reloaded page numbers its queries from the start again.
                searches = Searches::default();
                reveal = None;
            }
            Ok(Cmd::Search { query, round }) => {
                let panel = reeve_app::overlay::EverythingPanel {
                    query,
                    items: app.everything(&view),
                    sel: 0,
                };
                let hits = panel.matches().into_iter().take(14).collect();
                if let Some(r) = searches.answer(round, hits) {
                    let _ = handle.emit(SEARCH_EVENT, r);
                }
            }
            Ok(Cmd::Pick { index, round }) => {
                if let Err(why) = pick(
                    &mut app,
                    &mut view,
                    &mut searches,
                    &mut reveal,
                    round,
                    index,
                ) {
                    let _ = handle.emit(NOTICE_EVENT, why);
                }
            }
            Ok(Cmd::ChatEarlier) => {
                chat_from = chat_from.earlier(view.entries.len());
            }
            Ok(Cmd::FullResult { n, call, reply }) => {
                let _ = reply.send(state::full_result(&view, n, &call));
            }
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
        Cmd::Send {
            text,
            composer,
            reply,
        } => {
            let sent = send_text(app, view, text, composer);
            match reply {
                // The window hears the answer, and keeps or clears its box.
                Some(Reply(tx)) => {
                    let _ = tx.send(sent);
                }
                None => sent.map_err(|r| r.message)?,
            }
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
        Cmd::Search { .. }
        | Cmd::Pick { .. }
        | Cmd::EditSave(_)
        | Cmd::ChatEarlier
        | Cmd::FullResult { .. } => {}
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
        reeve_core::names::check(&id)?;
        Ok::<_, String>(id)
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
        // Settings' form: the TUI's `/settings`, checked by the same
        // function (`reeve_app::settings::validate`) in the controller.
        "set" => Action::SetSetting {
            key: text(v, "key")?,
            value: text(v, "value")?,
            confirmed: v.get("confirmed").and_then(|x| x.as_bool()) == Some(true),
        },
        "remove_connection" => Action::RemoveConnection {
            name: conn()?,
            confirmed: v.get("confirmed").and_then(|x| x.as_bool()) == Some(true),
        },
        "settings_cancel" => Action::SettingsCancel,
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
    if !finding {
        reeve_core::names::check(&id)?;
    }
    let exists = match what.as_str() {
        "order_toggle" | "order_run" | "order_delete" | "order_edit" | "order_sudoers"
        | "order_form" => reeve_core::orders::Orders::new(&app.home)
            .path(&id)
            .is_ok_and(|p| p.is_file()),
        "skill_delete" | "skill_edit" => reeve_core::skills::Skills::new(&app.home)
            .path(&id)
            .is_ok_and(|p| p.is_file()),
        "memory_accept" | "memory_retire" | "memory_delete" | "memory_edit" => {
            let layer = text(v, "layer")?;
            let layer = crate::area::layer_named(&layer)
                .ok_or_else(|| format!("no such memory layer: {layer}"))?;
            app.memory.path(layer, &id).is_ok_and(|p| p.is_file())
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

/// The pager's buttons (the TUI's `v`, ⌃O and the pager's keys). The
/// window pages a whole [`reeve_app::pager::CHUNK`] at a time. Nothing
/// here answers an approval.
fn pager_act(
    app: &mut App,
    view: &mut View,
    what: &str,
    v: &serde_json::Value,
) -> Result<(), String> {
    use reeve_app::pager::{About, CHUNK, Step};
    if what == "pager_open" {
        let on = match (v.get("approval").and_then(|x| x.as_u64()), text(v, "tool")) {
            (Some(id), _) => About::Approval(id),
            (None, Ok(id)) => About::Tool(id),
            (None, Err(_)) => return Err("missing approval or tool".into()),
        };
        app.open_pager(view, Some(on))?;
        if let Some(p) = view.pager.as_mut() {
            p.shown.set(CHUNK);
        }
        return Ok(());
    }
    let p = view
        .pager
        .as_mut()
        .ok_or("the full view was already closed")?;
    match what {
        "pager_close" => app.pager_step(view, Step::Close),
        "pager_go" => p.go(v.get("top").and_then(|x| x.as_u64()).ok_or("missing top")? as usize),
        "pager_end" => p.end(),
        "pager_find" => {
            let query = text(v, "query").unwrap_or_default();
            let back = v.get("back").and_then(|x| x.as_bool()).unwrap_or(false);
            // A new search starts from the rows shown; the same one moves on.
            if query != p.query {
                p.hit = None;
            }
            p.find(&query, back);
        }
        "pager_step" => {
            let step = match text(v, "to")?.as_str() {
                "older" => Step::Older,
                "newer" => Step::Newer,
                other => return Err(format!("no such step: {other}")),
            };
            app.pager_step(view, step);
            if let Some(p) = view.pager.as_mut() {
                p.shown.set(CHUNK);
            }
        }
        other => return Err(format!("no such pager action: {other}")),
    }
    Ok(())
}

/// The order form a page names: `null` for a new order, else the id of
/// the order it changes.
fn form_named(v: &serde_json::Value) -> Result<Option<String>, String> {
    match v.get("editing") {
        Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(id)) => Ok(Some(id.clone())),
        _ => Err("missing editing".into()),
    }
}

/// A button in an area. Most map straight to the controller's actions;
/// a few need the window's own handling first.
fn act(app: &mut App, view: &mut View, v: &serde_json::Value) -> Result<Option<String>, String> {
    let what = text(v, "do")?;
    if what.starts_with("pager_") {
        return pager_act(app, view, &what, v).map(|()| None);
    }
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
        // A filter picked on Activity or Findings, and a pane's list width
        // after a drag: remembered for the next start (the terminal opens
        // its lists on the same filters).
        "remember_filter" => app
            .remember
            .set_filter(&text(v, "screen")?, &text(v, "filter")?)?,
        "remember_pane" => {
            let width = v
                .get("width")
                .and_then(|x| x.as_u64())
                .and_then(|w| u32::try_from(w).ok())
                .ok_or("missing width")?;
            app.remember.set_pane(&text(v, "page")?, width)?;
        }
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
        // Appearance: the theme passes the same check as the TUI's picker.
        "theme" => {
            let id = reeve_app::ui::validate_theme(&text(v, "name")?, &app.home)?;
            app.perform(view, Action::SetTheme(id));
        }
        "animate" | "mouse" => {
            let on = v.get("on").and_then(|x| x.as_bool()).ok_or("missing on")?;
            app.perform(
                view,
                if what == "animate" {
                    Action::SetAnimate(on)
                } else {
                    Action::SetMouse(on)
                },
            );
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
        // The order form's values from the window's controls: what changed
        // since the page was drawn (`base`), for the form it was drawn from
        // (`editing`). Typing sent after the form was put aside (another
        // area, a question from Reeve) goes to its draft.
        "order_values" => {
            let editing = form_named(v)?;
            let values: crate::area::FormValues =
                serde_json::from_value(v.get("values").cloned().ok_or("missing values")?)
                    .map_err(|e| format!("bad form values: {e}"))?;
            let base: crate::area::FormValues =
                serde_json::from_value(v.get("base").cloned().ok_or("missing base")?)
                    .map_err(|e| format!("bad form values: {e}"))?;
            let open = view.overlays.iter_mut().rev().find_map(|o| match o {
                reeve_app::overlay::Overlay::OrderForm(f) if f.editing == editing => Some(f),
                _ => None,
            });
            let Some(f) = open.or_else(|| app.order_drafts.get_mut(&editing)) else {
                return Err("the order form isn't open".into());
            };
            f.merge(&base.into(), values.into());
        }
        // An example to start from, and save, on the open form.
        "order_example" | "order_save" => {
            let Some(reeve_app::overlay::Overlay::OrderForm(f)) = view
                .overlays
                .iter_mut()
                .rev()
                .find(|o| matches!(o, reeve_app::overlay::Overlay::OrderForm(_)))
            else {
                return Err("the order form isn't open".into());
            };
            match what.as_str() {
                "order_example" => {
                    let i = v
                        .get("index")
                        .and_then(|x| x.as_u64())
                        .ok_or("missing index")?;
                    let i = usize::try_from(i).map_err(|_| "no such example")?;
                    if i > reeve_core::orders::EXAMPLES.len() {
                        return Err("no such example".into());
                    }
                    if f.editing.is_some() {
                        return Err("an order being changed doesn't start from an example".into());
                    }
                    // Over what was written by hand only when the page asked
                    // first, as the TUI's second press does.
                    let replace = v.get("replace").and_then(|x| x.as_bool()) == Some(true);
                    if f.typed && !replace {
                        return Err(
                            "that replaces what you've written here: choose it again to switch"
                                .into(),
                        );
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
        match cmd {
            Cmd::Hello => send(handle, &s),
            Cmd::Send {
                reply: Some(Reply(tx)),
                ..
            } => {
                let why = s.blocked.clone().unwrap_or_default();
                let _ = tx.send(Err(Refused::because(why)));
            }
            _ => {}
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
        let path = orders.path("nightly").unwrap();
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
        std::fs::create_dir_all(orders.path("odd").unwrap()).unwrap();
        view.edit_file = Some(orders.path("odd").unwrap());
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
        assert_eq!(
            action(&json!({"do": "set", "key": "spend.daily_usd", "value": "3"})),
            Ok(Action::SetSetting {
                key: "spend.daily_usd".into(),
                value: "3".into(),
                confirmed: false
            })
        );
        assert!(action(&json!({"do": "set", "key": "spend.daily_usd"})).is_err());
        assert_eq!(
            action(&json!({"do": "remove_connection", "connection": "x"})),
            Ok(Action::RemoveConnection {
                name: "x".into(),
                confirmed: false
            })
        );
        // Starting reeved goes through `reeve`, never this binary's path.
        assert!(action(&json!({"do": "install_daemon"})).is_err());
        assert!(action(&json!({"do": "memory_edit", "layer": "nowhere", "id": "x"})).is_err());
        assert!(action(&json!({})).is_err());
        // Ids are one plain file name, whatever the page sends.
        for bad in [
            "/home/me/.bashrc",
            "../../x",
            "..",
            ".hidden",
            "a/b",
            "a\\b",
            "",
        ] {
            // Refused, saying why: never mapped onto another id's file.
            let e = action(&json!({"do": "order_run", "id": bad})).unwrap_err();
            assert!(e.contains("can't be an id"), "{bad:?}: {e}");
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

    /// "See all 2,000 rows" pages the whole diff to its end, and nothing
    /// the pager does answers the card under it.
    #[test]
    fn the_windows_pager_reads_a_two_thousand_row_diff_and_never_answers() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        let (tx, mut rx) = tokio::sync::oneshot::channel();
        app.reply = Some(tx);
        let new: String = (0..2000).map(|i| format!("row {i}\n")).collect();
        view.approval = Some(reeve_app::view::Pending {
            req: reeve_core::agent::ApprovalRequest {
                tool: "fs_write".into(),
                summary: "rewrite ~/big.txt".into(),
                tier: reeve_core::policy::Tier::T1,
                reasons: vec![],
                sudo: false,
                why: None,
                preview: Some(reeve_core::diff::diff_kept(
                    "",
                    &new,
                    400,
                    Some(&dir.path().join("s")),
                )),
                undoable: true,
                can_allow_session: false,
                session_scope: None,
                can_allow_turn: true,
                command: None,
                paths: vec![],
                txn: None,
                details: vec![],
            },
            typed: String::new(),
            reason: None,
            id: 5,
        });
        let s = crate::state::of(&view);
        let a = s.approval.as_ref().unwrap();
        assert_eq!(a.see_all.as_deref(), Some("See all 2,000 rows"));
        assert_eq!(a.rows_note.as_deref(), Some("400 of 2,000 rows"));
        assert!(
            act(
                &mut app,
                &mut view,
                &json!({"do": "pager_open", "approval": 4})
            )
            .is_err(),
            "not the card that's up"
        );
        act(
            &mut app,
            &mut view,
            &json!({"do": "pager_open", "approval": 5}),
        )
        .unwrap();
        let p = crate::state::of(&view).pager.unwrap();
        assert_eq!((p.total, p.top, p.rows.unwrap().len()), (2000, 0, 500));
        assert_eq!(p.about, "approval");
        // The loop's picture leaves the rows out (they're sent with a new
        // page only), and says when the page moved.
        let bare = crate::state::of_chat(&view, crate::state::ChatFrom::Tail);
        assert!(bare.pager.as_ref().unwrap().rows.is_none());
        assert_eq!(
            bare,
            crate::state::of_chat(&view, crate::state::ChatFrom::Tail),
            "nothing moved: nothing to send"
        );
        act(&mut app, &mut view, &json!({"do": "pager_go", "top": 500})).unwrap();
        assert_ne!(
            bare.pager.unwrap().page,
            crate::state::of_chat(&view, crate::state::ChatFrom::Tail)
                .pager
                .unwrap()
                .page,
            "a new page is sent"
        );
        assert_eq!(
            crate::state::of(&view).pager.unwrap().rows.unwrap()[0].text,
            "row 500"
        );
        act(&mut app, &mut view, &json!({"do": "pager_end"})).unwrap();
        let p = crate::state::of(&view).pager.unwrap();
        assert_eq!(
            p.rows.unwrap().last().unwrap().text,
            "row 1999",
            "read to its end"
        );
        assert_eq!(p.position, "rows 1,501–2,000 of 2,000");
        act(
            &mut app,
            &mut view,
            &json!({"do": "pager_find", "query": "ROW 42", "back": false}),
        )
        .unwrap();
        let p = crate::state::of(&view).pager.unwrap();
        assert_eq!(p.hit, Some(42));
        assert!(
            p.rows.unwrap().iter().any(|r| r.at == 42),
            "the hit is sent"
        );
        act(
            &mut app,
            &mut view,
            &json!({"do": "pager_find", "query": "ROW 42", "back": false}),
        )
        .unwrap();
        assert_eq!(
            view.pager.as_ref().unwrap().hit,
            Some(420),
            "on to the next"
        );
        act(&mut app, &mut view, &json!({"do": "pager_close"})).unwrap();
        assert!(view.pager.is_none());
        assert_eq!(
            view.approval.as_ref().map(|p| p.id),
            Some(5),
            "the same card"
        );
        assert!(rx.try_recv().is_err(), "nothing was answered");
        assert!(act(&mut app, &mut view, &json!({"do": "pager_end"})).is_err());
    }

    /// The page's filter picks and pane drags are checked by the shared
    /// rules and remembered where the terminal reads them too.
    #[test]
    fn the_page_remembers_filters_and_pane_widths() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        act(
            &mut app,
            &mut view,
            &json!({"do": "remember_filter", "screen": "findings", "filter": "resolved"}),
        )
        .unwrap();
        act(
            &mut app,
            &mut view,
            &json!({"do": "remember_pane", "page": "activity", "width": 512}),
        )
        .unwrap();
        for bad in [
            json!({"do": "remember_filter", "screen": "findings", "filter": "failed"}),
            json!({"do": "remember_filter", "screen": "chat", "filter": "all"}),
            json!({"do": "remember_pane", "page": "activity", "width": 5}),
            json!({"do": "remember_pane", "page": "activity", "width": -5}),
            json!({"do": "remember_pane", "page": "../x", "width": 400}),
        ] {
            assert!(act(&mut app, &mut view, &bad).is_err(), "{bad}");
        }
        app.remember.flush();
        let s = reeve_core::settings::Settings::load(dir.path()).unwrap();
        assert_eq!(
            s.ui.filters.get("findings").map(String::as_str),
            Some("resolved")
        );
        assert_eq!(s.ui.window.unwrap().panes.get("activity"), Some(&512));
        // The next start, in the terminal: Findings opens on that filter.
        let next = reeve_app::remember::Remembered::open(dir.path());
        assert_eq!(next.filter("findings"), Some(4));
    }

    /// A controller with no worker behind it, as the TUI's tests have.
    fn test_app(home: &std::path::Path) -> (App, View) {
        let (work, _) = tokio::sync::mpsc::unbounded_channel();
        let app = App {
            cfg: Config::default(),
            home: home.to_path_buf(),
            work,
            cancel: Default::default(),
            turn: 0,
            resets_pending: 0,
            carried: Vec::new(),
            catalog: Default::default(),
            yolo: Default::default(),
            reply: None,
            session: "test".into(),
            pw_reply: None,
            last_action: String::new(),
            memory: reeve_core::memory::Memory::new(home),
            started: chrono::Utc::now(),
            announced: Default::default(),
            board_at: None,
            report_at: None,
            order_drafts: Default::default(),
            front_lock: reeve_app::frontlock::take(home, "gui").unwrap(),
            settings_stamp: None,
            remember: reeve_app::remember::Remembered::open(home),
            front: "gui".into(),
            user_home: None,
        };
        (app, View::new(reeve_observer::HostInfo::default()))
    }

    #[test]
    fn appearance_from_the_page_is_checked_saved_and_drawn() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        open_settings(&mut app, &mut view, "appearance");
        let settings = |view: &View| match crate::area::of(view) {
            Some(crate::area::Area::Settings(s)) => s,
            _ => panic!("settings isn't showing"),
        };
        assert_eq!(settings(&view).focus, "appearance");
        let ids: Vec<String> = settings(&view)
            .appearance
            .choices
            .iter()
            .map(|c| c.id.clone())
            .collect();
        let shared: Vec<&str> = reeve_app::ui::THEMES.iter().map(|t| t.id).collect();
        assert_eq!(ids, shared, "the TUI's list");

        let e = act(
            &mut app,
            &mut view,
            &serde_json::json!({"do": "theme", "name": "neon"}),
        )
        .unwrap_err();
        assert!(e.contains("neon"), "{e}");
        assert!(!reeve_core::settings::Settings::path(dir.path()).exists());

        act(
            &mut app,
            &mut view,
            &serde_json::json!({"do": "theme", "name": "light"}),
        )
        .unwrap();
        let s = crate::state::of(&view);
        assert_eq!((s.ui.theme.as_str(), s.ui.animate), ("light", true));
        assert_eq!(settings(&view).appearance.theme, "light");
        act(
            &mut app,
            &mut view,
            &serde_json::json!({"do": "animate", "on": false}),
        )
        .unwrap();
        act(
            &mut app,
            &mut view,
            &serde_json::json!({"do": "mouse", "on": false}),
        )
        .unwrap();
        assert!(!crate::state::of(&view).ui.animate);
        let a = settings(&view).appearance;
        assert!(!a.animate && !a.mouse);
        let saved = reeve_core::settings::Settings::load(dir.path()).unwrap().ui;
        assert_eq!(
            (saved.theme.as_deref(), saved.animate, saved.mouse),
            (Some("light"), Some(false), Some(false))
        );

        // A custom theme reaches the page as its colors.
        std::fs::create_dir_all(dir.path().join("themes")).unwrap();
        std::fs::write(
            dir.path().join("themes/dusk.toml"),
            "background = \"#101820\"\nforeground = \"#f0f0f0\"\naccent = \"#ff8800\"\n",
        )
        .unwrap();
        act(
            &mut app,
            &mut view,
            &serde_json::json!({"do": "theme", "name": "custom:dusk"}),
        )
        .unwrap();
        let s = crate::state::of(&view);
        assert_eq!(s.ui.theme, "palette");
        let p = s.ui.palette.unwrap();
        assert_eq!(p.get("accent").map(String::as_str), Some("#ff8800"));

        // A name the page doesn't know (written by hand) shows as auto, and
        // says so.
        app.cfg.ui.theme = "neon".into();
        app.refresh_appearance(&mut view);
        assert_eq!(crate::state::of(&view).ui.theme, "auto");
        assert!(
            settings(&view)
                .appearance
                .fallback
                .unwrap()
                .contains("neon")
        );
    }

    /// The form's values, as the page would draw them.
    fn drawn(view: &View) -> serde_json::Value {
        let Some(crate::area::Area::Orders(o)) = crate::area::of(view) else {
            panic!("orders isn't showing");
        };
        let form = o.form.expect("the form is open");
        serde_json::to_value(&form.values).unwrap()
    }

    fn form(view: &mut View) -> &mut reeve_app::orderform::OrderForm {
        reeve_app::controller::top_form(view).expect("the form is open")
    }

    /// The Settings page's form, as the window draws it.
    fn settings_form(view: &View) -> crate::area::SettingsForm {
        match crate::area::of(view) {
            Some(crate::area::Area::Settings(s)) => s.form.expect("the form is there"),
            _ => panic!("settings isn't showing"),
        }
    }

    #[test]
    fn the_settings_page_checks_against_what_is_saved_now() {
        use reeve_core::settings::Settings;
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let h = dir.path();
        std::fs::write(h.join("config.toml"), "[spend]\ndaily_usd = 5.0\n").unwrap();
        let (mut app, mut view) = test_app(h);
        app.reload(&mut view);
        app.open_settings(&mut view);
        app.command(&mut view, "/providers");
        // Lowered elsewhere (`reeve` from a shell, a hand edit) to $1.
        Settings::modify(h, |s| s.spend.daily_usd = Some(1.0)).unwrap();
        let later = std::time::SystemTime::now() + Duration::from_secs(2);
        std::fs::File::options()
            .write(true)
            .open(Settings::path(h))
            .unwrap()
            .set_modified(later)
            .unwrap();
        // What the page's tick (settle_settings) does: shows the $1.
        app.reload_settings(&mut view);
        let daily = |view: &View| {
            settings_form(view)
                .fields
                .iter()
                .find(|x| x.key == "spend.daily_usd")
                .unwrap()
                .value
                .clone()
        };
        assert_eq!(daily(&view), "1");
        // $4 is a raise from what's saved, and asks.
        act(
            &mut app,
            &mut view,
            &json!({"do": "set", "key": "spend.daily_usd", "value": "4"}),
        )
        .unwrap();
        let c = settings_form(&view).confirm.expect("asks");
        assert!(c.question.contains("from $1.00 to $4.00"), "{}", c.question);
        assert_eq!(app.cfg.spend.daily_usd, 1.0);
        act(&mut app, &mut view, &json!({"do": "settings_cancel"})).unwrap();
        // A connection a standing order uses stays, saying which order.
        std::fs::create_dir_all(h.join("orders")).unwrap();
        std::fs::write(
            h.join("orders/nightly.toml"),
            "task = \"tidy\"\nconnection = \"openai\"\n[trigger]\nschedule = \"daily 03:00\"\n",
        )
        .unwrap();
        act(
            &mut app,
            &mut view,
            &json!({"do": "remove_connection", "connection": "openai"}),
        )
        .unwrap();
        let n = settings_form(&view).note.expect("says why");
        assert!(!n.ok && n.text.contains("nightly"), "{n:?}");
        assert!(settings_form(&view).confirm.is_none());
        assert!(app.cfg.connections.contains_key("openai"));
    }

    #[test]
    fn the_settings_form_saves_through_the_shared_check_and_asks_as_the_tui_does() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("config.toml"), "[spend]\ndaily_usd = 5.0\n").unwrap();
        let config = std::fs::read(dir.path().join("config.toml")).unwrap();
        let (mut app, mut view) = test_app(dir.path());
        app.reload(&mut view);
        // The page's panels, without asking systemd about reeved.
        app.open_settings(&mut view);
        app.command(&mut view, "/providers");
        let f = settings_form(&view);
        let ids: Vec<&str> = f.sections.iter().map(|(id, _)| *id).collect();
        assert_eq!(
            ids,
            [
                "connections",
                "approvals",
                "spend",
                "privacy",
                "observer",
                "appearance",
                "updates"
            ],
            "Appearance once, from the shared section list"
        );
        let temp = f
            .fields
            .iter()
            .find(|x| x.key == "observer.temp_warn")
            .unwrap();
        assert_eq!(
            (temp.kind, temp.unit, temp.value.as_str()),
            ("number", "°C", "90")
        );
        // A value the TUI would refuse is refused here, saying why.
        act(
            &mut app,
            &mut view,
            &json!({"do": "set", "key": "observer.temp_warn", "value": "500"}),
        )
        .unwrap();
        let n = settings_form(&view).note.unwrap();
        assert!(!n.ok && n.text.contains("between 40 and 120"), "{n:?}");
        act(
            &mut app,
            &mut view,
            &json!({"do": "set", "key": "observer.temp_warn", "value": "85"}),
        )
        .unwrap();
        assert_eq!(app.cfg.observer.temp_warn, 85.0);
        assert!(settings_form(&view).note.unwrap().ok);
        // A raised cap asks, with today's spend, even when the page says yes.
        view.totals.today.usd = 2.5;
        act(
            &mut app,
            &mut view,
            &json!({"do": "set", "key": "spend.daily_usd", "value": "9", "confirmed": true}),
        )
        .unwrap();
        let c = settings_form(&view).confirm.expect("asks");
        assert_eq!(
            (c.kind, c.key.as_str(), c.value.as_str()),
            ("raise", "spend.daily_usd", "9")
        );
        assert!(c.question.contains("$2.50 today"), "{}", c.question);
        assert_eq!(app.cfg.spend.daily_usd, 5.0);
        act(
            &mut app,
            &mut view,
            &json!({"do": "set", "key": "spend.daily_usd", "value": "9", "confirmed": true}),
        )
        .unwrap();
        assert_eq!(app.cfg.spend.daily_usd, 9.0);
        assert!(settings_form(&view).confirm.is_none());
        // Removing a connection asks, then goes.
        act(
            &mut app,
            &mut view,
            &json!({"do": "remove_connection", "connection": "openai", "confirmed": true}),
        )
        .unwrap();
        assert_eq!(settings_form(&view).confirm.unwrap().kind, "remove");
        act(&mut app, &mut view, &json!({"do": "settings_cancel"})).unwrap();
        assert!(app.cfg.connections.contains_key("openai"));
        act(
            &mut app,
            &mut view,
            &json!({"do": "remove_connection", "connection": "openai"}),
        )
        .unwrap();
        act(
            &mut app,
            &mut view,
            &json!({"do": "remove_connection", "connection": "openai", "confirmed": true}),
        )
        .unwrap();
        assert!(!app.cfg.connections.contains_key("openai"));
        match crate::area::of(&view) {
            Some(crate::area::Area::Settings(s)) => {
                assert!(s.connections.iter().all(|c| c.name != "openai"));
            }
            _ => panic!("settings stays open"),
        }
        // A connection's address, checked as the TUI checks it.
        act(
            &mut app,
            &mut view,
            &json!({"do": "set", "key": "connection:anthropic", "value": "ftp://x"}),
        )
        .unwrap();
        assert!(!settings_form(&view).note.unwrap().ok);
        assert_eq!(
            std::fs::read(dir.path().join("config.toml")).unwrap(),
            config
        );
    }

    /// The page tests' Settings page (`ui-tests/settings.js`) is one the
    /// controller draws, so they test the form it really gets. After a
    /// change, write it again with `REEVE_BLESS=1 cargo test -p reeve-gui
    /// settings_page` and read the diff.
    #[test]
    fn the_page_tests_have_a_real_settings_page() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            "[spend]\ndaily_usd = 5.0\n[observer.disk_warn_mounts]\n\"/home\" = 0.95\n\
             [pricing.\"my/model\"]\ninput_per_million = 0.5\noutput_per_million = 1.5\n",
        )
        .unwrap();
        let (mut app, mut view) = test_app(dir.path());
        app.reload(&mut view);
        app.open_privacy(&mut view);
        app.open_settings(&mut view);
        app.command(&mut view, "/providers");
        let area = crate::area::of(&view).unwrap();
        assert!(matches!(area, crate::area::Area::Settings(_)));
        let mut v = serde_json::to_value(&area).unwrap();
        // Where a key comes from depends on this machine's environment.
        for c in v["connections"].as_array_mut().unwrap() {
            c["key"] = serde_json::Value::Null;
        }
        let want = format!(
            "// Written by `REEVE_BLESS=1 cargo test -p reeve-gui settings_page` (src/bridge.rs):\n// the Settings area the controller sends.\nconst SETTINGS_AREA = {};\n",
            serde_json::to_string_pretty(&v).unwrap()
        );
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui-tests/settings.js");
        if std::env::var_os("REEVE_BLESS").is_some_and(|v| !v.is_empty()) {
            std::fs::write(&path, &want).unwrap();
            return;
        }
        let got = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            got == want,
            "{} is out of date: REEVE_BLESS=1 cargo test -p reeve-gui settings_page",
            path.display()
        );
    }

    #[test]
    fn a_page_drawn_before_an_example_cant_write_back_over_it() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        app.open_tile(&mut view, reeve_app::view::Tile::Orders);
        act(&mut app, &mut view, &json!({"do": "order_form"})).unwrap();
        let blank = drawn(&view);
        // Blank → an example → another: each fills the form, no asking.
        for i in [1, 2] {
            act(
                &mut app,
                &mut view,
                &json!({"do": "order_example", "index": i}),
            )
            .unwrap();
            assert_eq!(form(&mut view).start, i);
        }
        let example = form(&mut view).values();
        assert!(!example.name.is_empty());
        // The blank page's controls, sent late (a timer, a save), change
        // nothing they didn't change.
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_values", "editing": null, "values": blank, "base": blank}),
        )
        .unwrap();
        assert_eq!(form(&mut view).values(), example);
        // A change on that stale page takes only that change.
        let mut typed = blank.clone();
        typed["notify"] = json!(1);
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_values", "editing": null, "values": typed, "base": blank}),
        )
        .unwrap();
        let now = form(&mut view).values();
        assert_eq!(now.notify, 1);
        assert_eq!(
            (now.name, now.per_day),
            (example.name.clone(), example.per_day.clone())
        );
        // What's saved is what's shown.
        let shown = drawn(&view);
        assert_eq!(shown["name"], json!(example.name));
        let o = form(&mut view).order().unwrap();
        assert_eq!(o.name, example.name);
        assert_eq!(o.budget.runs_per_day.to_string(), example.per_day);
    }

    #[test]
    fn a_new_schedule_brings_its_limits_to_the_page() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        app.open_tile(&mut view, reeve_app::view::Tile::Orders);
        act(&mut app, &mut view, &json!({"do": "order_form"})).unwrap();
        let base = drawn(&view);
        assert_ne!(base["per_day"], json!("24"));
        let mut v = base.clone();
        v["repeat"] = json!(3);
        v["every"] = json!("60");
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_values", "editing": null, "values": v, "base": base}),
        )
        .unwrap();
        let (per_day, _) = reeve_core::orders::limits_for(Some("every 60m"));
        assert_eq!(drawn(&view)["per_day"], json!(per_day.to_string()));
        assert_eq!(per_day, 24);
        // The page drawn before that, sending its name, keeps the new limit.
        let mut late = base.clone();
        late["name"] = json!("Hourly");
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_values", "editing": null, "values": late, "base": base}),
        )
        .unwrap();
        let now = drawn(&view);
        assert_eq!(
            (
                now["name"].clone(),
                now["per_day"].clone(),
                now["repeat"].clone()
            ),
            (json!("Hourly"), json!("24"), json!(3))
        );
        // A limit typed on the page (or pasted: the page can't tell) is kept
        // over the next schedule, as in the TUI.
        let base = now;
        let mut v = base.clone();
        v["per_day"] = json!("5");
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_values", "editing": null, "values": v, "base": base}),
        )
        .unwrap();
        let base = drawn(&view);
        let mut v = base.clone();
        v["repeat"] = json!(0);
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_values", "editing": null, "values": v, "base": base}),
        )
        .unwrap();
        assert_eq!(drawn(&view)["per_day"], json!("5"));
    }

    #[test]
    fn an_example_over_your_own_writing_asks_first() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        app.open_tile(&mut view, reeve_app::view::Tile::Orders);
        act(&mut app, &mut view, &json!({"do": "order_form"})).unwrap();
        let base = drawn(&view);
        let mut v = base.clone();
        v["name"] = json!("Mine");
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_values", "editing": null, "values": v, "base": base}),
        )
        .unwrap();
        assert!(
            act(
                &mut app,
                &mut view,
                &json!({"do": "order_example", "index": 1})
            )
            .is_err()
        );
        assert!(
            act(
                &mut app,
                &mut view,
                &json!({"do": "order_example", "index": 1, "replace": false})
            )
            .is_err()
        );
        assert_eq!(form(&mut view).name.s, "Mine", "kept");
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_example", "index": 1, "replace": true}),
        )
        .unwrap();
        assert_eq!(form(&mut view).start, 1);
        assert_ne!(form(&mut view).name.s, "Mine");
    }

    #[test]
    fn typing_sent_after_the_form_was_put_aside_reaches_its_draft() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        app.open_tile(&mut view, reeve_app::view::Tile::Orders);
        act(&mut app, &mut view, &json!({"do": "order_form"})).unwrap();
        let base = drawn(&view);
        let mut v = base.clone();
        v["name"] = json!("Half");
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_values", "editing": null, "values": v, "base": base}),
        )
        .unwrap();
        // Another area, as the nav does; the rest of the typing lands late.
        handle_cmd(&mut app, &mut view, Cmd::Open("spend".into())).unwrap();
        let mut more = base.clone();
        more["name"] = json!("Half done");
        more["per_day"] = json!("7");
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_values", "editing": null, "values": more, "base": base}),
        )
        .unwrap();
        // Values for a form that's neither open nor put aside go nowhere.
        assert!(
            act(
                &mut app,
                &mut view,
                &json!({"do": "order_values", "editing": "other", "values": more, "base": base})
            )
            .is_err()
        );
        assert!(
            act(
                &mut app,
                &mut view,
                &json!({"do": "order_values", "values": more, "base": base})
            )
            .is_err()
        );
        handle_cmd(&mut app, &mut view, Cmd::Open("orders".into())).unwrap();
        act(&mut app, &mut view, &json!({"do": "order_form"})).unwrap();
        let f = form(&mut view);
        assert_eq!(
            (f.name.s.as_str(), f.per_day.s.as_str()),
            ("Half done", "7")
        );
        assert!(f.restored && f.limits_typed && !f.closed);
        let Some(crate::area::Area::Orders(o)) = crate::area::of(&view) else {
            panic!()
        };
        let shown = o.form.unwrap();
        assert!(shown.restored && !shown.closed, "Cancel keeps it once more");
        // Closed once: the page knows the next close throws it away.
        act(&mut app, &mut view, &json!({"do": "close"})).unwrap();
        act(&mut app, &mut view, &json!({"do": "order_form"})).unwrap();
        let Some(crate::area::Area::Orders(o)) = crate::area::of(&view) else {
            panic!()
        };
        assert!(o.form.unwrap().closed);
    }

    #[test]
    fn the_orders_note_drops_its_promise_with_the_draft() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        app.open_tile(&mut view, reeve_app::view::Tile::Orders);
        app.clear_overlays(&mut view);
        app.open_tile(&mut view, reeve_app::view::Tile::Orders);
        act(&mut app, &mut view, &json!({"do": "order_form"})).unwrap();
        let base = drawn(&view);
        let mut v = base.clone();
        v["name"] = json!("Tidy the journal");
        act(
            &mut app,
            &mut view,
            &json!({"do": "order_values", "editing": null, "values": v, "base": base}),
        )
        .unwrap();
        let note = |view: &View| {
            let Some(crate::area::Area::Orders(o)) = crate::area::of(view) else {
                panic!("orders isn't showing");
            };
            serde_json::to_string(&o.note).unwrap()
        };
        // Cancel once: kept, and the list above says New order brings it back.
        act(&mut app, &mut view, &json!({"do": "close"})).unwrap();
        let n = note(&view);
        assert!(n.contains("New order brings it back"), "{n}");
        // New order brings it back; Cancel, then "Throw it away".
        act(&mut app, &mut view, &json!({"do": "order_form"})).unwrap();
        assert_eq!(drawn(&view)["name"], json!("Tidy the journal"));
        act(&mut app, &mut view, &json!({"do": "close"})).unwrap();
        let n = note(&view);
        assert!(
            n.contains("thrown away") && !n.contains("brings it back"),
            "{n}"
        );
        act(&mut app, &mut view, &json!({"do": "order_form"})).unwrap();
        assert_eq!(drawn(&view)["name"], json!(""));
    }

    /// What search finds for `query`, as the loop has it.
    fn found(app: &App, view: &View, query: &str) -> Vec<reeve_app::overlay::Hit> {
        reeve_app::overlay::EverythingPanel {
            query: query.into(),
            items: app.everything(view),
            sel: 0,
        }
        .matches()
        .into_iter()
        .take(14)
        .collect()
    }

    /// Typing "disk", results, then " full?" and Enter at once: the rows on
    /// screen were still "disk"'s, whose first is "ask: disk". A pick names
    /// the set it was made from, so the half question is never asked; the
    /// whole one is, once.
    #[test]
    fn a_pick_is_tied_to_the_results_it_was_made_from_and_taken_once() {
        let dir = tempfile::tempdir().unwrap();
        let (app, view, _rx) =
            App::start(Config::default(), dir.path().to_path_buf(), "gui").unwrap();
        let mut s = Searches::default();
        let first = s.answer(1, found(&app, &view, "disk")).unwrap();
        assert_eq!((first.round, first.hits[0].title.as_str()), (1, "disk"));
        let second = s.answer(2, found(&app, &view, "disk full?")).unwrap();
        assert_eq!(second.hits[0].title, "disk full?");
        // A pick from the "disk" rows, after "disk full?" was answered.
        assert_eq!(s.pick(1, 0), None, "the half question was picked");
        // From the rows now shown: the whole question, once.
        assert_eq!(s.pick(2, 0), Some(Action::Ask("disk full?".into())));
        assert_eq!(s.pick(2, 0), None, "picked twice");
        // An older query answered late is dropped, not shown over a newer.
        assert!(s.answer(3, found(&app, &view, "mem")).is_some());
        assert_eq!(s.answer(2, found(&app, &view, "disk full?")), None);
        assert_eq!(s.pick(2, 0), None);
        assert_eq!(s.pick(3, 0), Some(Action::Ask("mem".into())));
        // No such row.
        s.answer(4, found(&app, &view, "x")).unwrap();
        assert_eq!(s.pick(4, 99), None);
    }

    /// Search opened the right area but the window showed its own
    /// selection: the first receipt, a finding its filter allowed, the top
    /// of the orders, the facts tab. The pick now names the exact item.
    #[test]
    fn a_pick_names_the_exact_item_it_opened() {
        use crate::area::Reveal;
        use reeve_core::findings::{Finding, FindingStatus, FindingStore, Severity};
        use reeve_core::memory::{Layer, Note};
        use reeve_core::receipts::{Receipt, ReceiptBook, Status};
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view, _rx) =
            App::start(Config::default(), dir.path().to_path_buf(), "gui").unwrap();
        let book = ReceiptBook::new(dir.path());
        let mut seqs = vec![];
        for t in ["pkg_install", "fs_write", "svc_restart"] {
            let mut r = Receipt::draft("s", t, serde_json::json!({}), reeve_core::policy::Tier::T2);
            r.outcome.status = Status::Ok;
            seqs.push(book.append(r).unwrap().seq);
        }
        view.receipts = book.recent(500);
        let store = FindingStore::new(dir.path());
        let now = chrono::Utc::now();
        for (id, title, status) in [
            ("disk:/", "Disk almost full", FindingStatus::Open),
            ("unit:a", "A unit keeps failing", FindingStatus::Open),
            ("unit:b", "Another unit noted", FindingStatus::Acknowledged),
        ] {
            store
                .put(&Finding {
                    id: id.into(),
                    severity: Severity::Warning,
                    title: title.into(),
                    detail: String::new(),
                    evidence: vec![],
                    first_seen: now,
                    last_seen: now,
                    count: 1,
                    status,
                    resolved_at: None,
                    notified_at: None,
                    notified_severity: None,
                    proposal: None,
                    draft_note: None,
                })
                .unwrap();
        }
        let orders = reeve_core::orders::Orders::new(dir.path());
        assert!(orders.seed_examples().unwrap() > 2);
        let last_order = orders.load().0.last().unwrap().clone();
        for (layer, title) in [(Layer::Facts, "ssh fact"), (Layer::Preferences, "ssh rule")] {
            let mut n = Note::new(layer, title, "body", "test");
            n.id = "ssh".into();
            app.memory.put(&mut n, false).unwrap();
        }

        let mut s = Searches::default();
        let mut round = 0;
        let mut open = |app: &mut App, view: &mut View, title: &str| {
            round += 1;
            let hits = found(app, view, title);
            let at = hits
                .iter()
                .position(|h| h.group != "ASK" && h.title == title)
                .unwrap_or_else(|| panic!("{title:?} not found"));
            s.answer(round, hits).unwrap();
            let mut reveal = None;
            pick(app, view, &mut s, &mut reveal, round, at).unwrap();
            reveal
        };
        // A receipt with no target: its title is "#2 fs_write ".
        let r = format!("#{} fs_write ", seqs[1]);
        assert_eq!(
            open(&mut app, &mut view, &r),
            Some(Reveal::Receipt { seq: seqs[1] })
        );
        assert_eq!(
            open(&mut app, &mut view, "Another unit noted"),
            Some(Reveal::Finding {
                id: "unit:b".into()
            })
        );
        assert_eq!(
            open(
                &mut app,
                &mut view,
                &format!("Standing order: {}", last_order.name)
            ),
            Some(Reveal::Order {
                id: last_order.id.clone()
            })
        );
        assert_eq!(
            open(&mut app, &mut view, "ssh rule"),
            Some(Reveal::Note {
                layer: "preferences",
                id: "ssh".into()
            })
        );
        assert_eq!(
            open(&mut app, &mut view, "ssh fact"),
            Some(Reveal::Note {
                layer: "facts",
                id: "ssh".into()
            })
        );
        // A plain area opens no one item.
        assert_eq!(open(&mut app, &mut view, "findings"), None);
    }

    /// While sudo asks for its password, a pick does nothing (and its set
    /// is spent: the window cleared the box).
    #[test]
    fn a_pick_waits_for_sudos_question() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view, _rx) =
            App::start(Config::default(), dir.path().to_path_buf(), "gui").unwrap();
        let mut s = Searches::default();
        s.answer(1, found(&app, &view, "findings")).unwrap();
        let (tx, _keep) = tokio::sync::oneshot::channel();
        app.pw_reply = Some(tx);
        let mut reveal = None;
        let before = view.overlays.len();
        assert!(pick(&mut app, &mut view, &mut s, &mut reveal, 1, 1).is_err());
        assert_eq!(view.overlays.len(), before);
        assert_eq!(reveal, None);
    }

    /// The window's chat, as the page draws it: user lines reading `text`.
    fn asked(view: &View, text: &str) -> usize {
        state::of(view)
            .chat
            .iter()
            .filter(|e| e.who == "user" && e.text == text)
            .count()
    }

    #[test]
    fn the_windows_question_sent_during_new_session_stays_once() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        view.ready = true;
        handle_cmd(&mut app, &mut view, Cmd::NewSession).unwrap();
        handle_cmd(
            &mut app,
            &mut view,
            Cmd::Send {
                text: "is the disk ok?".into(),
                composer: true,
                reply: None,
            },
        )
        .unwrap();
        app.receive(&mut view, reeve_app::UiMsg::SessionReset("s2".into()));
        assert_eq!(asked(&view, "is the disk ok?"), 1);
        assert!(state::of(&view).busy, "Stop stays up: the question runs");
        // A failed reset leaves it where it was, once.
        app.receive(
            &mut view,
            reeve_app::UiMsg::Agent(reeve_core::agent::AgentEvent::TurnDone { truncated: false }),
        );
        handle_cmd(&mut app, &mut view, Cmd::NewSession).unwrap();
        handle_cmd(
            &mut app,
            &mut view,
            Cmd::Send {
                text: "and memory?".into(),
                composer: true,
                reply: None,
            },
        )
        .unwrap();
        app.receive(&mut view, reeve_app::UiMsg::ResetFailed("no".into()));
        assert_eq!(asked(&view, "and memory?"), 1);
        assert_eq!(asked(&view, "is the disk ok?"), 1);
    }

    #[test]
    fn the_windows_late_stop_does_not_cancel_the_next_turn() {
        use reeve_core::agent::AgentEvent;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        view.ready = true;
        handle_cmd(
            &mut app,
            &mut view,
            Cmd::Send {
                text: "A".into(),
                composer: true,
                reply: None,
            },
        )
        .unwrap();
        let a = app.turn;
        // A ended on the worker; the window still shows Stop and it's pressed.
        handle_cmd(&mut app, &mut view, Cmd::Stop).unwrap();
        handle_cmd(&mut app, &mut view, Cmd::Stop).unwrap();
        app.receive(
            &mut view,
            reeve_app::UiMsg::Agent(AgentEvent::TurnDone { truncated: false }),
        );
        handle_cmd(
            &mut app,
            &mut view,
            Cmd::Send {
                text: "B".into(),
                composer: true,
                reply: None,
            },
        )
        .unwrap();
        let b = app.turn;
        assert!(b != a && app.cancel.is_stopped(a) && !app.cancel.is_stopped(b));
        handle_cmd(&mut app, &mut view, Cmd::Stop).unwrap();
        assert!(app.cancel.is_stopped(b));
    }

    /// Send `text` as the window does, and hear the answer.
    fn window_sends(app: &mut App, view: &mut View, text: &str) -> Result<(), Refused> {
        sends_from(app, view, text, true)
    }

    /// Send `text` as the composer (`composer`) or an area's button does.
    fn sends_from(
        app: &mut App,
        view: &mut View,
        text: &str,
        composer: bool,
    ) -> Result<(), Refused> {
        let (tx, rx) = std::sync::mpsc::channel();
        handle_cmd(
            app,
            view,
            Cmd::Send {
                text: text.into(),
                composer,
                reply: Some(Reply(tx)),
            },
        )
        .unwrap();
        rx.try_recv().expect("every send is answered")
    }

    /// The window clears its box only on `Ok` (#152): a refusal says why,
    /// and one made because a turn runs says to send again when done.
    #[test]
    fn the_windows_send_is_answered_and_a_busy_refusal_says_send_again() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        let no = window_sends(&mut app, &mut view, "hello").unwrap_err();
        assert!(!no.busy && no.message.contains("connected"), "{no:?}");
        assert!(!state::of(&view).busy_hinted);
        view.ready = true;
        window_sends(&mut app, &mut view, "is the disk ok?").unwrap();
        assert_eq!(asked(&view, "is the disk ok?"), 1);
        let busy = window_sends(&mut app, &mut view, "and memory?").unwrap_err();
        assert!(busy.busy, "{busy:?}");
        assert_eq!(asked(&view, "and memory?"), 0, "nothing sent");
        assert!(state::of(&view).busy_hinted, "the composer says it waits");
        // Once the turn ends the hint goes; the next send is taken once.
        app.receive(
            &mut view,
            reeve_app::UiMsg::Agent(reeve_core::agent::AgentEvent::TurnDone { truncated: false }),
        );
        assert!(!state::of(&view).busy_hinted);
        window_sends(&mut app, &mut view, "and memory?").unwrap();
        assert_eq!(asked(&view, "and memory?"), 1);
        // A question during New session is held, and taken: `Ok`.
        app.receive(
            &mut view,
            reeve_app::UiMsg::Agent(reeve_core::agent::AgentEvent::TurnDone { truncated: false }),
        );
        handle_cmd(&mut app, &mut view, Cmd::NewSession).unwrap();
        window_sends(&mut app, &mut view, "held?").unwrap();
        assert_eq!(asked(&view, "held?"), 1);
    }

    /// An area's "Ask Reeve" refused mid-turn never was in the composer, so
    /// the composer must not say to send it again, nor hide that an
    /// approval waits for an answer: the refusal (a toast) says it.
    #[test]
    fn an_area_ask_refused_mid_turn_leaves_the_composer_hint_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut view) = test_app(dir.path());
        view.ready = true;
        window_sends(&mut app, &mut view, "first").unwrap();
        let no = sends_from(&mut app, &mut view, "Tell me about receipt #3.", false).unwrap_err();
        assert!(no.busy && no.message.contains("still working"), "{no:?}");
        assert_eq!(asked(&view, "Tell me about receipt #3."), 0);
        assert!(
            !state::of(&view).busy_hinted,
            "nothing in the box to send again"
        );
        // The composer's own refusal still hints.
        window_sends(&mut app, &mut view, "and memory?").unwrap_err();
        assert!(state::of(&view).busy_hinted);
    }

    /// A send nobody answers is a refusal, never a send: the window keeps
    /// its text.
    #[test]
    fn a_send_the_controller_never_answers_fails_closed() {
        let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
        drop(rx);
        assert!(ask_send(&tx, "hi".into(), true).is_err(), "controller gone");
        let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
        let t = std::thread::spawn(move || drop(rx.recv().unwrap()));
        let r = ask_send(&tx, "hi".into(), true);
        t.join().unwrap();
        assert!(r.is_err_and(|e| !e.busy), "dropped unanswered");
    }
}
