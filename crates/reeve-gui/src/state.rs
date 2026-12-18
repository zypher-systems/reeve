//! What the window is sent: a plain, serializable picture of the shared
//! `View`. The web page draws only this; it never reaches into Reeve.
//! The controller thread sends a new one whenever it differs from the last.

use serde::Serialize;

use reeve_app::safety::{self, Detail};
use reeve_app::view::{Entry, Screen, Speaker, Tile, ToolView, View};
use reeve_core::diff::FileDiff;
use reeve_core::findings::Severity;
use reeve_core::policy::Tier;
use reeve_core::receipts::Status;

/// How many CPU samples the window's sparkline gets (one a second).
pub const CPU_POINTS: usize = 60;

/// Everything the window draws.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct State {
    /// Set when this window can't run Reeve (another front end is open, or
    /// it failed to start): the window says this and nothing else.
    pub blocked: Option<String>,
    pub host: Host,
    pub vitals: Vitals,
    /// Recent CPU %, oldest first.
    pub cpu_hist: Vec<f32>,
    pub connection: String,
    pub model: String,
    /// The agent has a key and a model.
    pub ready: bool,
    /// A turn is running.
    pub busy: bool,
    /// A message was sent mid-turn and refused: it waits in the box, and
    /// the composer says to send it again when Reeve is done (the TUI's
    /// "⏎ again when Reeve is done").
    pub busy_hinted: bool,
    pub yolo: bool,
    /// reeved has a fresh heartbeat.
    pub observer_alive: bool,
    pub spend: Spend,
    /// The sidebar, in order: chat, board, then the eight areas.
    pub nav: Vec<NavItem>,
    /// Which sidebar item is open (its `id`).
    pub open: String,
    /// The conversation, oldest first: the last [`CHAT_ENTRIES`], or more
    /// once the window asked for earlier ones ("Load earlier").
    pub chat: Vec<ChatEntry>,
    /// How many earlier entries of this session the window wasn't sent.
    pub chat_earlier: usize,
    /// The battery, when the machine has one (the TUI's header shows it).
    pub battery: Option<Battery>,
    /// The reply in flight is still arriving.
    pub streaming: bool,
    /// The approval waiting for an answer.
    pub approval: Option<Approval>,
    /// sudo wants the password (never the password itself).
    pub password: Option<PasswordAsk>,
    /// What the board's tiles show.
    pub board: BoardData,
    /// The area opened, or settings.
    pub area: Option<crate::area::Area>,
    /// The owner's skills: (id, what it does).
    pub skills: Vec<(String, String)>,
    /// The TUI's update badge: `↑ 0.17.0`, `restart for 0.17.0`.
    pub update: Option<String>,
    /// The pager: a whole diff or a tool's whole output, a page at a time.
    pub pager: Option<PagerView>,
    /// The theme and motion the page draws with.
    pub ui: Ui,
}

/// What the page's look comes from (the shared `reeve_app::ui`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ui {
    /// The CSS variable set: `slate`, `ink`, `brass`, `light`,
    /// `high-contrast`; `palette` for Omarchy's or a custom theme's colors
    /// (in `palette`); `auto` for Slate or Light by `prefers-color-scheme`.
    pub theme: String,
    /// Omarchy's `colors.toml` keys and `#rrggbb` values, for `palette`.
    pub palette: Option<std::collections::BTreeMap<String, String>>,
    /// Transitions and the approval pulse (`prefers-reduced-motion` turns
    /// them off too).
    pub animate: bool,
}

/// The page's look from the shared appearance.
pub fn ui(a: &reeve_app::ui::Appearance) -> Ui {
    look(&a.look, a.animate)
}

/// A resolved theme as the page takes it.
pub fn look(l: &reeve_app::ui::Look, animate: bool) -> Ui {
    use reeve_app::ui::Look;
    let (theme, palette) = match l {
        Look::Builtin(name) => ((*name).to_string(), None),
        Look::Palette(p) => ("palette".to_string(), Some(p.css())),
        Look::Auto => ("auto".to_string(), None),
    };
    Ui {
        theme,
        palette,
        animate,
    }
}

/// The pager as the window draws it (the TUI's `v` and ⌃O).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PagerView {
    pub title: String,
    /// `approval` or `tool`: what Esc goes back to.
    pub about: &'static str,
    /// Its close button: back to the request, or close.
    pub back: &'static str,
    /// Rows in all.
    pub total: usize,
    /// The first row sent.
    pub top: usize,
    /// Which page `rows` is: it changes with every page read.
    pub page: u64,
    /// Rows from `top`, at most [`reeve_app::pager::CHUNK`]. `None` in
    /// [`of_chat`]'s picture: the bridge fills them in only when `page`
    /// moved, so a large page isn't copied, compared and resent each time
    /// something else changes (the vitals, every second). The window keeps
    /// the last rows it was sent.
    pub rows: Option<Vec<reeve_app::pager::Row>>,
    /// `rows 1–500 of 2,000`.
    pub position: String,
    pub query: String,
    /// The row the search found.
    pub hit: Option<usize>,
    pub note: Option<String>,
}

/// How much of the conversation the window is sent at first, and how
/// many more each "Load earlier" adds.
pub const CHAT_ENTRIES: usize = 300;

/// Where the chat the window is sent starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatFrom {
    /// The last [`CHAT_ENTRIES`]: the front moves on as entries come.
    #[default]
    Tail,
    /// From this entry on, after "Load earlier": what was loaded stays
    /// however many entries come after it.
    Entry(usize),
}

impl ChatFrom {
    /// The first entry sent, of a chat `len` entries long. Never later
    /// than the tail's start, so a chat that shrank still shows its end.
    pub fn first(self, len: usize) -> usize {
        let tail = len.saturating_sub(CHAT_ENTRIES);
        match self {
            ChatFrom::Tail => tail,
            ChatFrom::Entry(k) => k.min(tail),
        }
    }

