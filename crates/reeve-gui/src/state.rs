//! What the window is sent: a plain, serializable picture of the shared
//! `View`. The web page draws only this; it never reaches into Reeve.
//! The controller thread sends a new one whenever it differs from the last.

use serde::Serialize;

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
    /// The conversation, oldest first (the last [`CHAT_ENTRIES`]).
    pub chat: Vec<ChatEntry>,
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
    /// Rows from `top`, at most [`reeve_app::pager::CHUNK`].
    pub rows: Vec<reeve_app::pager::Row>,
    /// `rows 1–500 of 2,000`.
    pub position: String,
    pub query: String,
    /// The row the search found.
    pub hit: Option<usize>,
    pub note: Option<String>,
}

/// How much of the conversation the window is sent.
pub const CHAT_ENTRIES: usize = 300;
/// A tool's output, cut to this many characters for the window.
const RESULT_CHARS: usize = 4000;

/// One message or tool call in the chat.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatEntry {
    /// `user`, `reeve`, `system`, `error`, `tool`, `reeved`, `drafter`.
    pub who: &'static str,
    pub text: String,
    /// `14:05`.
    pub at: String,
    pub tool: Option<ToolCard>,
    /// What this round cost, USD.
    pub usd: Option<f64>,
    /// The note that no model is connected: the setup panel stands in for
    /// it, and every other system line still shows.
    pub no_model: bool,
}

/// A tool call as its card shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolCard {
    pub tool: String,
    /// `T0` … `T3`.
    pub tier: &'static str,
    pub summary: String,
    /// `None` while it runs; else `ok`, `error`, `denied`, `refused`.
    pub status: Option<&'static str>,
    pub result: String,
    pub diff: Option<FileDiff>,
    /// The call's id, for the pager.
    pub id: String,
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
    pub details: Vec<String>,
    pub undoable: bool,
    /// The safeguard floor: only "yes" typed out, or no.
    pub floor: bool,
    /// "Allow for this request": the verified change's other steps, or
    /// every user-level change until this request is answered.
    pub allow_change: Option<String>,
    pub allow_turn: bool,
    /// "Allow for this session", and what it covers.
    pub allow_session: Option<String>,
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
    match t {
        Tile::Needs => "needs",
        Tile::Health => "health",
        Tile::Findings => "findings",
        Tile::Activity => "activity",
        Tile::Spend => "spend",
        Tile::Changed => "changed",
        Tile::Orders => "orders",
        Tile::Memory => "memory",
    }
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
    let l = t.label();
    let mut c = l.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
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

/// The window's picture of `v`.
pub fn of(v: &View) -> State {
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
        chat: chat(v),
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
        rows: p.page.clone(),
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
        id: t.id.clone(),
        more,
        rows_note,
        tool: t.tool.clone(),
        tier: tier(t.tier),
        summary: t.summary.clone(),
        status: t.status.map(status),
        result: cut(&t.result, RESULT_CHARS),
        diff: t.diff.clone(),
        seq: t.seq,
        undoable: t.undoable,
        approved_by: t.approved_by.clone(),
    }
}

fn entry(e: &Entry) -> ChatEntry {
    ChatEntry {
        who: who(e.who),
        text: e.text.clone(),
        at: e.at.format("%H:%M").to_string(),
        tool: e.tool.as_ref().map(card),
        usd: e.cost.and_then(|c| c.usd),
        no_model: e.no_model,
    }
}

fn chat(v: &View) -> Vec<ChatEntry> {
    let skip = v.entries.len().saturating_sub(CHAT_ENTRIES);
    v.entries.iter().skip(skip).map(entry).collect()
}

fn approval(id: u64, r: &reeve_core::agent::ApprovalRequest) -> Approval {
    let floor = r.tier == Tier::T3;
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
        details: r.details.clone(),
        undoable: r.undoable,
        floor,
        allow_change: r.txn.as_ref().filter(|_| !floor).map(|t| t.goal.clone()),
        allow_turn: r.can_allow_turn && !floor,
        allow_session: (r.can_allow_session && !floor)
            .then(|| r.session_scope.clone().unwrap_or_default()),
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
            .map(|t| (t.id.clone(), t.more.clone(), t.rows_note.clone()))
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

    #[test]
    fn a_blocked_window_says_why() {
        let s = blocked("Reeve's TUI is already open.".into());
        assert_eq!(s.blocked.as_deref(), Some("Reeve's TUI is already open."));
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["blocked"], "Reeve's TUI is already open.");
        assert!(json["nav"].is_array());
    }
}
