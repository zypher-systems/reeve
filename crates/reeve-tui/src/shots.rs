//! Screens rendered off a terminal, test-only.
//!
//! Every run checks the screens as the design promises they degrade: at
//! 80×24, in 256 colors, 16 colors, none (mono and `NO_COLOR`), with the
//! mouse off, and with reeved not running. Each screen's text is compared
//! with its snapshot in `crates/reeve-tui/snapshots/`; after a change meant
//! to move them, write them again and read the diff:
//!
//! ```sh
//! REEVE_BLESS=1 cargo test -p reeve-tui shots
//! ```
//!
//! For looking at the design, the same screens as colored HTML, only when
//! `REEVE_SHOTS` names an output folder:
//!
//! ```sh
//! REEVE_SHOTS=/tmp/shots REEVE_SHOTS_HOME=~/.reeve cargo test -p reeve-tui shots
//! ```
//!
//! With `REEVE_SHOTS_HOME`, the board and the tiles read that Reeve home
//! (read-only); the chat is a made-up conversation.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::{Color, Modifier};

use reeve_core::agent::AgentEvent;
use reeve_core::policy::Tier;
use reeve_core::receipts::{Receipt, Status};
use reeve_core::spend::{Tally, Usage};
use reeve_observer::{Disk, HostInfo, Snapshot};

use crate::overlay::Overlay;
use crate::theme::Theme;
use crate::view::{Speaker, View};

const W: u16 = 160;
const H: u16 = 46;

fn hex(c: Color, fallback: &str) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Black => "#000000".into(),
        _ => fallback.into(),
    }
}

/// One frame as HTML: a `<pre>` of colored cells.
fn html(v: &View, t: &Theme, title: &str) -> String {
    html_at(v, t, title, W, H)
}

/// One frame of `w`×`h` cells as HTML.
fn html_at(v: &View, t: &Theme, title: &str, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| crate::draw::draw(f, v, t)).unwrap();
    let buf = term.backend().buffer().clone();
    let bg = hex(t.bg, "#151412");
    let fg = hex(t.fg, "#e9e4d8");
    let mut body = String::new();
    for y in 0..h {
        for x in 0..w {
            let c = &buf[(x, y)];
            let mut style = format!("color:{};background:{}", hex(c.fg, &fg), hex(c.bg, &bg));
            if c.modifier.contains(Modifier::BOLD) {
                style.push_str(";font-weight:700");
            }
            if c.modifier.contains(Modifier::ITALIC) {
                style.push_str(";font-style:italic");
            }
            if c.modifier.contains(Modifier::UNDERLINED) {
                style.push_str(";text-decoration:underline");
            }
            if c.modifier.contains(Modifier::CROSSED_OUT) {
                style.push_str(";text-decoration:line-through");
            }
            // Block elements fill the cell in a terminal; a font's glyphs
            // don't fill an 18px line, so draw them as backgrounds.
            let (f, b) = (hex(c.fg, &fg), hex(c.bg, &bg));
            let block = |layer: &str| format!("background:{layer},{b};color:transparent");
            let part =
                |pos: &str, size: &str| format!("linear-gradient({f},{f}) no-repeat {pos}/{size}");
            let fill = match c.symbol() {
                "█" => Some(block(&part("0 0", "100% 100%"))),
                "▀" => Some(block(&part("0 0", "100% 50%"))),
                "▄" => Some(block(&part("0 100%", "100% 50%"))),
                "▖" => Some(block(&part("0 100%", "50% 50%"))),
                "▗" => Some(block(&part("100% 100%", "50% 50%"))),
                "▘" => Some(block(&part("0 0", "50% 50%"))),
                "▝" => Some(block(&part("100% 0", "50% 50%"))),
                s => {
                    let lower = ["▁", "▂", "▃", "▅", "▆", "▇"].iter().position(|x| *x == s);
                    let left = ["▏", "▎", "▍", "▌", "▋", "▊", "▉"]
                        .iter()
                        .position(|x| *x == s);
                    match (lower, left) {
                        (Some(i), _) => {
                            let eighths = [1, 2, 3, 5, 6, 7][i];
                            Some(block(&part(
                                "0 100%",
                                &format!("100% {}%", eighths * 100 / 8),
                            )))
                        }
                        (_, Some(i)) => {
                            Some(block(&part("0 0", &format!("{}% 100%", (i + 1) * 100 / 8))))
                        }
                        _ => None,
                    }
                }
            };
            if let Some(fill) = fill {
                style = fill;
            }
            let sym = match c.symbol() {
                "&" => "&amp;".to_string(),
                "<" => "&lt;".to_string(),
                ">" => "&gt;".to_string(),
                s => s.to_string(),
            };
            let _ = write!(body, "<span style=\"{style}\">{sym}</span>");
        }
        body.push('\n');
    }
    format!(
        "<!doctype html><meta charset=utf-8><title>{title}</title><style>body{{margin:0;background:{bg}}}pre{{margin:0;padding:10px;font:13px/18px 'DejaVu Sans Mono',monospace}}pre span{{display:inline-block;width:8px;height:18px;vertical-align:top;overflow:visible}}</style><pre>{body}</pre>"
    )
}

/// pipes.sh's PKGBUILD from the AUR, for the AUR card.
const AUR_PIPES_PKGBUILD: &str = r##"

# pipes.sh

# Maintainer: Stefans Mezulis <stefans.mezulis@gmail.com>
pkgname=pipes.sh
pkgver=1.3.0
pkgrel=1
pkgdesc='Animated pipes terminal screensaver'
arch=('any')
url='https://github.com/pipeseroni/pipes.sh'
license=('MIT')
groups=()
depends=('bash>=4.0.0')
makedepends=()
optdepends=()
provides=()
conflicts=()
replaces=()
backup=()
options=()
install=
changelog=
source=("https://github.com/pipeseroni/$pkgname/archive/v$pkgver.tar.gz")
noextract=()
sha256sums=('532976dd8dc2d98330c45a8bcb6d7dc19e0b0e30bba8872dcce352361655a426')

package() {
  cd "$pkgname-$pkgver"

  make DESTDIR="$pkgdir/" PREFIX=/usr install

  install -Dm644 -t "$pkgdir/usr/share/doc/$pkgname" LICENSE
  install -Dm644 -t "$pkgdir/usr/share/doc/$pkgname" README.rst
}
"##;

/// Omarchy's Tokyo Night `colors.toml`, as it ships.
const OMARCHY_TOKYO_NIGHT: &str = r##"mode = "dark"

accent = "#7aa2f7"
selection = "#292e42"
muted = "#414868"

background = "#1a1b26"
dark_background = "#13141c"
darker_background = "#0e0e14"
lighter_background = "#24283b"

foreground = "#a9b1d6"
dark_foreground = "#565f89"
light_foreground = "#b4bee6"
bright_foreground = "#c0caf5"

red = "#f7768e"
yellow = "#e0af68"
orange = "#eb927b"
green = "#9ece6a"
cyan = "#449dab"
blue = "#7aa2f7"
magenta = "#ad8ee6"
brown = "#75493d"

bright_red = "#ff7a93"
bright_yellow = "#ff9e64"
bright_green = "#b9f27c"
bright_cyan = "#0db9d7"
bright_blue = "#7da6ff"
bright_magenta = "#bb9af7"
"##;

/// Omarchy's Catppuccin Latte `colors.toml`, as it ships.
const OMARCHY_LATTE: &str = r##"mode = "light"

accent = "#1e66f5"
selection = "#ccd0da"
muted = "#acb0be"

background = "#eff1f5"
dark_background = "#e3e4e8"
darker_background = "#d7d8dc"
lighter_background = "#dce0e8"

foreground = "#4c4f69"
dark_foreground = "#9ca0b0"
light_foreground = "#5c5f77"
bright_foreground = "#4c4f69"

