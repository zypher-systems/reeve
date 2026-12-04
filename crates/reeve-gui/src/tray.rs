//! `reeve-gui tray`: Reeve's icon in the desktop's tray, for as long as
//! reeved runs. Its user unit (`reeve-tray.service`) is part of
//! `reeved.service`: it starts with reeved and stops with it, and stopping
//! the icon never stops reeved.
//!
//! The icon is a StatusNotifierItem over the session bus (KDE, waybar,
//! XFCE, Cinnamon, and GNOME with the AppIndicator extension), so this
//! mode needs neither GTK nor a display: before the desktop's tray is up,
//! it waits for it. It reads what it shows from the files reeved and the
//! front ends already keep (the heartbeat, the findings, the front-end
//! lock's holder line) and can do nothing but open a front end or hide
//! itself.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::LazyLock;
use std::sync::mpsc;
use std::time::Duration;

use ksni::blocking::TrayMethods;
use ksni::menu::StandardItem;
use ksni::{Category, Icon, MenuItem, Status, ToolTip};

use reeve_app::frontlock::{self, Front};
use reeve_core::config;
use reeve_core::findings::{FindingStore, ObserverStatus};

/// How often the icon looks again.
const EVERY: Duration = Duration::from_secs(3);

/// What the icon shows: read from Reeve's files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// reeved's heartbeat is fresh.
    pub alive: bool,
    /// Drafted fixes waiting (the window's "Needs you", less an approval,
    /// which only an open front end has).
    pub needs: usize,
    /// The front end that's open, if any.
    pub front: Option<Front>,
}

impl Snapshot {
    /// Look now.
    pub fn read(home: &Path) -> Self {
        let now = chrono::Utc::now();
        Self {
            alive: ObserverStatus::load(home).is_some_and(|s| s.alive(now)),
            needs: reeve_app::controller::live_fixes(&FindingStore::new(home)).len(),
            front: frontlock::holder(home),
        }
    }

    /// The tooltip: the line, or where Reeve is open in a terminal.
    pub fn tooltip(&self) -> String {
        if self.front == Some(Front::Tui) {
            format!("{} · open in a terminal", self.line())
        } else {
            self.line()
        }
    }

    /// One line for the menu and the tooltip.
    pub fn line(&self) -> String {
        match (self.needs, self.alive) {
            (0, true) => "Watching this machine".into(),
            (0, false) => "Waiting for reeved…".into(),
            (1, _) => "1 fix needs you".into(),
            (n, _) => format!("{n} fixes need you"),
        }
    }
}

/// What a menu item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Open the window, or bring it forward, on this area (`None`: where
    /// it was).
    Window(Option<&'static str>),
    /// Open the TUI in a terminal.
    Terminal,
    /// Turn the icon off.
    Hide,
}

/// One menu row, before it becomes a D-Bus menu item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Item { label: String, act: Option<Act> },
    Separator,
}

fn item(label: impl Into<String>, act: Option<Act>) -> Row {
    Row::Item {
        label: label.into(),
        act,
    }
}

/// The menu, for this snapshot. Never offers to start a second front end:
/// with the window open, both ways in bring it forward; with the TUI
/// open, neither is offered and the menu says where Reeve is.
pub fn menu(s: &Snapshot, terminal: Option<&str>, problem: Option<&str>) -> Vec<Row> {
    let mut rows = vec![if s.needs > 0 && s.front != Some(Front::Tui) {
        item(s.line(), Some(Act::Window(Some("needs"))))
    } else {
        item(s.line(), None)
    }];
    if let Some(p) = problem {
        rows.push(item(p, None));
    }
    rows.push(Row::Separator);
    match s.front {
        Some(Front::Tui) => rows.push(item("Reeve is open in a terminal", None)),
        Some(Front::Gui) => {
            rows.push(item("Show Reeve", Some(Act::Window(None))));
            rows.push(item("Reeve's window is open", None));
        }
        None => {
            rows.push(item("Open Reeve", Some(Act::Window(None))));
            rows.push(match terminal {
                Some(_) => item("Open in terminal", Some(Act::Terminal)),
                None => item("Open in terminal (no terminal found)", None),
            });
        }
    }
    rows.push(Row::Separator);
    rows.push(item("Hide this icon", Some(Act::Hide)));
    rows
}