    /// After "Load earlier": [`CHAT_ENTRIES`] more before the first one
    /// shown, anchored there.
    pub fn earlier(self, len: usize) -> ChatFrom {
        ChatFrom::Entry(self.first(len).saturating_sub(CHAT_ENTRIES))
    }
}
/// A tool's output, cut to this many characters for the window; "Show
/// all" fetches the rest ([`full_result`]).
pub const RESULT_CHARS: usize = 4000;

/// The battery in the header.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Battery {
    pub pct: u8,
    pub charging: bool,
    /// `⚡87%`.
    pub short: String,
    /// `Battery 87%, charging`.
    pub long: String,
}

/// Where a chat entry sits relative to a verified change (the TUI's
/// bracket on the ledger's spine).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatMark {
    /// `verified change  <goal>`, then `checks  a · b`.
    Begin { goal: String, checks: Vec<String> },
    /// A step inside it.
    Inside,
    /// `verified · kept  <rest>  #12`, or `failed · rolled back`.
    End {
        ok: bool,
        word: &'static str,
        rest: String,
        seq: Option<u64>,
    },
}

/// A round's money, in the TUI's words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Round {
    /// `$0.0123`.
    pub cost: String,
    /// `12.4k in · 310 out` (empty for a drafted fix).
    pub tokens: String,
    /// The session's total after it, or `own budget`.
    pub session: String,
}

/// A key the focused approval card answers, from the shared table.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CardKey {
    /// The page's `KeyboardEvent.key`: `y`, `Escape`.
    pub key: String,
    /// The answer command's decision: `approve`, `deny`, …
    pub decision: &'static str,
    /// What it does, as the TUI's key line says.
    pub label: &'static str,
}

/// One message or tool call in the chat.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatEntry {
    /// Its place in the session's chat, counted from the first entry.
    pub n: usize,
    /// `user`, `reeve`, `system`, `error`, `tool`, `reeved`, `drafter`.
    pub who: &'static str,
    pub text: String,
    /// `14:05`.
    pub at: String,
    pub tool: Option<ToolCard>,
    /// What this round cost, USD.
    pub usd: Option<f64>,
    /// The round's cost, tokens and the session's running total.
    pub round: Option<Round>,
    /// Its place in a verified change.
    pub mark: Option<ChatMark>,
    /// The note that no model is connected: the setup panel stands in for
    /// it, and every other system line still shows.
    pub no_model: bool,
}

/// A tool call as its card shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolCard {
    /// The provider's call id: "Show all" and the pager name it, so a
    /// fetch can't pick up another call's output.
    pub call: String,
    pub tool: String,
    /// `T0` … `T3`.
    pub tier: &'static str,
    pub summary: String,
    /// `None` while it runs; else `ok`, `error`, `denied`, `refused`.
    pub status: Option<&'static str>,
    pub result: String,
    /// `result` was cut to [`RESULT_CHARS`].
    pub cut: bool,
    pub diff: Option<FileDiff>,
    /// The button that opens the pager on it: `See all 214 rows` or
    /// `Show full output`.
    pub more: Option<String>,
    /// `12 of 214 rows`, when the card's diff is cut.
    pub rows_note: Option<String>,
    /// Its receipt.
    pub seq: Option<u64>,
    pub undoable: bool,
    pub approved_by: Option<String>,
}

/// The approval card.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Approval {
    /// The request's own number: the answer sends it back.
    pub id: u64,
    pub tool: String,
    pub summary: String,
    pub tier: &'static str,
    /// What the tier means, for the pill's tooltip.
    pub tier_means: &'static str,
    /// Why the policy put it at this tier.
    pub reasons: Vec<String>,
    /// It runs as root.
    pub sudo: bool,
    /// The model's reason for it.
    pub why: Option<String>,
    pub command: Option<String>,
    pub paths: Vec<String>,
    pub preview: Option<FileDiff>,
    /// The button that opens the pager on its whole diff.
    pub see_all: Option<String>,
    /// `400 of 2,000 rows`, when the card's diff is cut.
    pub rows_note: Option<String>,
    /// What the step means in plain words, and code (an AUR package's
    /// PKGBUILD) as code, in the order the card shows them.
    pub details: Vec<DetailBlock>,
    pub undoable: bool,
    /// The verified change it belongs to: the TUI card's `✓ verified
    /// change` block.
    pub verified: Option<Verified>,
    /// What a failure does to it: the TUI card's `↶`/`!` line.
    pub rollback: Rollback,
    /// The safeguard floor: only "yes" typed out, or no.
    pub floor: bool,
    /// "Allow for this request": the verified change's other steps, or
    /// every user-level change until this request is answered.
    pub allow_change: Option<String>,
    pub allow_turn: bool,
    /// "Allow for this session", and what it covers.
    pub allow_session: Option<String>,
    /// The keys a focused card answers (none at the floor but Esc).
    pub keys: Vec<CardKey>,
}

/// A run of an approval's details: one sentence, or lines of code.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DetailBlock {
    /// Code, shown as a code block: cut, never reflowed.
    pub code: bool,
    /// The sentence, or the code's lines joined by newlines.
    pub text: String,
}

/// The verified change an approval belongs to, in the TUI's words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verified {
    /// `Verified change`.
    pub label: String,
    /// `checks`.
    pub checks_label: &'static str,
    pub goal: String,
    pub checks: Vec<String>,
}

/// The approval card's rollback line.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rollback {
    /// `automatic`, `not_this_step`, `copy_kept`, `cant_undo`.
    pub kind: &'static str,
    /// It can be put back (else it's a warning).
    pub safe: bool,
    /// `rolled back automatically if a check fails`, …
    pub text: &'static str,
}

/// sudo is asking.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PasswordAsk {
    /// What sudo said.
    pub prompt: String,
    /// The approved step it's for.
    pub action: String,
    /// Reeve can keep it this many minutes (0: never).
    pub minutes: u64,
}