red = "#d20f39"
yellow = "#df8e1d"
orange = "#d84e2b"
green = "#40a02b"
cyan = "#179299"
blue = "#1e66f5"
magenta = "#ea76cb"
brown = "#6c2715"

bright_red = "#d20f39"
bright_yellow = "#df8e1d"
bright_green = "#40a02b"
bright_cyan = "#179299"
bright_blue = "#1e66f5"
bright_magenta = "#ea76cb"
"##;

fn host() -> HostInfo {
    HostInfo {
        hostname: "Nexus".into(),
        os_short: "Fedora 44".into(),
        os_pretty: "Fedora Linux 44".into(),
        kernel: "7.2.6-200.fc44.x86_64".into(),
        cpus: 32,
        ..HostInfo::default()
    }
}

fn base() -> View {
    let mut v = View::new(host());
    v.model = "x-ai/grok-4.7".into();
    v.connection = "openrouter".into();
    v.ready = true;
    v.observer_alive = true;
    v.session_id = "s7".into();
    v.sample(Snapshot {
        uptime_secs: 5 * 86_400 + 14 * 3600,
        cpu_pct: Some(7.0),
        load: [1.2, 1.1, 1.0],
        mem_total: 126 << 30,
        mem_used: 34 << 30,
        swap_total: 8 << 30,
        swap_used: 8 << 30,
        temp_c: Some(33.0),
        net_rx_bps: Some(56_000.0),
        net_tx_bps: Some(83_000.0),
        disks: vec![
            Disk {
                mount: "/".into(),
                fs: "btrfs".into(),
                total: 2 << 40,
                used: 162 << 30,
                avail: 1800 << 30,
            },
            Disk {
                mount: "/boot".into(),
                fs: "ext4".into(),
                total: 4 << 30,
                used: 893 << 20,
                avail: 3 << 30,
            },
            Disk {
                mount: "/home".into(),
                fs: "btrfs".into(),
                total: 4 << 40,
                used: 923 << 30,
                avail: 3100 << 30,
            },
        ],
        ..Snapshot::default()
    });
    for i in 0..240 {
        v.cpu_hist
            .push_back(4.0 + ((i * 7) % 11) as f32 + if i % 53 == 0 { 40.0 } else { 0.0 });
    }
    v.failed = Some(Vec::new());
    v
}

#[allow(clippy::too_many_arguments)]
fn tool(
    v: &mut View,
    id: &str,
    name: &str,
    tier: Tier,
    summary: &str,
    status: Status,
    result: &str,
    seq: u64,
    undo: bool,
) {
    v.apply(AgentEvent::ToolStarted {
        id: id.into(),
        tool: name.into(),
        tier,
        summary: summary.into(),
    });
    let mut r = Receipt::draft("s7", name, Default::default(), tier);
    r.seq = seq;
    r.approved_by = if tier == Tier::T0 {
        "policy".into()
    } else {
        "user".into()
    };
    if undo {
        r.undo = Some(reeve_core::undo::Undo::Files { changes: vec![] });
    }
    v.apply(AgentEvent::ToolFinished {
        id: id.into(),
        status,
        summary: result.into(),
        diff: None,
        output: None,
        receipt: Some(Box::new(r)),
    });
}

fn spend(usd: f64, session: f64, input: u64, output: u64) -> AgentEvent {
    AgentEvent::Spend {
        usd: Some(usd),
        usage: Usage {
            input_tokens: input,
            output_tokens: output,
            ..Usage::default()
        },
        session: Tally {
            usd: session,
            calls: 1,
            ..Tally::default()
        },
        totals: Box::default(),
    }
}

/// The mailsync story, as a ledger.
fn ledger() -> View {
    let mut v = base();
    v.push(
        Speaker::Drafter,
        "drafted a fix for mailsync keeps crashing",
    );
    if let Some(e) = v.entries.last_mut() {
        e.cost = Some(crate::view::RoundCost {
            usd: Some(0.0276),
            usage: Usage::default(),
            session: 0.0,
        });
    }
    v.push(
        Speaker::User,
        "mailsync keeps crashing and swap is full. what's going on?",
    );
    v.apply(AgentEvent::TurnStarted);
    v.apply(AgentEvent::Text("Looking in three places.".into()));
    v.apply(spend(0.0120, 0.0120, 7900, 153));
    tool(
        &mut v,
        "1",
        "logs_query",
        Tier::T0,
        "coredumpctl list mailsync --since -24h",
        Status::Ok,
        "102 dumps",
        81,
        false,
    );
    tool(
        &mut v,
        "2",
        "proc_list",
        Tier::T0,
        "proc_list · by memory",
        Status::Ok,
        "top 20 by memory",
        82,
        false,
    );
    tool(
        &mut v,
        "3",
        "memory_search",
        Tier::T0,
        "memory_search \"mailsync crash\"",
        Status::Ok,
        "1 runbook",
        83,
        false,
    );
    v.apply(AgentEvent::Text("It dumps core **every 15 minutes**, like a timer — 102 times since yesterday. Swap is 99% full while memory sits at 30%, so whatever leaked was pushed out. The drafter's fix restarts it with its cache moved aside; I'll check it held.".into()));
    v.apply(spend(0.0060, 0.0180, 9230, 129));
    v.push(Speaker::Reeved, "mailsync dumped core again (103×)");
    tool(
        &mut v,
        "4",
        "change_begin",
        Tier::T0,
        "verified change: stop mailsync crashing",
        Status::Ok,
        "will check: app-com.getmailspring.service (user) is active; app-com.getmailspring.service logs no errors",
        84,
        false,
    );
    tool(
        &mut v,
        "5",
        "svc_control",
        Tier::T1,
        "stop app-com.getmailspring… (user)",
        Status::Ok,
        "stopped",
        85,
        true,
    );
    v.apply(AgentEvent::ToolStarted {
        id: "6".into(),
        tool: "fs_move".into(),
        tier: Tier::T1,
        summary: "move ~/.config/Mailspring/cache → cache.bak".into(),
    });
    v
}

fn write(dir: &Path, name: &str, page: String) {
    let _ = std::fs::write(dir.join(format!("{name}.html")), page);
}

/// The approval the mailsync story is waiting on.
fn asking() -> crate::view::Pending {
    crate::view::Pending {
        req: reeve_core::agent::ApprovalRequest {
            tool: "fs_move".into(),
            summary: "move ~/.config/Mailspring/cache → cache.bak".into(),
            tier: Tier::T1,
            reasons: vec!["changes your files".into()],
            sudo: false,
            why: Some("a corrupt cache is the likeliest cause of the loop".into()),
            preview: None,
            undoable: true,
            can_allow_session: true,
            session_scope: Some("writes in ~/.config/Mailspring".into()),
            can_allow_turn: true,
            command: None,
            paths: vec![],
            txn: Some(reeve_core::txn::TxnBrief {
                goal: "stop mailsync crashing".into(),
                checks: vec!["app-com.getmailspring.service (user) is active".into()],
            }),
            details: Vec::new(),
        },
        typed: String::new(),
        reason: None,
        id: 0,
    }
}

/// The board's data from a real home, when there is one.
fn fill(v: &mut View, home: Option<&Path>) {
    let Some(home) = home else { return };
    let items = reeve_core::findings::FindingStore::new(home).list();
    v.findings = items
        .into_iter()
        .filter(|f| f.status == reeve_core::findings::FindingStatus::Open)
        .collect();
    v.board = reeve_app::board::read(home, &reeve_core::memory::Memory::new(home));
    v.board.report = Some(Box::new(reeve_observer::report::gather(home, 1)));
    v.totals = reeve_core::ledger::totals(home, crate::view::now());
    v.drafter = Some((0.13, 0.25));
    let mut r = reeve_core::receipts::ReceiptBook::new(home).recent(40);
    r.truncate(40);
    if !r.is_empty() {
        v.receipts = r;
    }
}

