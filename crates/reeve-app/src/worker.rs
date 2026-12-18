//! The worker thread that owns the agent, and how it talks to whichever
//! front end is running.
//!
//! The worker runs one tokio runtime with two jobs: the agent task (turns,
//! reconnects, new sessions; one at a time) and quick side requests (model
//! lists, key checks) that run alongside a turn instead of waiting for it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use reeve_core::agent::{Agent, AgentEvent, ApprovalRequest, Approver, Decision};
use reeve_core::config::{self, Config};
use reeve_core::ledger::{self, Totals};
use reeve_core::llm::{HttpProvider, ModelInfo, Provider};
use reeve_core::policy::Tier;
use reeve_core::receipts::Receipt;
use reeve_core::receipts::ReceiptBook;
use reeve_core::spend::format_rates;
use reeve_core::sudo::{Answer, Askpass, PasswordSource};
use reeve_core::tools::{ToolCtx, undo_receipt};
use reeve_observer::failed_units;

use crate::view::Speaker;

/// What the UI asks of the worker.
pub enum Work {
    /// A message for the model, as turn number `turn` (counted by the
    /// controller from 1): a Stop names the turn it means.
    Send {
        turn: u64,
        text: String,
    },
    /// Rebuild the agent from this config (new key, connection, or model).
    Connect(Box<Config>),
    NewSession,
    /// Re-run the machine survey.
    Survey,
    /// Reflect on the current session now.
    Reflect,
    /// Draw the state-of-the-machine page and open it.
    Report,
    /// Gather health and what changed for this many days.
    SystemReport(u32),
    /// Undo a receipt (may need sudo, so it runs on the worker).
    Undo {
        seq: u64,
        session: String,
    },
    /// Side requests (this and `Verify`) carry the config they were asked
    /// under: a connection added a moment ago must be known to them.
    ListModels(String, Box<Config>),
    Verify(String, Box<Config>),
}

/// What the worker (and helper threads) tell the UI.
pub enum UiMsg {
    Agent(AgentEvent),
    Ready {
        connection: String,
        model: String,
        session: String,
    },
    NotReady,
    Rates(String),
    Totals(Totals),
    Notice(Speaker, String),
    Failed(Vec<String>),
    Models {
        connection: String,
        result: Result<Vec<ModelInfo>, String>,
    },
    Verified {
        connection: String,
        result: Result<String, String>,
    },
    SessionReset(String),
    /// `/new` couldn't drop the session: the chat and the session stay.
    ResetFailed(String),
    /// Health and what changed, gathered.
    SystemReport(u32, Box<reeve_observer::report::Report>),
    /// The agent needs a yes or no.
    Approval(Box<ApprovalRequest>, tokio::sync::oneshot::Sender<Decision>),
    /// sudo needs the password.
    Password(String, tokio::sync::oneshot::Sender<Option<Answer>>),
    /// Memory changed on disk (survey, reflection, a tool).
    MemoryChanged,
    /// An undo finished.
    Undone {
        seq: u64,
        result: Result<Box<Receipt>, String>,
    },
}

/// Stopping a turn, by its number. A Stop meant for a turn that already
/// ended (its end still on the way to the screen) stops nothing else: the
/// next turn has a number of its own. A Stop for a turn still queued
/// stops it as soon as it starts.
#[derive(Default)]
pub struct Cancel {
    /// The highest turn a Stop was asked for (0: none).
    want: AtomicU64,
    wake: Notify,
}

impl Cancel {
    /// Stop turn `turn` (0 is no turn, and stops nothing).
    pub fn stop(&self, turn: u64) {
        if turn == 0 {
            return;
        }
        self.want.fetch_max(turn, Ordering::SeqCst);
        self.wake.notify_waiters();
    }

    /// Whether a Stop was asked for this very turn.
    pub fn is_stopped(&self, turn: u64) -> bool {
        turn != 0 && self.want.load(Ordering::SeqCst) == turn
    }