/// The board's tiles.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct BoardData {
    /// Drafted fixes waiting: (title, severity).
    pub fixes: Vec<(String, &'static str)>,
    /// Open findings, worst first: (title, severity, times seen).
    pub findings: Vec<(String, &'static str, u64)>,
    /// Newest receipts.
    pub receipts: Vec<ReceiptRow>,
    /// Today's spend by role: (role, USD).
    pub roles: Vec<(String, f64)>,
    /// Today's spend per hour.
    pub hours: Vec<f64>,
    /// What changed on the machine in the last day, one line each.
    pub changed: Vec<String>,
    /// The day report's headlines: (tone, text).
    pub headlines: Vec<(&'static str, String)>,
    /// Standing orders: (name, on, when).
    pub orders: Vec<(String, bool, String)>,
    /// Memory notes, newest first: (title, new).
    pub notes: Vec<(String, bool)>,
    /// Notes by layer: facts, runbooks, preferences, baselines.
    pub layers: [usize; 4],
    /// Disks: (mount, used share 0–1).
    pub disks: Vec<(String, f64)>,
    pub swap_used: u64,
    pub swap_total: u64,
    pub temp_c: Option<f32>,
    /// Failed units (`None` until checked).
    pub failed: Option<Vec<String>>,
}

/// A receipt on the board.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReceiptRow {
    pub seq: u64,
    pub title: String,
    pub status: &'static str,
    pub undoable: bool,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Host {
    pub name: String,
    pub os: String,
    pub kernel: String,
    pub cpus: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Vitals {
    pub cpu_pct: Option<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spend {
    pub session_usd: f64,
    pub today_usd: f64,
    pub month_usd: f64,
    /// 0 is off.
    pub daily_cap: f64,
    pub monthly_cap: f64,
}

/// One sidebar entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NavItem {
    /// `chat`, `board`, or the area's id (`needs`, `health`, …).
    pub id: String,
    pub label: String,
    /// A short count or state, such as `2 need you`.
    pub badge: Option<String>,
    /// The badge wants attention (an approval waiting, a fix ready).
    pub alert: bool,
}

/// An area's id, as the window names it.
pub fn tile_id(t: Tile) -> &'static str {
    t.id()
}

/// The screen a sidebar id opens.
pub fn screen_for(id: &str) -> Option<Screen> {
    match id {
        "chat" => Some(Screen::Chat),
        "board" => Some(Screen::Board),
        _ => Tile::ALL
            .into_iter()
            .find(|t| tile_id(*t) == id)
            .map(Screen::Tile),
    }
}

/// A sidebar label: the area's name, capitalized.
fn title(t: Tile) -> String {
    capital(t.label())
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The badge on an area's sidebar item.
fn badge(t: Tile, v: &View) -> (Option<String>, bool) {
    match t {
        Tile::Needs => {
            let n = usize::from(v.approval.is_some()) + reeve_app::board::fixes(v).len();
            if n == 0 {
                (None, false)
            } else {
                (Some(format!("{n} need you")), true)
            }
        }
        Tile::Findings => {
            let n = reeve_app::board::worst_first(v).len();
            ((n > 0).then(|| plural(n, "open", "open")), false)
        }
        Tile::Health => match &v.failed {
            Some(f) if !f.is_empty() => (Some(plural(f.len(), "failed", "failed")), true),
            _ => (None, false),
        },
        Tile::Orders => {
            let on = v.board.orders.iter().filter(|o| o.1).count();
            ((on > 0).then(|| format!("{on} on")), false)
        }
        Tile::Memory => {
            let new = v.board.notes.iter().filter(|n| n.1).count();
            ((new > 0).then(|| format!("{new} new")), false)
        }
        Tile::Activity | Tile::Spend | Tile::Changed => (None, false),
    }
}

/// The window's picture of `v`, with the last [`CHAT_ENTRIES`] of the chat.
pub fn of(v: &View) -> State {
    let mut s = of_chat(v, ChatFrom::Tail);
    with_rows(&mut s, v);
    s
}

/// The pager's rows into `s` (see [`PagerView::rows`]).
pub fn with_rows(s: &mut State, v: &View) {
    if let (Some(p), Some(from)) = (s.pager.as_mut(), v.pager.as_deref()) {
        p.rows = Some(from.page.clone());
    }
}

/// The window's picture of `v`, with the chat from where `from` says,
/// the pager's rows left out.
pub fn of_chat(v: &View, from: ChatFrom) -> State {
    of_at(v, from.first(v.entries.len()))
}

/// The window's picture of `v`, with the chat from entry `first` on.
fn of_at(v: &View, first: usize) -> State {
    let mut nav = vec![
        NavItem {
            id: "chat".into(),
            label: "Chat".into(),
            badge: v.busy.then(|| "working…".to_string()),
            alert: false,
        },
        NavItem {
            id: "board".into(),
            label: "Board".into(),
            badge: None,
            alert: false,
        },
    ];
    for t in Tile::ALL {
        let (badge, alert) = badge(t, v);
        nav.push(NavItem {
            id: tile_id(t).into(),
            label: title(t),
            badge,
            alert,
        });
    }
    let open = match v.screen() {
        _ if matches!(crate::area::of(v), Some(crate::area::Area::Settings(_))) => {
            "settings".to_string()
        }
        _ if matches!(
            v.overlays.first(),
            Some(reeve_app::overlay::Overlay::OrderForm(_))
        ) =>
        {
            "orders".to_string()
        }
        Screen::Board => "board".to_string(),
        Screen::Chat => "chat".to_string(),
        Screen::Tile(t) => tile_id(t).to_string(),
    };
    let skip = v.cpu_hist.len().saturating_sub(CPU_POINTS);
    State {
        blocked: None,
        host: Host {
            name: v.host.hostname.clone(),
            os: v.host.os_pretty.clone(),
            kernel: v.host.kernel.clone(),
            cpus: v.host.cpus,
        },
        vitals: Vitals {
            cpu_pct: v.snap.cpu_pct,
            mem_used: v.snap.mem_used,
            mem_total: v.snap.mem_total,
            uptime_secs: v.snap.uptime_secs,
        },
        cpu_hist: v.cpu_hist.iter().skip(skip).copied().collect(),
        connection: v.connection.clone(),
        model: v.model.clone(),
        ready: v.ready,
        busy: v.busy,
        busy_hinted: v.busy && v.busy_hinted,
        yolo: v.yolo,
        observer_alive: v.observer_alive,
        spend: Spend {
            session_usd: v.session.usd,
            today_usd: v.totals.today.usd,
            month_usd: v.totals.month.usd,
            daily_cap: v.caps.daily,
            monthly_cap: v.caps.monthly,
        },
        nav,
        open,
        chat: chat(v, first),
        chat_earlier: first.min(v.entries.len()),
        battery: v.snap.battery.as_ref().map(|b| {
            let b = reeve_app::vitals::battery(b);
            Battery {
                pct: b.pct,
                charging: b.charging,
                short: b.short,
                long: b.long,
            }
        }),
        streaming: v.streaming,
        approval: v.approval.as_ref().map(|p| approval(p.id, &p.req)),
        password: password(v),
        board: board(v),
        area: crate::area::of(v),
        skills: v.skills.clone(),
        update: v.update.map(|b| match b {
            reeve_core::update::Badge::Available(ver) => format!("↑ {ver}"),
            reeve_core::update::Badge::Restart(ver) => format!("restart for {ver}"),
        }),
        pager: v.pager.as_deref().map(pager),
        ui: ui(&v.appearance),
    }
}

fn pager(p: &reeve_app::pager::Pager) -> PagerView {
    use reeve_app::pager::About;
    PagerView {
        title: p.title.clone(),
        about: match p.about {
            About::Approval(_) => "approval",
            About::Tool(_) => "tool",
        },
        back: match p.about {
            About::Approval(_) => "Back to the request",
            About::Tool(_) => "Close",
        },
        total: p.total,
        top: p.top,
        page: p.serial,
        rows: None,
        position: p.position(),
        query: p.query.clone(),
        hit: p.hit,
        note: p.note.clone(),
    }
}

pub fn tier(t: Tier) -> &'static str {
    match t {
        Tier::T0 => "T0",
        Tier::T1 => "T1",
        Tier::T2 => "T2",
        Tier::T3 => "T3",
    }
}

fn tier_means(t: Tier) -> &'static str {
    match t {
        Tier::T0 => "Looks only: reads, lists and checks.",
        Tier::T1 => "Changes your own files and settings, as you.",
        Tier::T2 => "Changes the system: packages, services, files outside your home, as root.",
        Tier::T3 => {
            "The safeguard floor: changes that could break the machine. Asked every time, never covered by YOLO."
        }
    }
}

pub fn status(s: Status) -> &'static str {
    match s {
        Status::Ok => "ok",
        Status::Error => "error",
        Status::Denied => "denied",
        Status::Refused => "refused",
    }
}