/// An AUR install on Arch, asking: the PKGBUILD on the card.
fn aur_asking() -> crate::view::Pending {
    crate::view::Pending {
    req: reeve_core::agent::ApprovalRequest {
        tool: "pkg_install".into(),
        summary: "yay -S --needed --noconfirm --answerclean None --answerdiff None --answeredit None pipes.sh".into(),
        tier: Tier::T2,
        reasons: vec![
            "changes installed packages".into(),
            "may build from the AUR (user-submitted PKGBUILDs Arch doesn't review)".into(),
        ],
        sudo: false,
        why: Some("you asked for the pipes screensaver".into()),
        preview: None,
        undoable: true,
        can_allow_session: false,
        session_scope: None,
        can_allow_turn: false,
        command: None,
        paths: vec![],
        txn: None,
        details: reeve_core::pacman::aur_details(
            &[("pipes.sh".into(), AUR_PIPES_PKGBUILD.into())],
            "yay",
        ),
    },
    typed: String::new(),
    reason: None,
    id: 0,
}
}

/// Does nothing unless `REEVE_SHOTS` names a folder.
#[test]
fn shots() {
    let Some(dir) = std::env::var_os("REEVE_SHOTS").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let home = std::env::var_os("REEVE_SHOTS_HOME").map(PathBuf::from);
    let home = home.as_deref();
    let t = Theme::slate();

    // Home: the board, with an approval asking.
    let mut v = ledger();
    fill(&mut v, home);
    v.approval = Some(asking());
    write(&dir, "0-board", html(&v, &t, "board"));

    // The same, with a newer Reeve out.
    v.update = Some(reeve_core::update::Badge::Available(
        reeve_core::update::Version(0, 5, 0),
    ));
    write(&dir, "0-board-update", html(&v, &t, "board, update out"));
    v.update = None;

    // On Omarchy (theme "auto"): the same board in two of its themes.
    for (name, colors) in [
        ("0c-board-tokyo-night", OMARCHY_TOKYO_NIGHT),
        ("0d-board-catppuccin-latte", OMARCHY_LATTE),
    ] {
        let t = Theme::from_palette(&crate::theme::Palette::parse(colors)).unwrap();
        write(&dir, name, html(&v, &t, name));
    }

    // The two themes added for Appearance, and its picker.
    for name in ["light", "high-contrast"] {
        let t = Theme::named(name, crate::theme::ColorMode::TrueColor);
        write(&dir, &format!("0e-board-{name}"), html(&v, &t, name));
    }
    v.overlays.push(crate::appearance::form(&v));
    write(&dir, "0f-appearance", html(&v, &t, "appearance"));
    v.overlays.pop();

    // An AUR install on Arch: the PKGBUILD on the card, asked every time.
    let mut aur = ledger();
    aur.chat = true;
    aur.approval = Some(aur_asking());
    write(&dir, "5-aur-card", html_at(&aur, &t, "aur card", 120, 60));

    // Skills: the starter three in F8 memory, and one offered by the slash palette.
    let tmp = tempfile::tempdir().unwrap();
    let skills = reeve_core::skills::Skills::new(tmp.path());
    skills.seed_examples_once().unwrap();
    let mut sk = base();
    let mut panel =
        crate::overlay::MemoryPanel::load(&reeve_core::memory::Memory::new(tmp.path()), &skills);
    panel.select_skill("tidy-downloads");
    sk.overlays.push(Overlay::Memory(panel));
    write(&dir, "f8-skills", html(&sk, &t, "skills"));
    let mut pal = ledger();
    pal.chat = true;
    pal.skills = skills
        .load()
        .0
        .into_iter()
        .map(|s| (s.id, s.description))
        .collect();
    pal.input = "/u".into();
    pal.cursor = 2;
    write(
        &dir,
        "1c-palette-skills",
        html(&pal, &t, "palette with skills"),
    );

    // The chat, the approval asking there.
    v.chat = true;
    write(&dir, "1-chat", html(&v, &t, "chat"));

    // The chat after the change was checked.
    let mut v = ledger();
    fill(&mut v, home);
    v.chat = true;
    let mut r = Receipt::draft("s7", "fs_move", Default::default(), Tier::T1);
    r.seq = 86;
    r.approved_by = "user".into();
    v.apply(AgentEvent::ToolFinished {
        id: "6".into(),
        status: Status::Ok,
        summary: "moved".into(),
        diff: None,
        output: None,
        receipt: Some(Box::new(r)),
    });
    tool(
        &mut v,
        "7",
        "svc_control",
        Tier::T1,
        "start app-com.getmailspring… (user)",
        Status::Ok,
        "started",
        87,
        true,
    );
    tool(
        &mut v,
        "8",
        "change_commit",
        Tier::T0,
        "check: stop mailsync crashing",
        Status::Ok,
        "verified: stop mailsync crashing (2 checks passed)",
        88,
        false,
    );
    v.apply(AgentEvent::Text(
        "Fixed and checked: no crash in 20 minutes. Saved as a runbook.".into(),
    ));
    v.apply(spend(0.0082, 0.0262, 10946, 357));
    v.apply(AgentEvent::TurnDone { truncated: false });
    write(&dir, "1b-chat-done", html(&v, &t, "chat"));

    // ⌃K over the board.
    let mut v = ledger();
    fill(&mut v, home);
    let hits = vec![
        crate::overlay::Hit {
            group: "FIX",
            title: "Run the drafted fix: mailsync keeps crashing".into(),
            detail: "verified, in the chat".into(),
            place: "F1 needs you".into(),
            action: crate::overlay::Action::None,
        },
        crate::overlay::Hit {
            group: "SEE",
            title: "mailsync keeps crashing".into(),
            detail: "warning · 103×".into(),
            place: "F3 findings".into(),
            action: crate::overlay::Action::None,
        },
        crate::overlay::Hit {
            group: "GO",
            title: "#81 logs_query coredumpctl list mailsync".into(),
            detail: "102 dumps".into(),
            place: "F4 activity".into(),
            action: crate::overlay::Action::None,
        },
        crate::overlay::Hit {
            group: "KNOW",
            title: "Mailspring crash loop".into(),
            detail: "runbook".into(),
            place: "F8 memory".into(),
            action: crate::overlay::Action::None,
        },
        crate::overlay::Hit {
            group: "KEEP",
            title: "Standing order: restart mailsync when it loops".into(),
            detail: "off".into(),
            place: "F7 orders".into(),
            action: crate::overlay::Action::None,
        },
    ];
    v.overlays
        .push(Overlay::Everything(crate::overlay::EverythingPanel {
            query: "mailsync".into(),
            items: hits,
            sel: 0,
        }));
    write(&dir, "2-search", html(&v, &t, "search"));

    // A board in a smaller terminal.
    let mut v = ledger();
    fill(&mut v, home);
    v.approval = Some(asking());
    write(&dir, "0b-board-100x32", html_at(&v, &t, "board", 100, 32));

    let Some(home) = home else { return };
    let store = reeve_core::findings::FindingStore::new(home);

    // F1 · needs you.
    let mut v = ledger();
    fill(&mut v, Some(home));
    v.approval = Some(asking());
    let mut fixes: Vec<_> = store
        .list()
        .into_iter()
        .filter(|f| f.status == reeve_core::findings::FindingStatus::Open && f.proposal.is_some())
        .collect();
    fixes.sort_by(|a, b| b.severity.cmp(&a.severity));
    v.overlays.push(Overlay::Needs(crate::overlay::NeedsPanel {
        asking: true,
        fixes: fixes.clone(),
        reboot: v
            .board
            .report
            .as_ref()
            .and_then(|r| r.drift.reboot_for.clone()),
        sel: 0,
        scroll: 0,
    }));
    write(&dir, "f1-needs", html(&v, &t, "needs you"));
    if let Some(Overlay::Needs(p)) = v.overlays.first_mut() {
        p.sel = 1;
    }
    write(&dir, "f1b-needs-fix", html(&v, &t, "needs you"));

    // F2 · health, and F6 · what changed.
    let mut v = base();
    fill(&mut v, Some(home));
    let report = v.board.report.clone();
    v.overlays
        .push(Overlay::System(crate::overlay::SystemPanel {
            changed: false,
            days: 1,
            report: report.clone(),
            loading: false,
        }));
    write(&dir, "f2-health", html(&v, &t, "health"));
    v.overlays.clear();
    v.overlays
        .push(Overlay::System(crate::overlay::SystemPanel {
            changed: true,
            days: 1,
            report,
            loading: false,
        }));
    write(&dir, "f6-changed", html(&v, &t, "changed"));

    // F3 · findings.
    let mut v = base();
    fill(&mut v, Some(home));
    let mut p = crate::overlay::FindingsPanel::default();
    p.refresh(store.list());
    if let Some(i) = p.items.iter().position(|f| f.id.contains("mailsync")) {
        p.sel = i;
    }
    v.overlays.push(Overlay::Findings(p));
    write(&dir, "f3-findings", html(&v, &t, "findings"));

    // F4 · activity.
    let mut v = base();
    fill(&mut v, Some(home));
    let items = reeve_core::receipts::ReceiptBook::new(home).recent(500);
    v.overlays
        .push(Overlay::Receipts(crate::overlay::ReceiptsPanel::new(items)));
    write(&dir, "f4-activity", html(&v, &t, "activity"));

    // F5 · spend.
    let mut v = base();
    fill(&mut v, Some(home));
    let records = reeve_core::ledger::since(home, crate::overlay::SpendRange::Day.since());
    let n = reeve_core::ledger::statement(&records).len();
    v.overlays.push(Overlay::Spend(crate::overlay::SpendPanel {
        range: crate::overlay::SpendRange::Day,
        records,
        month: reeve_core::ledger::since(home, crate::overlay::SpendRange::Month.since()),
        sel: n.saturating_sub(1),
        current: String::new(),
        caps: (0.0, 0.0, 0.0, 1.0),
        drafter_cap: Some(0.25),
        note: None,
    }));
    write(&dir, "f5-spend", html(&v, &t, "spend"));

    // F7 · orders, and F8 · memory.
    let mut v = base();
    fill(&mut v, Some(home));
    v.overlays
        .push(Overlay::Orders(crate::overlay::OrdersPanel::load(
            &reeve_core::orders::Orders::new(home),
        )));
    write(&dir, "f7-orders", html(&v, &t, "orders"));
    v.overlays.clear();
    v.overlays
        .push(Overlay::Memory(crate::overlay::MemoryPanel::load(
            &reeve_core::memory::Memory::new(home),
            &reeve_core::skills::Skills::new(home),
        )));
    write(&dir, "f8-memory", html(&v, &t, "memory"));
}