    /// Resolves once turn `turn` is asked to stop; never for another turn.
    pub async fn stopped(&self, turn: u64) {
        loop {
            let woken = self.wake.notified();
            tokio::pin!(woken);
            // Registered before the check, so a Stop between the two
            // still wakes this.
            woken.as_mut().enable();
            if self.is_stopped(turn) {
                return;
            }
            woken.await;
        }
    }

    /// Run `work` as turn `turn`: `None` if it was stopped first.
    pub async fn run<F: std::future::Future>(&self, turn: u64, work: F) -> Option<F::Output> {
        if self.is_stopped(turn) {
            return None;
        }
        tokio::select! {
            out = work => Some(out),
            () = self.stopped(turn) => None,
        }
    }
}

/// Asks the person through the TUI. With the TUI gone, the answer is no.
pub(crate) struct Asker {
    pub(crate) tx: Sender<UiMsg>,
    pub(crate) yolo: Arc<AtomicBool>,
}

#[async_trait::async_trait]
impl Approver for Asker {
    async fn decide(&self, req: ApprovalRequest) -> Decision {
        let (reply, answer) = tokio::sync::oneshot::channel();
        if self.tx.send(UiMsg::Approval(Box::new(req), reply)).is_err() {
            return Decision::Deny(Some("the TUI closed".into()));
        }
        answer.await.unwrap_or(Decision::Deny(None))
    }

    fn yolo(&self) -> bool {
        self.yolo.load(Ordering::Relaxed)
    }
}

#[async_trait::async_trait]
impl PasswordSource for Asker {
    async fn password(&self, prompt: String) -> Option<Answer> {
        let (reply, answer) = tokio::sync::oneshot::channel();
        self.tx.send(UiMsg::Password(prompt, reply)).ok()?;
        answer.await.ok().flatten()
    }
}

pub(crate) fn spawn_unit_watch(tx: Sender<UiMsg>) {
    thread::spawn(move || {
        loop {
            if tx.send(UiMsg::Failed(failed_units())).is_err() {
                return;
            }
            thread::sleep(Duration::from_secs(30));
        }
    });
}

/// Work for the agent task, which handles one thing at a time.
pub(crate) enum AgentWork {
    Send { turn: u64, text: String },
    Connect(Box<Config>),
    NewSession,
    Reflect,
}