// ── the icon ────────────────────────────────────────────────────────────────

/// PNG → the ARGB32, network byte order, that the tray wants.
fn icon(png: &[u8]) -> Option<Icon> {
    let mut dec = png::Decoder::new(png);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba {
        return None;
    }
    let mut data = buf[..info.buffer_size()].to_vec();
    for px in data.chunks_exact_mut(4) {
        px.rotate_right(1);
    }
    Some(Icon {
        width: i32::try_from(info.width).ok()?,
        height: i32::try_from(info.height).ok()?,
        data,
    })
}

static ICONS: LazyLock<Vec<Icon>> = LazyLock::new(|| {
    [
        &include_bytes!("../icons/tray-22.png")[..],
        include_bytes!("../icons/tray-32.png"),
        include_bytes!("../icons/tray-48.png"),
        include_bytes!("../icons/tray-64.png"),
    ]
    .into_iter()
    .filter_map(icon)
    .collect()
});

static ATTENTION: LazyLock<Vec<Icon>> = LazyLock::new(|| {
    [
        &include_bytes!("../icons/tray-22-attention.png")[..],
        include_bytes!("../icons/tray-32-attention.png"),
        include_bytes!("../icons/tray-48-attention.png"),
        include_bytes!("../icons/tray-64-attention.png"),
    ]
    .into_iter()
    .filter_map(icon)
    .collect()
});

struct ReeveTray {
    home: PathBuf,
    snap: Snapshot,
    terminal: Option<Vec<OsString>>,
    /// The last thing that went wrong opening a front end.
    problem: Option<String>,
    quit: mpsc::Sender<()>,
}

impl ReeveTray {
    fn act(&mut self, a: Act) {
        self.problem = None;
        let result = match a {
            Act::Window(area) => open_window(area),
            Act::Terminal => match &self.terminal {
                Some(t) => launch(t),
                None => {
                    Err("no terminal found: set $TERMINAL, or install xdg-terminal-exec".into())
                }
            },
            Act::Hide => {
                match reeve_core::settings::Settings::modify(&self.home, |s| s.tray = Some(false)) {
                    Ok(_) => {
                        let _ = self.quit.send(());
                        Ok(())
                    }
                    Err(e) => Err(format!("couldn't turn the icon off: {e}")),
                }
            }
        };
        if let Err(why) = result {
            eprintln!("reeve-gui tray: {why}");
            self.problem = Some(why);
        }
    }
}

impl ksni::Tray for ReeveTray {
    fn id(&self) -> String {
        "systems.zypher.reeve".into()
    }

    fn title(&self) -> String {
        "Reeve".into()
    }

    fn category(&self) -> Category {
        Category::SystemServices
    }

    fn status(&self) -> Status {
        if self.snap.needs > 0 {
            Status::NeedsAttention
        } else {
            Status::Active
        }
    }

    fn icon_name(&self) -> String {
        // Hosts that prefer a themed icon find the window's, installed with
        // it; the pixmaps below are for the rest.
        "systems.zypher.reeve".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        if self.snap.needs > 0 {
            ATTENTION.clone()
        } else {
            ICONS.clone()
        }
    }

    fn attention_icon_pixmap(&self) -> Vec<Icon> {
        ATTENTION.clone()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Reeve".into(),
            description: self.problem.clone().unwrap_or_else(|| self.snap.tooltip()),
            ..ToolTip::default()
        }
    }

    /// A click on the icon: the window, on Needs you when something does.
    /// With the TUI open, nothing: the tooltip and menu already say where
    /// Reeve is.
    fn activate(&mut self, _x: i32, _y: i32) {
        if self.snap.front != Some(Front::Tui) {
            self.act(Act::Window((self.snap.needs > 0).then_some("needs")));
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let term = self
            .terminal
            .as_ref()
            .map(|t| t[0].to_string_lossy().into_owned());
        menu(&self.snap, term.as_deref(), self.problem.as_deref())
            .into_iter()
            .map(|r| match r {
                Row::Separator => MenuItem::Separator,
                Row::Item { label, act } => StandardItem {
                    label,
                    enabled: act.is_some(),
                    activate: Box::new(move |t: &mut Self| {
                        if let Some(a) = act {
                            t.act(a);
                        }
                    }),
                    ..StandardItem::default()
                }
                .into(),
            })
            .collect()
    }

    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        // No tray on the desktop (yet): keep waiting for one.
        true
    }
}

