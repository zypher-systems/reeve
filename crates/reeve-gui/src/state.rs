//! What the window is sent: a plain, serializable picture of the shared
//! `View`. The web page draws only this; it never reaches into Reeve.
//! The controller thread sends a new one whenever it differs from the last.

use serde::Serialize;

use reeve_app::view::{Screen, Tile, View};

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
    pub yolo: bool,
    /// reeved has a fresh heartbeat.
    pub observer_alive: bool,
    pub spend: Spend,
    /// The sidebar, in order: chat, board, then the eight areas.
    pub nav: Vec<NavItem>,
    /// Which sidebar item is open (its `id`).
    pub open: String,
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

    #[test]
    fn a_blocked_window_says_why() {
        let s = blocked("Reeve's TUI is already open.".into());
        assert_eq!(s.blocked.as_deref(), Some("Reeve's TUI is already open."));
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["blocked"], "Reeve's TUI is already open.");
        assert!(json["nav"].is_array());
    }
}