pub(crate) fn spawn_worker(
    home: PathBuf,
    profile: String,
    tx: Sender<UiMsg>,
    mut work: UnboundedReceiver<Work>,
    cancel: Arc<Cancel>,
    approver: Arc<dyn Approver>,
    passwords: Arc<dyn PasswordSource>,
) {
    thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            let _ = tx.send(UiMsg::Notice(
                Speaker::Error,
                "could not start the async runtime".into(),
            ));
            return;
        };
        rt.block_on(async move {
            let cfg = config::load_at(&home).unwrap_or_default();
            if let Ok((name, conn, _)) = cfg.route() {
                if let Some(host) = conn.local_url_problem() {
                    let _ = tx.send(UiMsg::Notice(
                        Speaker::Error,
                        format!(
                            "connection {name:?} is kind = \"local\" but its URL points at {host}: nothing sent there is masked, and it's counted as free. Fix its address in /settings (Settings in the window) or [connections.{name}] in config.toml."
                        ),
                    ));
                }
            }
            let remember_for =
                Duration::from_secs(cfg.approvals.password_minutes.saturating_mul(60));
            let askpass = match Askpass::start(&home, passwords, remember_for) {
                Ok(a) => Some(a),
                Err(e) => {
                    let _ = tx.send(UiMsg::Notice(
                        Speaker::Error,
                        format!("root actions won't work this session: {e}"),
                    ));
                    None
                }
            };
            let mut tools = ToolCtx::new(home.clone(), reeve_core::agent::secret_env(&cfg));
            tools.askpass = askpass.clone();
            if cfg.memory.survey && reeve_core::memory::survey::due(&tools.memory) {
                tokio::spawn(survey(tools.clone(), home.clone(), tx.clone(), true));
            }
            let (agent_tx, agent_rx) = unbounded_channel::<AgentWork>();
            let agent_task = tokio::spawn(agent_loop(
                home.clone(),
                profile,
                tx.clone(),
                agent_rx,
                cancel,
                approver,
                askpass,
            ));
            while let Some(w) = work.recv().await {
                match w {
                    Work::Send { turn, text } => {
                        let _ = agent_tx.send(AgentWork::Send { turn, text });
                    }
                    Work::NewSession => {
                        let _ = agent_tx.send(AgentWork::NewSession);
                    }
                    Work::Survey => {
                        tokio::spawn(survey(tools.clone(), home.clone(), tx.clone(), false));
                    }
                    Work::SystemReport(days) => {
                        let (tx, home) = (tx.clone(), home.clone());
                        tokio::task::spawn_blocking(move || {
                            let r = reeve_observer::report::gather(&home, days);
                            let _ = tx.send(UiMsg::SystemReport(days, Box::new(r)));
                        });
                    }
                    Work::Report => {
                        let (tx, home) = (tx.clone(), home.clone());
                        tokio::task::spawn_blocking(move || {
                            let r = reeve_observer::report::gather(&home, 7);
                            let msg = match reeve_observer::report::write(&home, &r) {
                                Ok(path) => match reeve_observer::report::open(&path) {
                                    Ok(()) => (
                                        Speaker::System,
                                        format!(
                                            "Opened the state of the machine: {}",
                                            path.display()
                                        ),
                                    ),
                                    Err(e) => {
                                        (Speaker::System, format!("Wrote {} ({e})", path.display()))
                                    }
                                },
                                Err(e) => {
                                    (Speaker::Error, format!("couldn't write the report: {e}"))
                                }
                            };
                            let _ = tx.send(UiMsg::Notice(msg.0, msg.1));
                        });
                    }
                    Work::Reflect => {
                        let _ = agent_tx.send(AgentWork::Reflect);
                    }
                    Work::Undo { seq, session } => {
                        let (tx, tools, home) = (tx.clone(), tools.clone(), home.clone());
                        tokio::spawn(async move {
                            let book = ReceiptBook::new(&home);
                            let result = undo_receipt(&tools, &book, seq, &session)
                                .await
                                .map(Box::new)
                                .map_err(|e| e.to_string());
                            let _ = tx.send(UiMsg::Undone { seq, result });
                        });
                    }
                    Work::Connect(c) => {
                        let _ = agent_tx.send(AgentWork::Connect(c));
                    }
                    Work::ListModels(connection, cfg) => {
                        let (tx, home) = (tx.clone(), home.clone());
                        tokio::spawn(async move {
                            let result = match side_provider(&cfg, &home, &connection) {
                                Ok(p) => p.list_models().await.map_err(|e| e.to_string()),
                                Err(e) => Err(e),
                            };
                            let _ = tx.send(UiMsg::Models { connection, result });
                        });
                    }
                    Work::Verify(connection, cfg) => {
                        let (tx, home) = (tx.clone(), home.clone());
                        tokio::spawn(async move {
                            let result = match side_provider(&cfg, &home, &connection) {
                                Ok(p) => p.verify().await.map_err(|e| e.to_string()),
                                Err(e) => Err(e),
                            };
                            let _ = tx.send(UiMsg::Verified { connection, result });
                        });
                    }
                }
            }
            drop(agent_tx);
            let _ = agent_task.await;
        });
    });
}

/// A provider for a one-off request. The OpenRouter catalog is public, so a
/// missing key only matters for the key check.
pub(crate) fn side_provider(
    cfg: &Config,
    home: &std::path::Path,
    connection: &str,
) -> Result<HttpProvider, String> {
    let conn = cfg
        .connections
        .get(connection)
        .ok_or_else(|| format!("no connection named {connection}"))?;
    let key = config::resolve_secret(cfg, home, connection).unwrap_or_default();
    Ok(HttpProvider::new(conn, key))
}