// ── opening a front end ─────────────────────────────────────────────────────

/// The window: `reeve-gui`, which brings an open window forward itself.
fn open_window(area: Option<&str>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("can't find reeve-gui: {e}"))?;
    let mut cmd = vec![exe.into_os_string()];
    if let Some(a) = area {
        cmd.push("--open".into());
        cmd.push(a.into());
    }
    launch(&cmd)
}

/// The `reeve` beside this binary, or the one on PATH.
fn reeve_bin() -> OsString {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("reeve")))
        .filter(|p| p.is_file())
        .map_or_else(|| "reeve".into(), PathBuf::into_os_string)
}

/// Terminals that take a command after these words, most specific first.
/// `xdg-terminal-exec` is the desktop's own choice; `$TERMINAL` the
/// person's.
const TERMINALS: &[(&str, &[&str])] = &[
    ("xdg-terminal-exec", &[]),
    ("ghostty", &["-e"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("foot", &[]),
    ("wezterm", &["start", "--"]),
    ("konsole", &["-e"]),
    ("ptyxis", &["--"]),
    ("kgx", &["--"]),
    ("gnome-terminal", &["--"]),
    ("xfce4-terminal", &["-x"]),
    ("tilix", &["-e"]),
    ("x-terminal-emulator", &["-e"]),
    ("xterm", &["-e"]),
];

/// The command that opens `reeve` in a terminal: `xdg-terminal-exec`
/// first, then `$TERMINAL`, then the first known terminal installed.
pub fn terminal_command(
    terminal_env: Option<&str>,
    installed: impl Fn(&str) -> bool,
    reeve: OsString,
) -> Option<Vec<OsString>> {
    let with = |prog: &str, args: &[&str]| {
        let mut v: Vec<OsString> = vec![prog.into()];
        v.extend(args.iter().map(OsString::from));
        v.push(reeve.clone());
        v
    };
    if installed("xdg-terminal-exec") {
        return Some(with("xdg-terminal-exec", &[]));
    }
    if let Some(t) = terminal_env.map(str::trim).filter(|t| !t.is_empty()) {
        if installed(t) {
            let name = Path::new(t)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(t);
            let args = TERMINALS
                .iter()
                .find(|(n, _)| *n == name)
                .map_or(&["-e"][..], |(_, a)| *a);
            return Some(with(t, args));
        }
    }
    TERMINALS
        .iter()
        .find(|(n, _)| installed(n))
        .map(|(n, a)| with(n, a))
}

/// On PATH (or a path to an executable file).
fn on_path(prog: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let exec = |p: &Path| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if prog.contains('/') {
        return exec(Path::new(prog));
    }
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|d| exec(&d.join(prog))))
}

/// The desktop session's variables, which a service started at login may
/// not have had yet: read from systemd's user manager each time.
const SESSION_VARS: &[&str] = &[
    "WAYLAND_DISPLAY",
    "DISPLAY",
    "XAUTHORITY",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_TYPE",
    "XDG_SESSION_DESKTOP",
    "DESKTOP_SESSION",
    "HYPRLAND_INSTANCE_SIGNATURE",
    "SWAYSOCK",
    "TERMINAL",
];