/// Does nothing unless `REEVE_SHOTS_HOME` names a Reeve home.
#[test]
fn everything_with_a_real_home() {
    let Some(home) = std::env::var_os("REEVE_SHOTS_HOME").map(PathBuf::from) else {
        return;
    };
    let mut items = Vec::new();
    for f in reeve_core::findings::FindingStore::new(&home)
        .list()
        .iter()
        .filter(|f| f.is_live())
    {
        items.push(crate::overlay::Hit {
            group: "SEE",
            title: f.title.clone(),
            detail: f.severity.as_str().into(),
            place: "F3 findings".into(),
            action: crate::overlay::Action::None,
        });
    }
    for n in reeve_core::memory::Memory::new(&home).all() {
        items.push(crate::overlay::Hit {
            group: "KNOW",
            title: n.title.clone(),
            detail: "fact".into(),
            place: "F5 memory".into(),
            action: crate::overlay::Action::None,
        });
    }
    for r in reeve_core::receipts::ReceiptBook::new(&home).recent(40) {
        items.push(crate::overlay::Hit {
            group: "GO",
            title: format!("#{} {} {}", r.seq, r.tool, r.target()),
            detail: r.outcome.summary.clone(),
            place: "receipts".into(),
            action: crate::overlay::Action::None,
        });
    }
    for (w, h) in [(150u16, 40u16), (120, 30), (80, 24), (200, 60)] {
        let mut v = base();
        v.overlays
            .push(Overlay::Everything(crate::overlay::EverythingPanel {
                query: String::new(),
                items: items.clone(),
                sel: 0,
            }));
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| crate::draw::draw(f, &v, &Theme::ink()))
            .unwrap();
        let buf = term.backend().buffer().clone();
        let text: String = (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
            .collect();
        println!("{w}x{h}:\n{text}");
    }
}

// ---- The checks every run makes: screens as text, against snapshots ----

/// One frame of `w`×`h` cells.
fn frame(v: &View, t: &Theme, w: u16, h: u16) -> ratatui::buffer::Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| crate::draw::draw(f, v, t)).unwrap();
    term.backend().buffer().clone()
}

/// A frame as plain text, one line a row, trailing blanks dropped. The
/// clock (`HH:MM`, from the wall clock) reads `hh:mm`, so a snapshot holds
/// still whatever the time and zone.
fn text(buf: &ratatui::buffer::Buffer) -> String {
    let a = buf.area;
    let mut out = String::new();
    for y in a.top()..a.bottom() {
        let mut line = String::new();
        let mut x = a.left();
        while x < a.right() {
            let sym = buf[(x, y)].symbol();
            line.push_str(sym);
            // A wide glyph's second cell holds nothing of its own.
            x += (unicode_width::UnicodeWidthStr::width(sym) as u16).max(1);
        }
        out.push_str(mask_clock(line.trim_end()).as_str());
        out.push('\n');
    }
    out
}