pub(crate) async fn agent_loop(
    home: PathBuf,
    profile: String,
    tx: Sender<UiMsg>,
    mut work: UnboundedReceiver<AgentWork>,
    cancel: Arc<Cancel>,
    approver: Arc<dyn Approver>,
    askpass: Option<Askpass>,
) {
    let mut agent: Option<Agent> = None;
    let mut auto_reflect = true;
    let mut caught_up = false;
    let emit_tx = tx.clone();
    let emit = move |e: AgentEvent| {
        let _ = emit_tx.send(UiMsg::Agent(e));
    };
    while let Some(w) = work.recv().await {
        match w {
            AgentWork::Send { turn, text } => {
                let Some(a) = agent.as_mut() else {
                    emit(AgentEvent::TurnStarted);
                    emit(AgentEvent::Error("not connected: open /providers".into()));
                    continue;
                };
                if cancel.is_stopped(turn) {
                    // Stopped while it waited behind other work.
                    emit(AgentEvent::TurnStarted);
                    emit(AgentEvent::Error("stopped".into()));
                    continue;
                }
                if cancel.run(turn, a.turn(text, &emit)).await.is_none() {
                    emit(AgentEvent::Error("stopped".into()));
                }
                let _ = tx.send(UiMsg::Totals(ledger::totals(&home, crate::view::now())));
            }
            AgentWork::Reflect => match agent.as_mut() {
                Some(a) => reflect_now(a, &tx).await,
                None => {
                    let _ = tx.send(UiMsg::Notice(
                        Speaker::Error,
                        "not connected: open /providers".into(),
                    ));
                }
            },
            AgentWork::NewSession => match agent.as_mut() {
                Some(a) => {
                    if auto_reflect && a.has_actions() {
                        reflect_now(a, &tx).await;
                    }
                    match a.reset() {
                        Ok(()) => {
                            let _ = tx.send(UiMsg::SessionReset(a.session_id().to_string()));
                        }
                        // Not a turn's error: a message queued behind this
                        // reset is still coming, so the busy state stays.
                        Err(e) => {
                            let _ = tx.send(UiMsg::ResetFailed(e.to_string()));
                        }
                    }
                }
                // Not connected: there's no transcript to drop, but the
                // chat still clears. The session id comes with Ready.
                None => {
                    let _ = tx.send(UiMsg::SessionReset(String::new()));
                }
            },
            AgentWork::Connect(cfg) => {
                auto_reflect = cfg.memory.auto_reflect;
                connect(&mut agent, *cfg, &home, &profile, &tx).await;
                if let Some(a) = agent.as_mut() {
                    a.set_approver(approver.clone());
                    a.tools_mut().askpass = askpass.clone();
                    // Sessions that ended without reflecting (Reeve was closed).
                    if auto_reflect && !caught_up {
                        caught_up = true;
                        for dir in a.unreflected(2) {
                            match a.reflect_dir(&dir).await {
                                Ok(r) if r.facts + r.runbooks + r.preferences > 0 => {
                                    let _ = tx.send(UiMsg::Notice(
                                        Speaker::System,
                                        format!(
                                            "Learned from an earlier session: {}.",
                                            r.summary()
                                        ),
                                    ));
                                    let _ = tx.send(UiMsg::MemoryChanged);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Build or re-point the agent, then load prices. Failures are said in the
/// chat; the agent is left unset so a turn can't run on a half-built route.
pub(crate) async fn connect(
    agent: &mut Option<Agent>,
    cfg: Config,
    home: &std::path::Path,
    profile: &str,
    tx: &Sender<UiMsg>,
) {
    let fail = |text: String| {
        let _ = tx.send(UiMsg::Notice(Speaker::Error, text));
        let _ = tx.send(UiMsg::NotReady);
    };
    let (name, conn, model) = match cfg.route() {
        Ok((n, c, m)) => (n, c.clone(), m),
        Err(e) => {
            *agent = None;
            return fail(format!("{e} — pick one with /model"));
        }
    };
    let key = match config::resolve_secret(&cfg, home, &name) {
        Ok(k) => k,
        Err(e) => {
            *agent = None;
            return fail(e.to_string());
        }
    };
    let provider = Box::new(HttpProvider::new(&conn, key));
    match agent.take() {
        Some(mut a) => {
            a.switch(provider, cfg.clone(), name.clone(), model.clone());
            *agent = Some(a);
        }
        None => match Agent::new(
            provider,
            cfg.clone(),
            home.to_path_buf(),
            name.clone(),
            model.clone(),
            profile,
        ) {
            Ok(a) => *agent = Some(a),
            Err(e) => return fail(e.to_string()),
        },
    }
    let _ = tx.send(UiMsg::Ready {
        connection: name.clone(),
        model: model.clone(),
        session: agent
            .as_ref()
            .map(|a| a.session_id().to_string())
            .unwrap_or_default(),
    });
    let _ = tx.send(UiMsg::Rates("loading prices…".into()));
    let Some(a) = agent.as_mut() else { return };
    match a.refresh_models().await {
        Ok(models) => {
            let mut label = format_rates(a.book().rates(&model));
            // A dated catalog id (`claude-haiku-4-5-20251001`) answers to its
            // alias too.
            let listed = models.iter().any(|m| {
                m.id == model || reeve_core::spend::undated(&m.id) == Some(model.as_str())
            });
            if !models.is_empty() && !listed {
                label = format!("{label} · not in {name}'s catalog");
            }
            let _ = tx.send(UiMsg::Rates(label));
            let _ = tx.send(UiMsg::Models {
                connection: name,
                result: Ok(models),
            });
        }
        Err(e) => {
            let _ = tx.send(UiMsg::Rates("$?.??/M · prices unavailable".into()));
            let _ = tx.send(UiMsg::Notice(
                Speaker::System,
                format!(
                    "Couldn't fetch model prices ({e}). Costs the provider reports still count; \
                     others show as $?.??."
                ),
            ));
        }
    }
}

/// Reflect on the agent's current session and say what was learned.
pub(crate) async fn reflect_now(a: &mut Agent, tx: &Sender<UiMsg>) {
    let _ = tx.send(UiMsg::Notice(
        Speaker::System,
        "Reflecting on this session…".into(),
    ));
    match a.reflect().await {
        Ok(r) => {
            let _ = tx.send(UiMsg::Notice(
                Speaker::System,
                format!("Memory: {}. See /memory.", r.summary()),
            ));
            let _ = tx.send(UiMsg::MemoryChanged);
        }
        Err(e) => {
            let _ = tx.send(UiMsg::Notice(
                Speaker::Error,
                format!("reflection failed: {e}"),
            ));
        }
    }
}

/// Run the read-only survey and receipt it.
pub(crate) async fn survey(tools: ToolCtx, home: PathBuf, tx: Sender<UiMsg>, first: bool) {
    let os = tools.os.clone();
    let n = reeve_core::memory::survey::run(&tools, &tools.memory, &os).await;
    let mut r = reeve_core::receipts::Receipt::draft(
        "survey",
        "memory_survey",
        serde_json::json!({}),
        Tier::T0,
    );
    r.approved_by = "policy".into();
    r.why = Some("learn the basics of this machine (read-only)".into());
    r.outcome.summary = format!("{n} facts recorded");
    if let Ok(sealed) = ReceiptBook::new(&home).append(r) {
        let _ = tx.send(UiMsg::Agent(AgentEvent::ToolFinished {
            id: String::new(),
            status: reeve_core::receipts::Status::Ok,
            summary: sealed.outcome.summary.clone(),
            diff: None,
            output: None,
            receipt: Some(Box::new(sealed)),
        }));
    }
    if first {
        let _ = tx.send(UiMsg::Notice(
            Speaker::System,
            format!("Surveyed this machine: {n} facts in memory (read-only; see /memory)."),
        ));
    } else {
        let _ = tx.send(UiMsg::Notice(
            Speaker::System,
            format!("Survey done: {n} facts refreshed."),
        ));
    }
    let _ = tx.send(UiMsg::MemoryChanged);
}