/// `KEY=value` lines from `systemctl --user show-environment`, the session
/// ones only. A value systemd had to quote (`$'…'`) is left out.
pub fn session_env(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, v)| SESSION_VARS.contains(k) && !v.starts_with("$'"))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn current_session_env() -> Vec<(String, String)> {
    Command::new("systemctl")
        .args(["--user", "show-environment"])
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| session_env(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// Start `cmd` with the session's variables, in its own scope when systemd
/// can make one, so stopping the icon (or reeved) never closes what it
/// opened.
fn launch(cmd: &[OsString]) -> Result<(), String> {
    let mut c = if on_path("systemd-run") {
        let mut c = Command::new("systemd-run");
        c.args(["--user", "--scope", "--collect", "--quiet", "--"]);
        c.args(cmd);
        c
    } else {
        let mut c = Command::new(&cmd[0]);
        c.args(&cmd[1..]);
        c
    };
    c.envs(current_session_env())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = c
        .spawn()
        .map_err(|e| format!("couldn't start {}: {e}", cmd[0].to_string_lossy()))?;
    // Reap it whenever it exits.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn find_terminal() -> Option<Vec<OsString>> {
    let env = current_session_env();
    let term = env
        .iter()
        .find(|(k, _)| k == "TERMINAL")
        .map(|(_, v)| v.clone())
        .or_else(|| std::env::var("TERMINAL").ok());
    terminal_command(term.as_deref(), on_path, reeve_bin())
}

// ── the loop ────────────────────────────────────────────────────────────────

/// Run the icon until reeved stops (systemd stops this with it) or the
/// person hides it.
pub fn main() -> ExitCode {
    let home = config::home_dir();
    let enabled = |home: &Path| config::load_at(home).map(|c| c.tray.enabled);
    match enabled(&home) {
        Ok(true) => {}
        Ok(false) => {
            eprintln!(
                "reeve-gui tray: the icon is off ([tray] enabled = false); `reeve tray on` turns it on"
            );
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("reeve-gui tray: {e}");
            return ExitCode::FAILURE;
        }
    }
    let (quit_tx, quit_rx) = mpsc::channel();
    let tray = ReeveTray {
        snap: Snapshot::read(&home),
        home: home.clone(),
        terminal: find_terminal(),
        problem: None,
        quit: quit_tx,
    };
    let handle = match tray.assume_sni_available(true).spawn() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("reeve-gui tray: no session bus or tray: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut ticks = 0u32;
    loop {
        match quit_rx.recv_timeout(EVERY) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        // `reeve tray off` from elsewhere.
        if matches!(enabled(&home), Ok(false)) {
            break;
        }
        let snap = Snapshot::read(&home);
        ticks = ticks.wrapping_add(1);
        // A terminal installed since: look again now and then.
        let terminal = (ticks % 20 == 0).then(find_terminal);
        let alive = handle.update(|t| {
            if t.snap != snap {
                // What went wrong opening a front end is stale once
                // something changed.
                t.problem = None;
                t.snap = snap;
            }
            if let Some(term) = terminal {
                t.terminal = term;
            }
        });
        if alive.is_none() {
            break;
        }
    }
    handle.shutdown().wait();
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(alive: bool, needs: usize, front: Option<Front>) -> Snapshot {
        Snapshot {
            alive,
            needs,
            front,
        }
    }

    fn acts(rows: &[Row]) -> Vec<(String, Option<Act>)> {
        rows.iter()
            .filter_map(|r| match r {
                Row::Item { label, act } => Some((label.clone(), *act)),
                Row::Separator => None,
            })
            .collect()
    }

    #[test]
    fn with_nothing_open_both_ways_in_are_offered() {
        let rows = acts(&menu(&snap(true, 0, None), Some("foot"), None));
        assert_eq!(rows[0], ("Watching this machine".into(), None));
        assert!(rows.contains(&("Open Reeve".into(), Some(Act::Window(None)))));
        assert!(rows.contains(&("Open in terminal".into(), Some(Act::Terminal))));
        assert_eq!(rows.last().unwrap().1, Some(Act::Hide));
    }

    #[test]
    fn a_waiting_fix_opens_the_window_on_needs_you() {
        let rows = acts(&menu(&snap(true, 2, None), Some("foot"), None));
        assert_eq!(
            rows[0],
            ("2 fixes need you".into(), Some(Act::Window(Some("needs"))))
        );
        assert_eq!(snap(true, 1, None).line(), "1 fix needs you");
    }

    #[test]
    fn never_a_second_front_end() {
        // The window is open: everything brings it forward.
        let rows = acts(&menu(&snap(true, 0, Some(Front::Gui)), Some("foot"), None));
        assert!(!rows.iter().any(|r| r.1 == Some(Act::Terminal)));
        assert!(rows.contains(&("Show Reeve".into(), Some(Act::Window(None)))));
        assert!(rows.contains(&("Reeve's window is open".into(), None)));
        // The TUI is open: nothing opens, and it says where Reeve is.
        let rows = acts(&menu(&snap(true, 3, Some(Front::Tui)), Some("foot"), None));
        assert!(
            rows.iter().all(|r| matches!(r.1, None | Some(Act::Hide))),
            "{rows:?}"
        );
        assert!(rows.contains(&("Reeve is open in a terminal".into(), None)));
        assert_eq!(
            snap(true, 0, Some(Front::Tui)).tooltip(),
            "Watching this machine · open in a terminal"
        );
    }

    #[test]
    fn no_terminal_is_said_plainly() {
        let rows = acts(&menu(
            &snap(false, 0, None),
            None,
            Some("couldn't start foot"),
        ));
        assert_eq!(rows[0].0, "Waiting for reeved…");
        assert_eq!(rows[1], ("couldn't start foot".into(), None));
        assert!(rows.contains(&("Open in terminal (no terminal found)".into(), None)));
    }

    #[test]
    fn the_desktop_choice_then_terminal_then_the_list() {
        let reeve = || OsString::from("/usr/bin/reeve");
        let strs = |v: Option<Vec<OsString>>| {
            v.map(|v| {
                v.into_iter()
                    .map(|s| s.into_string().unwrap())
                    .collect::<Vec<_>>()
            })
        };
        let only = |names: &'static [&'static str]| move |p: &str| names.contains(&p);
        assert_eq!(
            strs(terminal_command(
                Some("kitty"),
                only(&["xdg-terminal-exec", "kitty"]),
                reeve()
            )),
            Some(vec!["xdg-terminal-exec".into(), "/usr/bin/reeve".into()])
        );
        assert_eq!(
            strs(terminal_command(
                Some("wezterm"),
                only(&["wezterm", "xterm"]),
                reeve()
            )),
            Some(vec![
                "wezterm".into(),
                "start".into(),
                "--".into(),
                "/usr/bin/reeve".into()
            ])
        );
        // An unknown $TERMINAL gets -e.
        assert_eq!(
            strs(terminal_command(
                Some("/opt/myterm"),
                only(&["/opt/myterm"]),
                reeve()
            )),
            Some(vec![
                "/opt/myterm".into(),
                "-e".into(),
                "/usr/bin/reeve".into()
            ])
        );
        // $TERMINAL not installed: the list.
        assert_eq!(
            strs(terminal_command(Some("gone"), only(&["konsole"]), reeve())),
            Some(vec!["konsole".into(), "-e".into(), "/usr/bin/reeve".into()])
        );
        assert_eq!(terminal_command(None, |_| false, reeve()), None);
    }

    #[test]
    fn only_the_session_variables_are_taken() {
        let env = session_env(
            "HOME=/home/z\nWAYLAND_DISPLAY=wayland-1\nXDG_CURRENT_DESKTOP=Hyprland\nPATH=/usr/bin\nDISPLAY=$'odd\\nvalue'\n",
        );
        assert_eq!(
            env,
            vec![
                ("WAYLAND_DISPLAY".into(), "wayland-1".into()),
                ("XDG_CURRENT_DESKTOP".into(), "Hyprland".into())
            ]
        );
    }

    #[test]
    fn the_icons_decode() {
        assert_eq!(ICONS.len(), 4);
        assert_eq!(ATTENTION.len(), 4);
        let i = &ICONS[0];
        assert_eq!((i.width, i.height), (22, 22));
        assert_eq!(i.data.len(), 22 * 22 * 4);
        // A corner is transparent: alpha comes first.
        assert_eq!(i.data[0], 0);
    }

    #[test]
    fn a_snapshot_reads_the_files_reeved_keeps() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(Snapshot::read(home.path()), Snapshot::default());
        ObserverStatus {
            pid: 1,
            beat: Some(chrono::Utc::now()),
            ..ObserverStatus::default()
        }
        .save(home.path())
        .unwrap();
        assert!(Snapshot::read(home.path()).alive);
    }
}