/// `12:34` (two digits each side, not part of a longer number) → `hh:mm`.
fn mask_clock(line: &str) -> String {
    let c: Vec<char> = line.chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        let starts = i == 0 || !c[i - 1].is_ascii_digit();
        if starts
            && digit(i)
            && digit(i + 1)
            && c.get(i + 2) == Some(&':')
            && digit(i + 3)
            && digit(i + 4)
            && !digit(i + 5)
        {
            out.push_str("hh:mm");
            i += 5;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

/// Where the snapshots are kept.
fn snapshots() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("snapshots")
}

/// Compare `got` with the snapshot `name`, or write it with `REEVE_BLESS`.
/// A mismatch is added to `failed`, so one run reports every screen.
fn check(name: &str, got: &str, failed: &mut Vec<String>) {
    let path = snapshots().join(format!("{name}.txt"));
    if std::env::var_os("REEVE_BLESS").is_some_and(|v| !v.is_empty()) {
        std::fs::create_dir_all(snapshots()).unwrap();
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = match std::fs::read_to_string(&path) {
        Ok(w) => w,
        Err(e) => {
            failed.push(format!(
                "{name}: no snapshot ({}: {e}); write it with REEVE_BLESS=1",
                path.display()
            ));
            return;
        }
    };
    if want == got {
        return;
    }
    let mut diff = String::new();
    for (i, (w, g)) in want.lines().zip(got.lines()).enumerate() {
        if w != g {
            let _ = writeln!(diff, "  row {i}\n    want |{w}|\n    got  |{g}|");
        }
    }
    let (wn, gn) = (want.lines().count(), got.lines().count());
    if wn != gn {
        let _ = writeln!(diff, "  {wn} rows wanted, {gn} drawn");
    }
    failed.push(format!(
        "{name} differs from {} (REEVE_BLESS=1 to accept):\n{diff}",
        path.display()
    ));
}

fn finish(failed: Vec<String>) {
    assert!(failed.is_empty(), "\n{}", failed.join("\n"));
}

/// The smallest terminal Reeve promises to fit.
const SMALL: (u16, u16) = (80, 24);

/// The board with an approval asking, as a person first sees it.
fn board_asking() -> View {
    let mut v = ledger();
    v.approval = Some(asking());
    v
}

/// The color mode a terminal's environment picks, with `[ui] colors =
/// "auto"`.
fn mode_for(vars: &[(&str, &str)]) -> crate::theme::ColorMode {
    crate::theme::ColorMode::detect("auto", |k| {
        vars.iter()
            .find(|(name, _)| *name == k)
            .map(|(_, v)| (*v).to_string())
    })
}

#[test]
fn every_screen_fits_80x24() {
    let (w, h) = SMALL;
    let t = Theme::slate();
    let mut failed = Vec::new();

    let v = board_asking();
    check("board-80x24", &text(&frame(&v, &t, w, h)), &mut failed);

    let mut chat = board_asking();
    chat.chat = true;
    check("chat-80x24", &text(&frame(&chat, &t, w, h)), &mut failed);

    // Each area over the board, empty as on a new install.
    let tmp = tempfile::tempdir().unwrap();
    let skills = reeve_core::skills::Skills::new(tmp.path());
    let areas: Vec<(&str, Overlay)> = vec![
        (
            "needs",
            Overlay::Needs(crate::overlay::NeedsPanel {
                asking: true,
                fixes: Vec::new(),
                reboot: None,
                sel: 0,
                scroll: 0,
            }),
        ),
        (
            "health",
            Overlay::System(crate::overlay::SystemPanel {
                changed: false,
                days: 1,
                report: None,
                loading: false,
            }),
        ),
        (
            "findings",
            Overlay::Findings(crate::overlay::FindingsPanel::default()),
        ),
        (
            "activity",
            Overlay::Receipts(crate::overlay::ReceiptsPanel::new(Vec::new())),
        ),
        (
            "spend",
            Overlay::Spend(crate::overlay::SpendPanel {
                range: crate::overlay::SpendRange::Day,
                records: Vec::new(),
                month: Vec::new(),
                sel: 0,
                current: String::new(),
                caps: (0.0, 0.0, 0.0, 1.0),
                drafter_cap: None,
                note: None,
            }),
        ),
        (
            "changed",
            Overlay::System(crate::overlay::SystemPanel {
                changed: true,
                days: 1,
                report: None,
                loading: false,
            }),
        ),
        (
            "orders",
            Overlay::Orders(crate::overlay::OrdersPanel::load(
                &reeve_core::orders::Orders::new(tmp.path()),
            )),
        ),
        (
            "memory",
            Overlay::Memory(crate::overlay::MemoryPanel::load(
                &reeve_core::memory::Memory::new(tmp.path()),
                &skills,
            )),
        ),
    ];
    for (name, o) in areas {
        let mut v = ledger();
        v.overlays.push(o);
        check(
            &format!("{name}-80x24"),
            &text(&frame(&v, &t, w, h)),
            &mut failed,
        );
    }

    // A long target just copied: all of it in view, to select by hand.
    let long =
        "/etc/systemd/system/a-rather-long-unit-name-that-will-not-fit.service.d/override.conf";
    let mut rc = Receipt::draft(
        "s",
        "file_write",
        serde_json::json!({ "path": long }),
        Tier::T2,
    );
    rc.seq = 7;
    // Noon UTC: the same day in every zone the clock mask leaves alone.
    rc.ts = "2026-12-01T12:00:00Z".parse().unwrap();
    let mut p = crate::overlay::ReceiptsPanel::new(vec![rc]);
    p.copied = Some(long.into());
    let mut v = ledger();
    v.overlays.push(Overlay::Receipts(p));
    check(
        "activity-copied-80x24",
        &text(&frame(&v, &t, w, h)),
        &mut failed,
    );
    finish(failed);
}

/// The pager at 80x24: a card with a 2,000-row diff, its pager on the
/// first and last page and on a search hit, and a tool's whole output.
#[test]
fn the_pager_fits_80x24() {
    let (w, h) = SMALL;
    let t = Theme::slate();
    let mut failed = Vec::new();
    let tmp = tempfile::tempdir().unwrap();
    let new: String = (0..2000)
        .map(|i| format!("line {i} of the new file\n"))
        .collect();
    let mut v = ledger();
    v.chat = true;
    let mut card = asking();
    card.req.tool = "fs_write".into();
    card.req.summary = "rewrite ~/notes/big.txt".into();
    card.req.txn = None;
    card.req.can_allow_session = false;
    card.req.preview = Some(reeve_core::diff::diff_kept(
        "",
        &new,
        400,
        Some(&tmp.path().join("s")),
    ));
    v.approval = Some(card);
    check("card-diff-80x24", &text(&frame(&v, &t, w, h)), &mut failed);

    let app_pager = reeve_app::pager::Pager::for_approval(v.approval.as_ref().unwrap());
    app_pager.shown.set(16);
    v.pager = Some(Box::new(app_pager));
    check("pager-80x24", &text(&frame(&v, &t, w, h)), &mut failed);
    v.pager.as_mut().unwrap().end();
    check("pager-end-80x24", &text(&frame(&v, &t, w, h)), &mut failed);
    v.pager.as_mut().unwrap().find("line 1234 ", false);
    check(
        "pager-search-80x24",
        &text(&frame(&v, &t, w, h)),
        &mut failed,
    );

    // ⌃O on a tool's output.
    let mut v = ledger();
    v.chat = true;
    let out: String = (0..300)
        .map(|i| {
            format!(
                "Dec 17 10:{:02}:00 nexus mailsync[{i}]: sync pass {i}\n",
                i % 60
            )
        })
        .collect();
    v.apply(AgentEvent::ToolStarted {
        id: "out".into(),
        tool: "shell".into(),
        tier: Tier::T0,
        summary: "journalctl --user -u mailsync -n 300".into(),
    });
    v.apply(AgentEvent::ToolFinished {
        id: "out".into(),
        status: Status::Ok,
        summary: "exit 0 · 0.2s".into(),
        diff: None,
        output: Some(reeve_core::paged::keep_text(&tmp.path().join("s"), &out).unwrap()),
        receipt: None,
    });
    // The turn is over: the composer says how to read it all.
    v.busy = false;
    check(
        "chat-output-80x24",
        &text(&frame(&v, &t, w, h)),
        &mut failed,
    );
    v.pager = reeve_app::pager::Pager::for_tool(
        v.entries
            .iter()
            .rev()
            .find_map(|e| e.tool.as_ref())
            .unwrap(),
    )
    .map(Box::new);
    check(
        "pager-output-80x24",
        &text(&frame(&v, &t, w, h)),
        &mut failed,
    );

    // A one-line command of 600 characters: the card wraps six lines and
    // says v; the pager wraps all of it, so its end can be read.
    let mut v = ledger();
    v.chat = true;
    let long = format!(
        "find ~/.config/Mailspring -type f -name '*.json' {} -print",
        (0..44)
            .map(|i| format!("-not -path '*/c{i:02}/*'"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let long = long[..600.min(long.len())].to_string() + " -print";
    let mut card = asking();
    card.req.tool = "shell".into();
    card.req.summary = long.clone();
    card.req.command = Some(long);
    card.req.txn = None;
    card.req.why = None;
    v.approval = Some(card);
    check("card-long-80x24", &text(&frame(&v, &t, w, h)), &mut failed);
    v.pager = Some(Box::new(reeve_app::pager::Pager::for_approval(
        v.approval.as_ref().unwrap(),
    )));
    check("pager-wrap-80x24", &text(&frame(&v, &t, w, h)), &mut failed);
    finish(failed);
}

#[test]
fn colors_degrade_to_what_the_terminal_has() {
    use crate::theme::ColorMode;
    let (w, h) = SMALL;
    let v = board_asking();
    let mut failed = Vec::new();
    let mut mono = None;
    for (name, vars, want) in [
        ("256", &[("TERM", "xterm-256color")][..], ColorMode::Ansi256),
        ("16", &[("TERM", "xterm")][..], ColorMode::Ansi16),
        ("mono", &[("TERM", "dumb")][..], ColorMode::Mono),
        (
            "no-color",
            &[
                ("NO_COLOR", "1"),
                ("COLORTERM", "truecolor"),
                ("TERM", "xterm-256color"),
            ][..],
            ColorMode::Mono,
        ),
    ] {
        let mode = mode_for(vars);
        assert_eq!(mode, want, "{name}: the mode {vars:?} picks");
        let t = Theme::named("slate", mode);
        let buf = frame(&v, &t, w, h);
        for (i, c) in buf.content.iter().enumerate() {
            let at = (i % w as usize, i / w as usize);
            for (what, color) in [("fg", c.fg), ("bg", c.bg)] {
                let fits = match mode {
                    ColorMode::TrueColor => true,
                    ColorMode::Ansi256 => !matches!(color, Color::Rgb(..)),
                    ColorMode::Ansi16 => !matches!(color, Color::Rgb(..) | Color::Indexed(_)),
                    ColorMode::Mono => color == Color::Reset,
                };
                assert!(
                    fits,
                    "{name}: cell {at:?} {:?} has {what} {color:?}",
                    c.symbol()
                );
            }
        }
        check(&format!("board-80x24-{name}"), &text(&buf), &mut failed);
        if mode == ColorMode::Mono {
            match &mono {
                None => mono = Some(buf),
                Some(m) => assert_eq!(m, &buf, "NO_COLOR draws exactly as mono"),
            }
        }
    }
    finish(failed);
}

#[test]
fn without_reeved_the_board_says_so() {
    let (w, h) = SMALL;
    let mut v = base();
    v.observer_alive = false;
    let got = text(&frame(&v, &Theme::slate(), w, h));
    assert!(
        got.contains("reeved ○"),
        "the pill shows reeved down:\n{got}"
    );
    let mut failed = Vec::new();
    check("board-80x24-no-reeved", &got, &mut failed);
    // And with no color, the hollow mark still tells it apart.
    let mono = text(&frame(
        &v,
        &Theme::named("slate", crate::theme::ColorMode::Mono),
        w,
        h,
    ));
    assert!(mono.contains("reeved ○"), "{mono}");
    finish(failed);
}

#[test]
fn with_the_mouse_off_the_terminal_is_never_asked_for_it() {
    // xterm's mouse reporting modes; crossterm turns on a set of them.
    let mouse_modes = ["?1000h", "?1002h", "?1003h", "?1006h", "?1015h"];
    let has_mouse = |bytes: &[u8]| {
        let s = String::from_utf8_lossy(bytes);
        mouse_modes.iter().any(|m| s.contains(m))
    };
    let mut on = Vec::new();
    crate::run::modes_on(&mut on, true).unwrap();
    assert!(has_mouse(&on), "the check sees the mouse when it's on");
    let mut off = Vec::new();
    crate::run::modes_on(&mut off, false).unwrap();
    assert!(!has_mouse(&off), "{:?}", String::from_utf8_lossy(&off));
    assert!(
        String::from_utf8_lossy(&off).contains("?2004h"),
        "paste is still on"
    );
    let mut back = Vec::new();
    crate::run::modes_off(&mut back, false);
    assert!(
        !String::from_utf8_lossy(&back).contains("?100"),
        "and not turned off either: {:?}",
        String::from_utf8_lossy(&back)
    );
    // Without a mouse every area is a key away, and the screens say which,
    // even at 80×24: the board's tiles, and the strip over the chat.
    let (w, h) = SMALL;
    let board = text(&frame(&board_asking(), &Theme::slate(), w, h));
    for key in ["F1  needs you", "F2  health", "F3  findings"] {
        assert!(board.contains(key), "{key:?} on the board:\n{board}");
    }
    let mut chat = board_asking();
    chat.chat = true;
    let chat = text(&frame(&chat, &Theme::slate(), w, h));
    let strip = chat.lines().nth(1).unwrap_or_default();
    for key in ["F1", "F2", "F3", "F4", "F5"] {
        assert!(strip.contains(key), "{key} over the chat: {strip:?}");
    }
}

/// A reply with a pipe table, in the chat: short delimiters, alignment
/// colons, a pipe inside code, and a column too wide for 80.
fn chat_with_a_table() -> View {
    let mut v = base();
    v.chat = true;
    v.push(Speaker::User, "which units failed this week?");
    v.push(
        Speaker::Reeve,
        "Three units failed; one keeps failing.\n\n\
         | unit | fails | last | why |\n\
         |:-|-:|:-:|-|\n\
         | mailsync.service | 14 | Tue | exits 1: `imap | timeout` after the network comes up late on resume |\n\
         | cups.service | 1 | Mon | socket in use |\n\
         | bluetooth.service | 2 | Sun | firmware not loaded |\n\n\
         mailsync is the one to fix.",
    );
    v
}

#[test]
fn tables_read_at_80_at_200_and_in_16_colors() {
    let mut failed = Vec::new();
    let v = chat_with_a_table();
    let (w, h) = SMALL;
    let small = text(&frame(&v, &Theme::slate(), w, h));
    assert!(small.contains("─┼─"), "{small}");
    check("table-80x24", &small, &mut failed);
    let wide = text(&frame(&v, &Theme::slate(), 200, 30));
    // At 200 every cell is whole on one line, the pipe in code included.
    assert!(
        wide.contains("exits 1: imap | timeout after the network comes up late on resume"),
        "{wide}"
    );
    check("table-200x30", &wide, &mut failed);
    let t16 = Theme::named("slate", crate::theme::ColorMode::Ansi16);
    let buf = frame(&v, &t16, w, h);
    assert!(
        buf.content
            .iter()
            .all(|c| !matches!(c.fg, Color::Rgb(..) | Color::Indexed(_))
                && !matches!(c.bg, Color::Rgb(..) | Color::Indexed(_))),
        "16 colors only"
    );
    check("table-80x24-16", &text(&buf), &mut failed);
    finish(failed);
}

#[test]
fn clocks_are_masked_and_nothing_else() {
    assert_eq!(mask_clock("  12:34 x"), "  hh:mm x");
    assert_eq!(mask_clock("123:45 1:23 12:345"), "123:45 1:23 12:345");
    assert_eq!(mask_clock("at 09:05"), "at hh:mm");
}

/// The safety facts the window shows too (#104): the AUR card's PKGBUILD,
/// a receipt's change, snapshots and chain, and a finding's draft note,
/// drawn in the words `reeve_app::safety` gives both front ends.
#[test]
fn the_safety_facts_read_as_the_shared_words() {
    use reeve_app::safety::{self, Detail, ReceiptFacts, Snapshot as Snap};
    let t = Theme::slate();
    let mut failed = Vec::new();

    // The AUR card: every PKGBUILD line the card has room for, as code.
    let mut aur = ledger();
    aur.chat = true;
    aur.approval = Some(aur_asking());
    let got = text(&frame(&aur, &t, 100, 40));
    let card = safety::Card::of(&aur.approval.as_ref().unwrap().req);
    let code: Vec<&String> = card
        .details
        .iter()
        .filter_map(|d| match d {
            Detail::Code(c) => Some(c),
            Detail::Words(_) => None,
        })
        .collect();
    let name = code.iter().find(|c| c.starts_with("pkgname=")).unwrap();
    assert!(got.contains(&format!("│ {name}")), "{got}");
    check("aur-card-100x40", &got, &mut failed);

    // A receipt from a verified change, with snapper around it.
    let mut r = Receipt::draft(
        "s1",
        "pkg_install",
        serde_json::json!({"packages": ["htop"]}),
        Tier::T2,
    );
    r.seq = 7;
    r.approved_by = "user".into();
    r.reasons = vec!["as root".into()];
    r.txn = Some("tx-20261217-1".into());
    r.prev = "0123456789abcdef0123".into();
    r.hash = "fedcba9876543210fedc".into();
    r.snapshot = Some(reeve_core::snapshots::SnapPair {
        config: "root".into(),
        pre: 12,
        post: Some(13),
    });
    r.undo = None;
    r.outcome.status = Status::Ok;
    r.outcome.summary = "installed htop".into();
    // An hour ago: the list shows a receipt's time within 20 hours and its
    // date after, and a fixed date stops matching the snapshot a day later.
    // On the minute, as the snapshot's `hh:mm:00` has it.
    r.ts = chrono::DurationRound::duration_trunc(
        chrono::Utc::now() - chrono::Duration::hours(1),
        chrono::Duration::minutes(1),
    )
    .unwrap();
    let facts = ReceiptFacts::of(&r);
    let mut v = ledger();
    v.overlays
        .push(Overlay::Receipts(crate::overlay::ReceiptsPanel::new(vec![
            r,
        ])));
    let got = text(&frame(&v, &t, 100, 30));
    assert!(got.contains("snapper root #12..#13"), "{got}");
    assert_eq!(
        facts.snapshot,
        Some(Snap::Taken("snapper root #12..#13".into()))
    );
    for want in [
        facts.txn.clone().unwrap(),
        facts.risk.clone().unwrap(),
        facts.prev_short(),
        facts.hash_short(),
        facts.args.clone(),
    ] {
        assert!(got.contains(&want), "{want} not in\n{got}");
    }
    check("activity-receipt-100x30", &mask_date(&got), &mut failed);

    // A finding the drafter passed over, and why.
    let mut f: reeve_core::findings::Finding = serde_json::from_value(serde_json::json!({
        "id": "unit_failed:mailsync", "severity": "warning",
        "title": "mailsync keeps failing", "detail": "It exited 3 times in an hour.",
        "first_seen": chrono::Utc::now() - chrono::Duration::hours(3),
        "last_seen": chrono::Utc::now() - chrono::Duration::hours(1),
        "count": 3, "status": "open",
    }))
    .unwrap();
    f.draft_note = Some("today's drafting budget is spent".into());
    let note = safety::draft_note(&f).unwrap();
    let mut v = ledger();
    v.overlays
        .push(Overlay::Findings(crate::overlay::FindingsPanel {
            items: vec![f],
            ..Default::default()
        }));
    let got = text(&frame(&v, &t, 100, 30));
    assert!(got.contains(&note), "{note} not in\n{got}");
    assert_eq!(note, "no draft: today's drafting budget is spent");
    check("findings-draft-note-100x30", &mask_ago(&got), &mut failed);
    finish(failed);
}

/// A receipt's date line (`Thu 17 Dec`, in the local zone) → `ddd dd mmm`.
fn mask_date(s: &str) -> String {
    s.lines()
        .map(|l| {
            let c: Vec<char> = l.chars().collect();
            match l.find("hh:mm:") {
                Some(b) => {
                    let at = l[..b].chars().count();
                    let start = at.saturating_sub(11);
                    let mut out: String = c[..start].iter().collect();
                    out.push_str("ddd dd mmm ");
                    out.extend(c[at..].iter());
                    out
                }
                None => l.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// How long ago a finding was seen changes with the clock: `… ago` → `N ago`.
fn mask_ago(s: &str) -> String {
    let mut out = String::new();
    for l in s.lines() {
        let mut words: Vec<String> = l.split(' ').map(str::to_string).collect();
        for i in 1..words.len() {
            if words[i].starts_with("ago") {
                words[i - 1] = "N".into();
            }
        }
        out.push_str(&words.join(" "));
        out.push('\n');
    }
    out
}
/// `/help` at 80×24: it opens at the section for the screen it was opened
/// on, scrolls a line at a time to the very end (the last command) and no
/// further, and only esc or `?` closes it.
#[test]
fn help_scrolls_to_the_end_at_80x24() {
    use crate::overlay::HelpPanel;
    use crate::view::{Screen, Tile};
    use reeve_app::key::{KeyCode, KeyEvent};
    let (w, h) = SMALL;
    let t = Theme::slate();
    let mut failed = Vec::new();
    let key = |o: &mut Overlay, c| o.on_key(KeyEvent::from(c));

    // Opened on the board: the top, the keys that work everywhere.
    let mut v = ledger();
    v.overlays
        .push(Overlay::Help(HelpPanel::new(Some(Screen::Board))));
    let got = text(&frame(&v, &t, w, h));
    assert!(got.contains("Everywhere"), "{got}");
    assert!(got.contains("F1…F8"), "{got}");
    check("help-80x24", &got, &mut failed);

    // Opened on F3: the findings' own keys first.
    let mut v = ledger();
    v.overlays
        .push(Overlay::Help(HelpPanel::new(Some(Screen::Tile(
            Tile::Findings,
        )))));
    let got = text(&frame(&v, &t, w, h));
    let first = got
        .lines()
        .find(|l| l.contains("F3 findings"))
        .expect("the findings' heading");
    let above = got.lines().position(|l| l == first).unwrap();
    assert!(above <= 3, "at the top of the panel:\n{got}");
    check("help-findings-80x24", &got, &mut failed);

    // Down, line by line, to the end: every command shows, then it stops.
    let mut v = ledger();
    v.overlays.push(Overlay::Help(HelpPanel::new(None)));
    let mut seen = String::new();
    let mut last = String::new();
    for _ in 0..400 {
        let got = text(&frame(&v, &t, w, h));
        seen.push_str(&got);
        if got == last {
            break;
        }
        last = got;
        let o = v.overlays.last_mut().unwrap();
        assert_eq!(key(o, KeyCode::Down), crate::overlay::Action::None);
    }
    assert!(
        last.contains("/quit"),
        "the last command at the end:\n{last}"
    );
    assert!(last.contains("end"), "and says it's the end:\n{last}");
    for c in crate::overlay::COMMANDS {
        assert!(seen.contains(c.name), "{} scrolled past", c.name);
    }
    for s in reeve_app::help::SECTIONS {
        assert!(
            s.keys.iter().all(|k| k.tui.is_empty()) || seen.contains(s.title),
            "{} scrolled past",
            s.title
        );
    }
    check("help-end-80x24", &last, &mut failed);
    // Past the end there is nothing more: down leaves it where it is, and
    // up moves at once (nothing to scroll back through first).
    let Some(Overlay::Help(p)) = v.overlays.last() else {
        panic!("help")
    };
    let end = p.top;
    assert_eq!(Some(end), p.last_top.get());
    let o = v.overlays.last_mut().unwrap();
    key(o, KeyCode::Down);
    key(o, KeyCode::End);
    key(o, KeyCode::Up);
    let Some(Overlay::Help(p)) = v.overlays.last() else {
        panic!("help")
    };
    assert_eq!(p.top, end - 1);

    // Only esc and ? close it; letters, enter, F-keys scroll or do nothing.
    let o = v.overlays.last_mut().unwrap();
    for c in [
        KeyCode::Char('x'),
        KeyCode::Enter,
        KeyCode::Char(' '),
        KeyCode::Tab,
        KeyCode::BackTab,
        KeyCode::F(3),
    ] {
        assert_eq!(key(o, c), crate::overlay::Action::None, "{c:?}");
    }
    assert_eq!(key(o, KeyCode::Char('?')), crate::overlay::Action::Close);
    assert_eq!(key(o, KeyCode::Esc), crate::overlay::Action::Close);
    finish(failed);
}

/// `/settings` at 80×24 and 100×30: a section's rows, a value being
/// typed, a refusal, and the question a raised cap asks.
#[test]
fn settings_fit_80x24() {
    use reeve_app::settings::{Cap, Confirm, Section, SettingsPanel, fields};
    let t = Theme::slate();
    let mut failed = Vec::new();
    let mut cfg = reeve_core::config::Config::default();
    cfg.spend.daily_usd = 5.0;
    cfg.observer.disk_warn_mounts.insert("/home".into(), 0.95);
    cfg.pricing.insert(
        "my/model".into(),
        reeve_core::config::PriceOverride {
            input_per_million: Some(0.5),
            output_per_million: Some(1.5),
            ..Default::default()
        },
    );
    let shot = |name: &str, p: SettingsPanel, (w, h): (u16, u16), failed: &mut Vec<String>| {
        let mut v = base();
        v.overlays.push(Overlay::Settings(Box::new(p)));
        check(name, &text(&frame(&v, &t, w, h)), failed);
    };
    // As /settings opens: Appearance's picker is one of its sections.
    let fresh = || SettingsPanel::new(fields(&cfg)).with_appearance(&base().appearance);

    shot("settings-connections-80x24", fresh(), SMALL, &mut failed);

    let mut p = fresh();
    p.show(Section::Spend);
    p.row = 1;
    p.confirm = Some(Confirm::Raise {
        key: "spend.daily_usd".into(),
        value: "20".into(),
        cap: Cap::Daily,
        from: 5.0,
        to: 20.0,
        today: 1.25,
        month: 9.5,
        session: 0.1,
    });
    shot("settings-raise-80x24", p, SMALL, &mut failed);

    let mut p = fresh();
    p.show(Section::Observer);
    p.row = 5;
    p.edit = Some("/var 9".into());
    p.note = Some(Err("the disk warning must be between 50 and 99 %".into()));
    shot("settings-observer-100x30", p, (100, 30), &mut failed);

    let mut p = fresh();
    p.show(Section::Observer);
    p.row = 9;
    shot("settings-observer-scrolled-80x24", p, SMALL, &mut failed);
    finish(failed);
}

/// Where `s` is drawn in `buf`, cell by cell (one char a cell).
fn find_in(buf: &ratatui::buffer::Buffer, s: &str) -> Option<(u16, u16)> {
    let a = buf.area;
    let want: Vec<String> = s.chars().map(String::from).collect();
    for y in a.top()..a.bottom() {
        for x in a.left()..a.right().saturating_sub(want.len() as u16 - 1) {
            if want
                .iter()
                .enumerate()
                .all(|(i, c)| buf[(x + i as u16, y)].symbol() == c)
            {
                return Some((x, y));
            }
        }
    }
    None
}

/// The sections the first snapshots left out, and /settings with its
/// Appearance section in the 16 colors, in high contrast and with no color
/// at all: it fits 80×24 in each, and the lit tab reads in each (its ink is
/// its own on the terminal's ground, or reverse video in mono).
#[test]
fn settings_fit_80x24_in_every_section_and_every_color_mode() {
    use crate::theme::ColorMode;
    use reeve_app::settings::{Section, SettingsPanel, fields};
    let mut failed = Vec::new();
    let cfg = reeve_core::config::Config::default();
    let panel = |s: Section| {
        let mut p = SettingsPanel::new(fields(&cfg)).with_appearance(&base().appearance);
        p.show(s);
        p
    };
    let draw = |p: SettingsPanel, t: &Theme| {
        let mut v = base();
        v.overlays.push(Overlay::Settings(Box::new(p)));
        frame(&v, t, SMALL.0, SMALL.1)
    };
    let slate = Theme::slate();
    for (s, name) in [
        (Section::Approvals, "approvals"),
        (Section::Privacy, "privacy"),
        (Section::Updates, "updates"),
    ] {
        let buf = draw(panel(s), &slate);
        check(&format!("settings-{name}-80x24"), &text(&buf), &mut failed);
    }
    for (theme, mode, tag) in [
        ("slate", ColorMode::Ansi16, "16"),
        ("high-contrast", ColorMode::TrueColor, "high-contrast"),
        ("high-contrast", ColorMode::Mono, "mono"),
    ] {
        let t = Theme::named(theme, mode);
        for (s, name, title) in [
            (Section::Spend, "spend", "Spend"),
            (Section::Appearance, "appearance", "Appearance"),
        ] {
            let buf = draw(panel(s), &t);
            for c in buf.content.iter() {
                assert!(
                    !matches!(c.fg, Color::Rgb(..) | Color::Indexed(_))
                        && !matches!(c.bg, Color::Rgb(..) | Color::Indexed(_)),
                    "{tag}: 16 colors at most"
                );
            }
            let (x, y) = find_in(&buf, title).unwrap_or_else(|| panic!("{tag}: {title}'s tab"));
            let lit = &buf[(x, y)];
            if mode == ColorMode::Mono {
                assert!(lit.modifier.contains(Modifier::REVERSED), "{tag}: {lit:?}");
            } else {
                assert!(
                    lit.bg != Color::Reset && matches!(lit.fg, Color::Black | Color::White),
                    "{tag} {title}: the lit tab has its own ink: {lit:?}"
                );
            }
            check(
                &format!("settings-{name}-80x24-{tag}"),
                &text(&buf),
                &mut failed,
            );
        }
    }
    finish(failed);
}

#[test]
fn appearance_fits_80x24() {
    let (w, h) = SMALL;
    let mut v = board_asking();
    v.overlays.push(crate::appearance::form(&v));
    let mut failed = Vec::new();
    let got = text(&frame(&v, &Theme::slate(), w, h));
    for t in reeve_app::ui::THEMES {
        assert!(got.contains(t.label), "{} is listed:\n{got}", t.label);
    }
    assert!(got.contains("animate  on"), "{got}");
    check("appearance-80x24", &got, &mut failed);
    finish(failed);
}

/// A dozen themes of one's own and a fallback note: the list scrolls, and
/// the toggles and the hints stay on the panel.
#[test]
fn appearance_with_many_themes_fits_80x24() {
    let (w, h) = SMALL;
    let mut v = board_asking();
    for c in 'a'..='l' {
        v.appearance.choices.push(reeve_app::ui::Choice {
            id: format!("custom:{c}"),
            label: format!("theme-{c}"),
            about: format!("~/.reeve/themes/{c}.toml"),
            look: reeve_app::ui::Look::Auto,
        });
    }
    v.appearance.note = Some("theme \"neon\" isn't one Reeve knows, so it shows as auto".into());
    v.overlays.push(crate::appearance::form(&v));
    crate::appearance::picker(&mut v).sel = 12;
    let mut failed = Vec::new();
    let got = text(&frame(&v, &Theme::slate(), w, h));
    for want in [
        "neon",
        "theme-f",
        "more",
        "mouse  on",
        "animate  on",
        " esc ",
    ] {
        assert!(got.contains(want), "{want}:\n{got}");
    }
    check("appearance-many-80x24", &got, &mut failed);
    finish(failed);
}

#[test]
fn high_contrast_uses_the_16_colors_with_weight_and_reads_in_mono() {
    use crate::theme::ColorMode;
    let (w, h) = SMALL;
    let v = board_asking();
    let hc = Theme::named("high-contrast", ColorMode::TrueColor);
    let buf = frame(&v, &hc, w, h);
    let mut bold = 0;
    for c in &buf.content {
        for color in [c.fg, c.bg] {
            assert!(
                !matches!(
                    color,
                    Color::Rgb(..) | Color::Indexed(_) | Color::DarkGray | Color::Gray
                ),
                "{:?} has {color:?}: only the strong 16, no grays",
                c.symbol()
            );
        }
        bold += usize::from(c.modifier.contains(Modifier::BOLD));
    }
    assert!(bold > 20, "emphasis is weight: {bold} bold cells");
    // With no color, the same words in the same weight.
    let mono = frame(&v, &Theme::named("high-contrast", ColorMode::Mono), w, h);
    assert_eq!(text(&mono), text(&buf));
    for (a, b) in mono.content.iter().zip(&buf.content) {
        assert_eq!(a.modifier, b.modifier, "{:?}", a.symbol());
    }
}