pub fn severity(s: Severity) -> &'static str {
    match s {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Critical => "critical",
    }
}

fn who(s: Speaker) -> &'static str {
    match s {
        Speaker::User => "user",
        Speaker::Reeve => "reeve",
        Speaker::System => "system",
        Speaker::Error => "error",
        Speaker::Tool => "tool",
        Speaker::Reeved => "reeved",
        Speaker::Drafter => "drafter",
    }
}

/// At most `n` characters, cut on a character boundary.
fn cut(s: &str, n: usize) -> String {
    match s.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

/// A diff's rows past what the window shows of it: the pager's button,
/// and how much shows.
fn cut_diff(d: Option<&FileDiff>) -> (Option<String>, Option<String>) {
    use reeve_app::pager::{diff_total, rows_shown, see_all};
    match d {
        Some(d) if diff_total(d) > d.lines.len() => (
            Some(see_all(diff_total(d))),
            Some(rows_shown(d.lines.len(), diff_total(d))),
        ),
        _ => (None, None),
    }
}

fn card(t: &ToolView) -> ToolCard {
    let (see, rows_note) = cut_diff(t.diff.as_ref());
    // Its diff when there's more of it; else what it said, when it said
    // more than the line its card shows.
    let more = see.or_else(|| {
        (t.output.is_some() && t.diff.as_ref().is_none_or(|d| d.lines.is_empty()))
            .then(|| reeve_app::pager::SHOW_OUTPUT.to_string())
    });
    ToolCard {
        call: t.id.clone(),
        more,
        rows_note,
        tool: t.tool.clone(),
        tier: tier(t.tier),
        summary: t.summary.clone(),
        status: t.status.map(status),
        result: cut(&t.result, RESULT_CHARS),
        cut: t.result.chars().nth(RESULT_CHARS).is_some(),
        diff: t.diff.clone(),
        seq: t.seq,
        undoable: t.undoable,
        approved_by: t.approved_by.clone(),
    }
}

fn mark(m: reeve_app::ledger::Mark) -> Option<ChatMark> {
    use reeve_app::ledger::Mark;
    match m {
        Mark::Outside => None,
        Mark::Begin { goal, checks } => Some(ChatMark::Begin { goal, checks }),
        Mark::Inside => Some(ChatMark::Inside),
        Mark::End {
            ok,
            word,
            rest,
            seq,
        } => Some(ChatMark::End {
            ok,
            word,
            rest,
            seq,
        }),
    }
}

fn entry(n: usize, e: &Entry, m: reeve_app::ledger::Mark) -> ChatEntry {
    ChatEntry {
        n,
        who: who(e.who),
        text: e.text.clone(),
        at: e.at.format("%H:%M").to_string(),
        tool: e.tool.as_ref().map(card),
        usd: e.cost.and_then(|c| c.usd),
        round: reeve_app::ledger::round(e).map(|r| Round {
            cost: r.cost,
            tokens: r.tokens,
            session: r.session,
        }),
        mark: mark(m),
        no_model: e.no_model,
    }
}

/// The last `limit` entries. The marks come from the whole chat, so a
/// change opened before the first entry sent still brackets its steps.
fn chat(v: &View, skip: usize) -> Vec<ChatEntry> {
    let marks = reeve_app::ledger::marks(&v.entries);
    v.entries
        .iter()
        .zip(marks)
        .enumerate()
        .skip(skip)
        .map(|(n, (e, m))| entry(n, e, m))
        .collect()
}

/// The whole output of the tool call at chat entry `n`, for "Show all".
/// `call` must name the same call: the chat may have changed (a new
/// session) since the page drew it.
pub fn full_result(v: &View, n: usize, call: &str) -> Result<String, String> {
    v.entries
        .get(n)
        .and_then(|e| e.tool.as_ref())
        .filter(|t| t.id == call)
        .map(|t| t.result.clone())
        .ok_or_else(|| "That output is no longer in this session's chat.".to_string())
}

/// The keys the window's focused card answers. Enter and Tab are left
/// out: on the page they press the focused button and move the focus.
fn card_keys(r: &reeve_core::agent::ApprovalRequest) -> Vec<CardKey> {
    use reeve_app::key::KeyCode;
    let mut out = Vec::new();
    for k in reeve_app::approval::keys(r) {
        let Some(decision) = k.answer.name() else {
            continue;
        };
        for code in k.keys {
            let key = match code {
                KeyCode::Char(c) => c.to_string(),
                KeyCode::Esc => "Escape".to_string(),
                _ => continue,
            };
            out.push(CardKey {
                key,
                decision,
                label: k.label,
            });
        }
    }
    out
}

/// Consecutive code lines as one block; each sentence its own.
fn blocks(details: &[Detail]) -> Vec<DetailBlock> {
    let mut out: Vec<DetailBlock> = Vec::new();
    for d in details {
        match d {
            Detail::Code(line) => match out.last_mut() {
                Some(b) if b.code => {
                    b.text.push('\n');
                    b.text.push_str(line);
                }
                _ => out.push(DetailBlock {
                    code: true,
                    text: line.clone(),
                }),
            },
            Detail::Words(w) => out.push(DetailBlock {
                code: false,
                text: w.clone(),
            }),
        }
    }
    out
}

/// A label, capitalized: `verified change` → `Verified change`.
fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn approval(id: u64, r: &reeve_core::agent::ApprovalRequest) -> Approval {
    let floor = r.tier == Tier::T3;
    let card = safety::Card::of(r);
    let (see_all, rows_note) = cut_diff(r.preview.as_ref());
    Approval {
        see_all,
        rows_note,
        id,
        tool: r.tool.clone(),
        summary: r.summary.clone(),
        tier: tier(r.tier),
        tier_means: tier_means(r.tier),
        reasons: r.reasons.clone(),
        sudo: r.sudo,
        why: r.why.clone(),
        command: r.command.clone(),
        paths: r.paths.clone(),
        preview: r.preview.clone(),
        details: blocks(&card.details),
        undoable: r.undoable,
        verified: card.verified.map(|v| Verified {
            label: capital(safety::VERIFIED_CHANGE),
            checks_label: safety::CHECKS,
            goal: v.goal,
            checks: v.checks,
        }),
        rollback: Rollback {
            kind: card.rollback.id(),
            safe: card.rollback.safe(),
            text: card.rollback.text(),
        },
        floor,
        allow_change: r.txn.as_ref().filter(|_| !floor).map(|t| t.goal.clone()),
        allow_turn: r.can_allow_turn && !floor,
        allow_session: (r.can_allow_session && !floor)
            .then(|| r.session_scope.clone().unwrap_or_default()),
        keys: card_keys(r),
    }
}

fn password(v: &View) -> Option<PasswordAsk> {
    v.overlays.iter().rev().find_map(|o| match o {
        reeve_app::overlay::Overlay::Password(p) => Some(PasswordAsk {
            prompt: p.prompt.clone(),
            action: p.action.clone(),
            minutes: p.minutes,
        }),
        _ => None,
    })
}

fn changed(v: &View) -> Vec<String> {
    let Some(rep) = &v.board.report else {
        return vec![];
    };
    let d = &rep.drift;
    let mut out = Vec::new();
    let pk = d.installed.len() + d.upgraded.len() + d.touched.len();
    if pk > 0 {
        let mut line = plural(pk, "package changed", "packages changed");
        if !d.removed.is_empty() {
            line += &format!(", {} removed", d.removed.len());
        }
        out.push(line);
    }
    if let Some(k) = &d.reboot_for {
        out.push(format!("kernel {k}: reboot to use it"));
    }
    if d.etc_total > 0 {
        let mine = d.etc.iter().filter(|e| e.by_reeve.is_some()).count();
        out.push(format!(
            "{} in /etc, {}",
            plural(d.etc_total, "file", "files"),
            if mine > 0 {
                format!("{mine} by Reeve")
            } else {
                "none by Reeve".into()
            }
        ));
    }
    let units = d.units_enabled.len() + d.units_disabled.len();
    if units > 0 {
        out.push(format!(
            "{} enabled or disabled",
            plural(units, "service", "services")
        ));
    }
    if out.is_empty() {
        out.push("nothing changed".into());
    }
    out
}

fn board(v: &View) -> BoardData {
    use reeve_observer::report::Tone;
    BoardData {
        fixes: reeve_app::board::fixes(v)
            .into_iter()
            .map(|f| (f.title.clone(), severity(f.severity)))
            .collect(),
        findings: reeve_app::board::worst_first(v)
            .into_iter()
            .take(6)
            .map(|f| (f.title.clone(), severity(f.severity), f.count))
            .collect(),
        receipts: v
            .receipts
            .iter()
            .take(6)
            .map(|r| ReceiptRow {
                seq: r.seq,
                title: reeve_app::board::receipt_title(r),
                status: status(r.outcome.status),
                undoable: r.undo.is_some(),
                at: r
                    .ts
                    .with_timezone(&reeve_app::view::offset())
                    .format("%H:%M")
                    .to_string(),
            })
            .collect(),
        roles: v.board.roles.iter().map(|r| (r.0.clone(), r.1)).collect(),
        hours: v.board.hours.clone(),
        changed: changed(v),
        headlines: v
            .board
            .report
            .as_ref()
            .map(|r| {
                r.headlines
                    .iter()
                    .take(4)
                    .map(|h| {
                        let tone = match h.tone {
                            Tone::Bad => "bad",
                            Tone::Warn => "warn",
                            Tone::Info => "info",
                            Tone::Good => "good",
                        };
                        (tone, h.text.clone())
                    })
                    .collect()
            })
            .unwrap_or_default(),
        orders: v.board.orders.clone(),
        notes: v.board.notes.iter().take(6).cloned().collect(),
        layers: v.board.layers,
        disks: v
            .snap
            .disks
            .iter()
            .filter(|d| d.total > 0)
            .map(|d| (d.mount.clone(), d.used as f64 / d.total as f64))
            .collect(),
        swap_used: v.snap.swap_used,
        swap_total: v.snap.swap_total,
        temp_c: v.snap.temp_c,
        failed: v.failed.clone(),
    }
}

/// What the window shows when it can't run Reeve.
pub fn blocked(why: String) -> State {
    let mut s = of(&View::new(reeve_observer::HostInfo::default()));
    s.blocked = Some(why);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_observer::HostInfo;

    #[test]
    fn the_sidebar_is_chat_board_then_every_area() {
        let s = of(&View::new(HostInfo::default()));
        let ids: Vec<&str> = s.nav.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "chat", "board", "needs", "health", "findings", "activity", "spend", "changed",
                "orders", "memory"
            ]
        );
        assert_eq!(s.nav[2].label, "Needs you");
        assert_eq!(s.open, "board", "the board is home");
        assert!(
            s.nav.iter().all(|n| n.badge.is_none()),
            "nothing to count yet"
        );
    }

    #[test]
    fn a_tool_card_offers_its_full_output_or_its_whole_diff() {
        use reeve_core::agent::AgentEvent;
        let dir = tempfile::tempdir().unwrap();
        let mut v = View::new(HostInfo::default());
        let out = reeve_core::paged::keep_text(&dir.path().join("s"), "a\nb\n").unwrap();
        let new: String = (0..900).map(|i| format!("{i}\n")).collect();
        let big = reeve_core::diff::diff_kept("", &new, 400, Some(&dir.path().join("s")));
        let small = reeve_core::diff::diff("a\n", "b\n", 400);
        for (id, diff, output) in [
            ("shell", None, Some(out.clone())),
            ("big", Some(big), Some(out.clone())),
            ("small", Some(small), Some(out)),
            ("quiet", None, None),
        ] {
            v.apply(AgentEvent::ToolStarted {
                id: id.into(),
                tool: "t".into(),
                tier: Tier::T0,
                summary: id.into(),
            });
            v.apply(AgentEvent::ToolFinished {
                id: id.into(),
                status: Status::Ok,
                summary: "ok".into(),
                diff,
                output,
                receipt: None,
            });
        }
        let s = of(&v);
        let more: Vec<(String, Option<String>, Option<String>)> = s
            .chat
            .iter()
            .filter_map(|e| e.tool.as_ref())
            .map(|t| (t.call.clone(), t.more.clone(), t.rows_note.clone()))
            .collect();
        assert_eq!(
            more,
            [
                ("shell".into(), Some("Show full output".into()), None),
                (
                    "big".into(),
                    Some("See all 900 rows".into()),
                    Some("400 of 900 rows".into())
                ),
                ("small".into(), None, None),
                ("quiet".into(), None, None),
            ]
        );
        assert!(s.pager.is_none());
    }

    #[test]
    fn every_sidebar_id_opens_its_screen() {
        for n in of(&View::new(HostInfo::default())).nav {
            let screen = screen_for(&n.id).unwrap_or_else(|| panic!("{} opens nothing", n.id));
            let back = match screen {
                Screen::Board => "board",
                Screen::Chat => "chat",
                Screen::Tile(t) => tile_id(t),
            };
            assert_eq!(back, n.id);
        }
        assert_eq!(screen_for("nowhere"), None);
    }

    #[test]
    fn a_running_turn_and_failed_units_show_on_the_sidebar() {
        let mut v = View::new(HostInfo::default());
        v.busy = true;
        v.failed = Some(vec!["mailsync.service".into()]);
        let s = of(&v);
        assert_eq!(s.nav[0].badge.as_deref(), Some("working…"));
        let health = s.nav.iter().find(|n| n.id == "health").unwrap();
        assert_eq!(health.badge.as_deref(), Some("1 failed"));
        assert!(health.alert);
    }

    #[test]
    fn the_cpu_line_keeps_the_last_minute() {
        let mut v = View::new(HostInfo::default());
        for i in 0..90 {
            v.cpu_hist.push_back(i as f32);
        }
        let s = of(&v);
        assert_eq!(s.cpu_hist.len(), CPU_POINTS);
        assert_eq!(s.cpu_hist[0], 30.0);
        assert_eq!(*s.cpu_hist.last().unwrap(), 89.0);
    }

    /// The page's setup panel leaves out only the no-model note (#26).
    #[test]
    fn the_chat_marks_the_no_model_note() {
        let mut v = View::new(HostInfo::default());
        v.push_no_model("Reeve isn't connected to a model yet. Opening /providers.");
        v.push(Speaker::System, "reeved isn't running.");
        let json = serde_json::to_value(of(&v)).unwrap();
        assert_eq!(json["chat"][0]["no_model"], true);
        assert_eq!(json["chat"][1]["no_model"], false);
    }

    fn asking(txn: bool, undoable: bool) -> reeve_core::agent::ApprovalRequest {
        reeve_core::agent::ApprovalRequest {
            tool: "pkg_install".into(),
            summary: "install htop".into(),
            tier: Tier::T2,
            reasons: vec![],
            sudo: true,
            why: None,
            preview: None,
            undoable,
            can_allow_session: false,
            session_scope: None,
            can_allow_turn: false,
            command: None,
            paths: vec![],
            txn: txn.then(|| reeve_core::txn::TxnBrief {
                goal: "get htop working".into(),
                checks: vec![
                    "htop --version exits 0".into(),
                    "htop.service is active".into(),
                ],
            }),
            details: vec![],
        }
    }

    /// The card's verified-change block, in the TUI's words (#104).
    #[test]
    fn the_card_carries_the_verified_change_and_its_rollback_line() {
        let a = approval(1, &asking(true, true));
        let v = a.verified.as_ref().unwrap();
        assert_eq!(v.label, "Verified change");
        assert_eq!(v.checks_label, "checks");
        assert_eq!(v.goal, "get htop working");
        assert_eq!(
            v.checks,
            ["htop --version exits 0", "htop.service is active"]
        );
        assert_eq!(a.rollback.kind, "automatic");
        assert!(a.rollback.safe);
        assert_eq!(
            a.rollback.text,
            "rolled back automatically if a check fails"
        );
        let a = approval(1, &asking(true, false));
        assert_eq!(a.rollback.kind, "not_this_step");
        assert!(!a.rollback.safe);
        assert_eq!(
            a.rollback.text,
            "this step can't be rolled back if a check fails; the rest can"
        );
        let a = approval(1, &asking(false, true));
        assert!(a.verified.is_none());
        assert_eq!(
            a.rollback.text,
            "a copy is kept: you can undo this from its receipt"
        );
        let a = approval(1, &asking(false, false));
        assert_eq!(
            a.rollback.text,
            "Reeve can't undo this; the receipt records what ran"
        );
    }

    /// Both front ends get the same safety facts from `reeve_app::safety`.
    #[test]
    fn the_window_and_the_terminal_read_one_card() {
        for (t, u) in [(true, true), (true, false), (false, true), (false, false)] {
            let r = asking(t, u);
            let shared = safety::Card::of(&r);
            let a = approval(1, &r);
            assert_eq!(a.rollback.text, shared.rollback.text());
            assert_eq!(a.rollback.safe, shared.rollback.safe());
            assert_eq!(
                a.verified.as_ref().map(|v| (&v.goal, &v.checks)),
                shared.verified.as_ref().map(|v| (&v.goal, &v.checks))
            );
        }
    }

    /// An AUR card's PKGBUILD reaches the page as one code block (#104).
    #[test]
    fn a_pkgbuild_is_one_code_block() {
        let mut r = asking(false, true);
        r.details = reeve_core::pacman::aur_details(
            &[("yay".into(), "pkgname=yay\npkgver=12\n\tmake".into())],
            "paru",
        );
        let a = approval(1, &r);
        let kinds: Vec<bool> = a.details.iter().map(|d| d.code).collect();
        assert_eq!(kinds, [false, false, true]);
        assert!(a.details[0].text.starts_with("AUR:"));
        assert_eq!(a.details[1].text, "── PKGBUILD: yay ──");
        assert_eq!(a.details[2].text, "pkgname=yay\npkgver=12\n    make");
        let json = serde_json::to_value(&a).unwrap();
        assert_eq!(json["details"][2]["code"], true);
        assert_eq!(json["rollback"]["safe"], true);
        // A plain standing order: words only.
        let mut r = asking(false, true);
        r.details = vec!["runs every day at 03:00".into()];
        let a = approval(1, &r);
        assert_eq!(a.details.len(), 1);
        assert!(!a.details[0].code);
    }

    fn tool_entry(id: &str, tool: &str, summary: &str, result: &str) -> Entry {
        Entry {
            who: Speaker::Tool,
            text: String::new(),
            at: reeve_app::view::now(),
            transient: false,
            no_model: false,
            tool: Some(ToolView {
                id: id.into(),
                tool: tool.into(),
                tier: Tier::T1,
                summary: summary.into(),
                status: Some(Status::Ok),
                result: result.into(),
                diff: None,
                output: None,
                seq: Some(3),
                undoable: false,
                approved_by: None,
            }),
            cost: None,
        }
    }

    /// The window is sent the last few hundred entries, says how many came
    /// before, and gets more when it asks ("Load earlier").
    #[test]
    fn the_chat_says_what_came_before_and_sends_more_when_asked() {
        let mut v = View::new(HostInfo::default());
        for i in 0..(CHAT_ENTRIES + 50) {
            v.push(Speaker::User, format!("m{i}"));
        }
        let s = of(&v);
        assert_eq!(s.chat.len(), CHAT_ENTRIES);
        assert_eq!(s.chat_earlier, 50);
        assert_eq!(s.chat[0].n, 50, "each entry knows its place");
        assert_eq!(s.chat[0].text, "m50");
        let from = ChatFrom::Tail.earlier(v.entries.len());
        let more = of_chat(&v, from);
        assert_eq!(more.chat.len(), CHAT_ENTRIES + 50);
        assert_eq!(more.chat_earlier, 0);
        assert_eq!(more.chat[0].n, 0);
    }

    /// What "Load earlier" brought in stays as new entries come: the
    /// window is anchored at the first entry it loaded, not sent a count.
    #[test]
    fn loaded_entries_stay_as_new_ones_come() {
        let mut v = View::new(HostInfo::default());
        for i in 0..(CHAT_ENTRIES + 50) {
            v.push(Speaker::User, format!("m{i}"));
        }
        let from = ChatFrom::Tail.earlier(v.entries.len());
        assert_eq!(from, ChatFrom::Entry(0));
        for i in 0..3 {
            v.push(Speaker::Reeve, format!("new{i}"));
        }
        let s = of_chat(&v, from);
        assert_eq!(s.chat_earlier, 0, "nothing goes back behind the button");
        assert_eq!(s.chat[0].n, 0, "the earliest loaded is still first");
        assert_eq!(s.chat.len(), CHAT_ENTRIES + 53);
        // Without a load, the tail moves on as before.
        let tail = of(&v);
        assert_eq!(tail.chat_earlier, 53);
        assert_eq!(tail.chat.len(), CHAT_ENTRIES);
    }

    /// Each "Load earlier" reaches back another batch from the first entry
    /// shown, and a chat that shrank still shows its end.
    #[test]
    fn each_load_reaches_back_a_batch_from_the_first_shown() {
        let len = CHAT_ENTRIES * 3 + 10;
        let once = ChatFrom::Tail.earlier(len);
        assert_eq!(once, ChatFrom::Entry(CHAT_ENTRIES + 10));
        let twice = once.earlier(len + 5);
        assert_eq!(
            twice,
            ChatFrom::Entry(10),
            "from the first shown, not the end"
        );
        assert_eq!(twice.earlier(len + 9), ChatFrom::Entry(0));
        assert_eq!(ChatFrom::Entry(10).first(len + 100), 10);
        assert_eq!(ChatFrom::Entry(500).first(20), 0, "shrunk: the whole of it");
        assert_eq!(ChatFrom::Tail.first(20), 0);
    }

    /// A long output is cut for the window, and "Show all" fetches the
    /// whole of it, only for the call the page names.
    #[test]
    fn a_cut_output_is_fetched_whole_for_its_own_call_only() {
        let mut v = View::new(HostInfo::default());
        let long = "x".repeat(RESULT_CHARS + 10);
        v.entries
            .push(tool_entry("call-1", "logs_query", "journal", &long));
        v.entries
            .push(tool_entry("call-2", "fs_read", "read", "short"));
        let s = of(&v);
        let t = s.chat[0].tool.as_ref().unwrap();
        assert!(t.cut);
        assert_eq!(t.call, "call-1");
        assert_eq!(
            t.result.chars().count(),
            RESULT_CHARS + 1,
            "the cut and its …"
        );
        assert!(!s.chat[1].tool.as_ref().unwrap().cut);
        assert_eq!(full_result(&v, 0, "call-1").unwrap(), long);
        assert!(
            full_result(&v, 0, "call-2").is_err(),
            "another call's place"
        );
        assert!(full_result(&v, 9, "call-1").is_err(), "gone");
    }

    /// The TUI's ledger detail, in the window: the change's bracket, the
    /// round's tokens and the session's running total.
    #[test]
    fn the_chat_carries_the_ledgers_brackets_and_rounds() {
        let mut v = View::new(HostInfo::default());
        let mut begin = tool_entry(
            "b",
            "change_begin",
            "verified change: fix dns",
            "will check: dig works; resolv ok",
        );
        begin.cost = Some(reeve_app::view::RoundCost {
            usd: Some(0.0123),
            usage: reeve_core::spend::Usage {
                input_tokens: 12_400,
                output_tokens: 310,
                ..Default::default()
            },
            session: 1.5,
        });
        v.entries.push(begin);
        v.entries.push(tool_entry("e", "fs_edit", "edit", ""));
        v.entries.push(tool_entry(
            "c",
            "change_commit",
            "commit",
            "verified: 2 of 2",
        ));
        v.push(Speaker::Reeve, "done");
        let json = serde_json::to_value(of(&v)).unwrap();
        let c = &json["chat"];
        assert_eq!(c[0]["mark"]["kind"], "begin");
        assert_eq!(c[0]["mark"]["goal"], "fix dns");
        assert_eq!(c[0]["mark"]["checks"][1], "resolv ok");
        assert_eq!(c[0]["round"]["tokens"], "12.4k in · 310 out");
        assert_eq!(c[0]["round"]["cost"], "$0.0123");
        assert_eq!(c[0]["round"]["session"], "$1.50");
        assert_eq!(c[1]["mark"]["kind"], "inside");
        assert_eq!(c[2]["mark"]["kind"], "end");
        assert_eq!(c[2]["mark"]["word"], "verified · kept");
        assert_eq!(c[2]["mark"]["rest"], "2 of 2");
        assert!(c[3]["mark"].is_null());
        // Sent only the tail, a step still knows it's inside the change.
        let s = of_at(&v, 1);
        assert_eq!(s.chat_earlier, 1);
        assert_eq!(s.chat[0].mark, Some(ChatMark::Inside));
    }

    #[test]
    fn the_header_shows_the_battery() {
        let mut v = View::new(HostInfo::default());
        assert!(of(&v).battery.is_none());
        v.snap.battery = Some((87, "Charging".into()));
        let b = of(&v).battery.unwrap();
        assert_eq!(b.short, "⚡87%");
        assert_eq!(b.long, "Battery 87%, charging");
        assert!(b.charging);
    }

    /// The focused card's keys come from the shared table: Enter and Tab
    /// stay the page's, and the floor answers no single key.
    #[test]
    fn the_cards_keys_come_from_the_shared_table() {
        let mut r = reeve_core::agent::ApprovalRequest {
            tool: "pkg_install".into(),
            summary: "install htop".into(),
            tier: Tier::T2,
            reasons: vec![],
            sudo: true,
            why: None,
            preview: None,
            undoable: true,
            can_allow_session: false,
            session_scope: None,
            can_allow_turn: true,
            txn: None,
            command: None,
            paths: vec![],
            details: vec![],
        };
        let keys = |r: &reeve_core::agent::ApprovalRequest| -> Vec<(String, &str)> {
            approval(1, r)
                .keys
                .into_iter()
                .map(|k| (k.key, k.decision))
                .collect()
        };
        assert_eq!(
            keys(&r),
            [
                ("y".to_string(), "approve"),
                ("a".to_string(), "allow_turn"),
                ("n".to_string(), "deny"),
                ("Escape".to_string(), "deny"),
            ]
        );
        assert_eq!(
            approval(1, &r).keys[1].label,
            "yes to the rest of this request"
        );
        r.tier = Tier::T3;
        assert_eq!(keys(&r), [("Escape".to_string(), "deny")]);
    }

    #[test]
    fn a_blocked_window_says_why() {
        let s = blocked("Reeve's TUI is already open.".into());
        assert_eq!(s.blocked.as_deref(), Some("Reeve's TUI is already open."));
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["blocked"], "Reeve's TUI is already open.");
        assert!(json["nav"].is_array());
    }
}
