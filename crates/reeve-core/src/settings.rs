//! `~/.reeve/settings.toml`: choices made inside the TUI or the window
//! (default connection, a model per connection, connections added from
//! `/providers`, and what `/settings` changes). Layered over
//! `config.toml`, which Reeve never rewrites.
//!
//! Most of what `/settings` changes is kept a value at a time: a value
//! left unset here is config.toml's (or the default), so a later edit to
//! config.toml still shows for everything not changed in the app. What
//! is never kept here: API keys (they live in `keys/`), and a YOLO
//! default (YOLO is for one session only, decided 2026-12-17).
//!
//! What this version doesn't read survives a save, in every table: keys
//! a newer Reeve wrote (a later `[ui.window]` key, a new section, a new
//! setting under `[observer]`), and a value written by hand that this
//! version can't use. [`Settings::load`] keeps whatever the typed struct
//! wouldn't write back ([`Settings::kept`]), and [`Settings::save`] puts
//! it back beneath what the struct writes, so a save from either front
//! end, or from the remembered window and filters, drops nothing it
//! didn't change. The one exception is a `yolo`, which is dropped.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use crate::config::{Config, ConnectionConfig};
use crate::error::{Error, Result};

/// What the TUI remembers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Connection to use by default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_connection: Option<String>,
    /// Chosen model per connection.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<String, String>,
    /// Connections added in the TUI.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub connections: BTreeMap<String, ConnectionConfig>,
    /// The drafter, as set in `/observer`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drafter: Option<crate::config::DrafterConfig>,
    /// Privacy, as set in `/privacy`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub privacy: Option<crate::config::PrivacyConfig>,
    /// The tray icon on or off, as set by `reeve tray` or the icon's
    /// "Hide this icon".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tray: Option<bool>,
    /// `[spend]`, as set in `/settings`.
    #[serde(skip_serializing_if = "is_default")]
    pub spend: SpendSettings,
    /// `[approvals]` undoable and password_minutes. There's no `yolo`
    /// here, on purpose: a `yolo` written into the file by hand is ignored.
    #[serde(skip_serializing_if = "is_default")]
    pub approvals: ApprovalSettings,
    /// `[observer]` notifications and thresholds.
    #[serde(skip_serializing_if = "is_default")]
    pub observer: ObserverSettings,
    /// `[snapshots] enabled`.
    #[serde(skip_serializing_if = "is_default")]
    pub snapshots: SnapshotSettings,
    /// `[memory]` survey and auto_reflect.
    #[serde(skip_serializing_if = "is_default")]
    pub memory: MemorySettings,
    /// `[updates] check`.
    #[serde(skip_serializing_if = "is_default")]
    pub updates: UpdatesSettings,
    /// `reasoning`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    /// `[pricing."<model>"]`, merged over config.toml's by model. An entry
    /// with no prices at all takes config.toml's away (so the model's
    /// price is unknown again, and it fails closed).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pricing: BTreeMap<String, crate::config::PriceOverride>,
    /// A connection's address changed in the app (config.toml's own and
    /// the built-in ones; one added in the app is changed in place).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub connection_urls: BTreeMap<String, String>,
    /// Connections removed in the app, config.toml's and built-in ones
    /// included. Adding one by the same name brings it back.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub removed_connections: BTreeSet<String>,
    /// What the front ends remember between starts: `[ui.window]` (the
    /// window's geometry) and `[ui.filters]` (each list's filter).
    #[serde(skip_serializing_if = "UiSettings::is_empty")]
    pub ui: UiSettings,
    /// What the file held that this version doesn't write back, in any
    /// table: kept as read, and written back beneath what's set here.
    /// Filled by [`Settings::load`]; see the module's notes.
    #[serde(skip)]
    pub kept: toml::Table,
}

fn is_default<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}

/// `[spend]` values changed in the app.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpendSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_usd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_usd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monthly_usd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warn_usd: Option<f64>,
}

/// `[approvals]` values changed in the app. No `yolo`: see [`Settings`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ApprovalSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undoable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password_minutes: Option<u64>,
}

/// `[observer]` values changed in the app (the drafter is [`Settings::drafter`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ObserverSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify_findings: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify_every_minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_warn: Option<f64>,
    /// Merged over config.toml's by mount; 0 takes config.toml's away.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub disk_warn_mounts: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp_warn: Option<f32>,
}

/// `[snapshots]` changed in the app.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SnapshotSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

/// `[memory]` changed in the app.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemorySettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survey: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_reflect: Option<bool>,
}

/// `[updates]` changed in the app.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatesSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<bool>,
}

/// `[ui]` in `settings.toml`: Appearance's choices (`theme`, `mouse`,
/// `animate`: each one set here wins over config.toml's, one left out
/// keeps it), and remembered state (`window`, `filters`: never read from
/// `config.toml`). It's read leniently: a value of the wrong type
/// (written by hand) is dropped here rather than failing the whole file,
/// and each value that does parse is checked again where it's used
/// (`reeve_app::ui`, `reeve_app::remember`), so nonsense never breaks a
/// start. Keys this version doesn't know are kept.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct UiSettings {
    /// A name from `reeve_app::ui::THEMES`, or `custom:<name>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// Terminal mouse capture (the TUI's; the window always has a pointer).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mouse: Option<bool>,
    /// Pulses, shimmer and transitions, in both front ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animate: Option<bool>,
    /// The window's size, position and pane widths (the window only: the
    /// terminal fills whatever it's given).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowState>,
    /// The filter last picked on each list, by screen (`activity`,
    /// `findings`): a name from that screen's filters.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub filters: BTreeMap<String, String>,
}

impl UiSettings {
    /// Nothing remembered: the table is left out of the file.
    pub fn is_empty(&self) -> bool {
        self.theme.is_none()
            && self.mouse.is_none()
            && self.animate.is_none()
            && self.window.is_none()
            && self.filters.is_empty()
    }

    /// Read from whatever `[ui]` holds, keeping what makes sense.
    fn from_value(v: toml::Value) -> Self {
        let toml::Value::Table(t) = v else {
            return Self::default();
        };
        let mut ui = Self::default();
        for (k, v) in t {
            match k.as_str() {
                "theme" => ui.theme = v.as_str().map(str::to_string),
                "mouse" => ui.mouse = v.as_bool(),
                "animate" => ui.animate = v.as_bool(),
                "window" => ui.window = WindowState::from_value(v),
                "filters" => {
                    if let toml::Value::Table(f) = v {
                        ui.filters = f
                            .into_iter()
                            .filter_map(|(screen, name)| match name {
                                toml::Value::String(n) => Some((screen, n)),
                                _ => None,
                            })
                            .collect();
                    }
                }
                // Kept by `Settings::load`, with everything else this
                // version doesn't read.
                _ => {}
            }
        }
        ui
    }
}

impl<'de> Deserialize<'de> for UiSettings {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        // Anything at all parses: the checks are in `from_value`.
        Ok(Self::from_value(toml::Value::deserialize(d)?))
    }
}

/// `[ui.window]`: in the display's own (physical) pixels, as the window
/// system reports them.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WindowState {
    /// The size when not maximised.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// The top-left corner when not maximised. Left out where the window
    /// system doesn't say (Wayland).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<i32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub maximized: bool,
    /// The list's width in each two-pane page (`activity`, `findings`), in
    /// the page's CSS pixels.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub panes: BTreeMap<String, u32>,
}

impl WindowState {
    /// Read `[ui.window]` field by field: one of the wrong type or out of
    /// range is left out, the rest stand. Not a table: nothing.
    fn from_value(v: toml::Value) -> Option<Self> {
        let toml::Value::Table(t) = v else {
            return None;
        };
        let u32_of = |v: &toml::Value| v.as_integer().and_then(|i| u32::try_from(i).ok());
        let i32_of = |v: &toml::Value| v.as_integer().and_then(|i| i32::try_from(i).ok());
        let mut w = Self::default();
        for (k, v) in t {
            match k.as_str() {
                "width" => w.width = u32_of(&v),
                "height" => w.height = u32_of(&v),
                "x" => w.x = i32_of(&v),
                "y" => w.y = i32_of(&v),
                "maximized" => w.maximized = v.as_bool().unwrap_or(false),
                "panes" => {
                    if let toml::Value::Table(p) = v {
                        w.panes = p
                            .into_iter()
                            .filter_map(|(page, px)| u32_of(&px).map(|px| (page, px)))
                            .collect();
                    }
                }
                _ => {}
            }
        }
        Some(w)
    }
}

impl Settings {
    /// Path under `home`.
    pub fn path(home: &Path) -> PathBuf {
        home.join("settings.toml")
    }

    /// Read, or empty when missing.
    pub fn load(home: &Path) -> Result<Self> {
        let path = Self::path(home);
        match fs::read_to_string(&path) {
            Ok(text) => {
                Self::parse(&text).map_err(|e| Error::Config(format!("{}: {e}", path.display())))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// The file's text, with what the struct doesn't read kept aside.
    fn parse(text: &str) -> std::result::Result<Self, String> {
        let raw: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut s: Self = toml::Value::Table(raw.clone())
            .try_into()
            .map_err(|e: toml::de::Error| e.to_string())?;
        let written = match toml::Value::try_from(&s).map_err(|e| e.to_string())? {
            toml::Value::Table(t) => t,
            _ => toml::Table::new(),
        };
        let mut kept = unwritten(&raw, &written);
        // Never kept: a YOLO default (by hand, at the top or under
        // [approvals]), and a key in a connection (keys live in `keys/`).
        kept.remove("yolo");
        if let Some(toml::Value::Table(a)) = kept.get_mut("approvals") {
            a.remove("yolo");
        }
        if let Some(toml::Value::Table(conns)) = kept.get_mut("connections") {
            for (_, c) in conns.iter_mut() {
                if let toml::Value::Table(c) = c {
                    c.remove("api_key");
                }
            }
        }
        kept.retain(|_, v| !matches!(v, toml::Value::Table(t) if t.is_empty()));
        s.kept = kept;
        Ok(s)
    }

    /// Read, change and write under a lock, so two TUIs never drop each
    /// other's choices. Use this to change what's there.
    pub fn modify(home: &Path, f: impl FnOnce(&mut Self)) -> Result<Self> {
        let _lock = crate::lockfile::hold(&home.join(".settings.lock"))?;
        let mut s = Self::load(home)?;
        f(&mut s);
        s.save(home)?;
        Ok(s)
    }

    /// [`Settings::modify`] where `f` decides, under the lock, whether
    /// anything is written: `Ok` writes, `Err` leaves the file as it was.
    /// For a change that has to be checked against what's saved now, not
    /// against what this process loaded earlier.
    pub fn try_modify<T, E>(
        home: &Path,
        f: impl FnOnce(&mut Self) -> std::result::Result<T, E>,
    ) -> Result<std::result::Result<T, E>> {
        let _lock = crate::lockfile::hold(&home.join(".settings.lock"))?;
        let mut s = Self::load(home)?;
        let out = f(&mut s);
        if out.is_ok() {
            s.save(home)?;
        }
        Ok(out)
    }

    /// Write atomically (temp file, then rename). Never holds a key: keys
    /// live in `keys/`. [`Settings::modify`] changes what's there.
    pub fn save(&self, home: &Path) -> Result<()> {
        fs::create_dir_all(home)?;
        let mut clean = self.clone();
        for c in clean.connections.values_mut() {
            c.api_key = None;
        }
        let text = if self.kept.is_empty() {
            toml::to_string_pretty(&clean)
        } else {
            // What this version doesn't read goes back beneath what it set.
            let mut all = match toml::Value::try_from(&clean) {
                Ok(toml::Value::Table(t)) => t,
                Ok(_) => toml::Table::new(),
                Err(e) => return Err(Error::Config(e.to_string())),
            };
            put_back(&mut all, &self.kept);
            toml::to_string_pretty(&all)
        }
        .map_err(|e| Error::Config(e.to_string()))?;
        crate::undo::write_atomic(
            &Self::path(home),
            format!(
                "# Written by Reeve (/settings in the terminal, Settings in the window).\n\
                 # Values here win over config.toml's: change them in Reeve.\n{text}"
            )
            .as_bytes(),
            Some(0o600),
        )
    }

    /// Apply these choices on top of `cfg`.
    pub fn apply(&self, cfg: &mut Config) {
        for (name, conn) in &self.connections {
            cfg.connections.entry(name.clone()).or_insert_with(|| {
                let mut c = conn.clone();
                c.api_key = None;
                c
            });
        }
        for (name, url) in &self.connection_urls {
            if let Some(c) = cfg.connections.get_mut(name) {
                c.base_url = url.clone();
            }
        }
        // The pick comes before the removals: the connection that stays is
        // the one in use, not config.toml's default. Removing config.toml's
        // default while another is picked has to remove it, or the removal
        // (and the key deleted with it) would leave it listed.
        if let Some(d) = &self.default_connection {
            if cfg.connections.contains_key(d) && !self.removed_connections.contains(d) {
                cfg.default_connection = d.clone();
            }
        }
        for name in &self.removed_connections {
            // The connection in use stays, or nothing would route.
            if *name != cfg.default_connection {
                cfg.connections.remove(name);
            }
        }
        for (name, model) in &self.models {
            if let Some(c) = cfg.connections.get_mut(name) {
                c.default_model = Some(model.clone());
            }
        }
        if let Some(p) = &self.privacy {
            cfg.privacy = p.clone();
        }
        if let Some(d) = &self.drafter {
            cfg.observer.drafter = d.clone();
        }
        if let Some(on) = self.tray {
            cfg.tray.enabled = on;
        }
        let set = |to: &mut f64, v: Option<f64>| {
            if let Some(v) = v {
                *to = v;
            }
        };
        set(&mut cfg.spend.session_usd, self.spend.session_usd);
        set(&mut cfg.spend.daily_usd, self.spend.daily_usd);
        set(&mut cfg.spend.monthly_usd, self.spend.monthly_usd);
        set(&mut cfg.spend.warn_usd, self.spend.warn_usd);
        set(&mut cfg.observer.disk_warn, self.observer.disk_warn);
        if let Some(v) = self.approvals.undoable {
            cfg.approvals.undoable = v;
        }
        if let Some(v) = self.approvals.password_minutes {
            cfg.approvals.password_minutes = v;
        }
        let o = &self.observer;
        if let Some(v) = o.notify {
            cfg.observer.notify = v;
        }
        if let Some(v) = o.notify_findings {
            cfg.observer.notify_findings = v;
        }
        if let Some(v) = o.notify_every_minutes {
            cfg.observer.notify_every_minutes = v;
        }
        if let Some(v) = o.temp_warn {
            cfg.observer.temp_warn = v;
        }
        for (mount, level) in &o.disk_warn_mounts {
            if *level > 0.0 {
                cfg.observer.disk_warn_mounts.insert(mount.clone(), *level);
            } else {
                cfg.observer.disk_warn_mounts.remove(mount);
            }
        }
        if let Some(v) = self.snapshots.enabled {
            cfg.snapshots.enabled = v;
        }
        if let Some(v) = self.memory.survey {
            cfg.memory.survey = v;
        }
        if let Some(v) = self.memory.auto_reflect {
            cfg.memory.auto_reflect = v;
        }
        if let Some(v) = self.updates.check {
            cfg.updates.check = v;
        }
        if let Some(r) = &self.reasoning {
            cfg.reasoning = r.clone();
        }
        for (model, p) in &self.pricing {
            if *p == crate::config::PriceOverride::default() {
                cfg.pricing.remove(model);
            } else {
                cfg.pricing.insert(model.clone(), p.clone());
            }
        }
        if let Some(t) = &self.ui.theme {
            cfg.ui.theme.clone_from(t);
        }
        if let Some(on) = self.ui.mouse {
            cfg.ui.mouse = on;
        }
        if let Some(on) = self.ui.animate {
            cfg.ui.animate = on;
        }
        // A model picked in the TUI for the active connection beats a
        // global `model =` from config.toml, or the pick would do nothing.
        if self.models.contains_key(&cfg.default_connection) {
            cfg.model = None;
        }
    }
}

/// What `raw` holds that `written` doesn't, table by table.
fn unwritten(raw: &toml::Table, written: &toml::Table) -> toml::Table {
    let mut out = toml::Table::new();
    for (k, v) in raw {
        match (v, written.get(k)) {
            (_, None) => {
                out.insert(k.clone(), v.clone());
            }
            (toml::Value::Table(r), Some(toml::Value::Table(w))) => {
                let inner = unwritten(r, w);
                if !inner.is_empty() {
                    out.insert(k.clone(), toml::Value::Table(inner));
                }
            }
            // Read and written: what's set now is what goes in.
            _ => {}
        }
    }
    out
}

/// Put `kept` back into `all` wherever `all` doesn't say otherwise.
fn put_back(all: &mut toml::Table, kept: &toml::Table) {
    for (k, v) in kept {
        match (all.get_mut(k), v) {
            (None, _) => {
                all.insert(k.clone(), v.clone());
            }
            (Some(toml::Value::Table(a)), toml::Value::Table(kv)) => put_back(a, kv),
            _ => {}
        }
    }
}

/// Connection names become file names under `keys/`.
pub fn valid_connection_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_in_the_tui_win_over_config() {
        let home = tempfile::tempdir().unwrap();
        let mut s = Settings::default();
        s.connections.insert(
            "groq".into(),
            ConnectionConfig {
                kind: "openai".into(),
                base_url: "https://api.groq.com/openai/v1".into(),
                env_key: None,
                api_key: Some("never-saved".into()),
                default_model: None,
            },
        );
        s.default_connection = Some("groq".into());
        s.models.insert("groq".into(), "llama-4".into());
        s.save(home.path()).unwrap();
        let text = fs::read_to_string(Settings::path(home.path())).unwrap();
        assert!(!text.contains("never-saved"), "{text}");

        let mut cfg = Config {
            model: Some("from-config".into()),
            ..Config::default()
        };
        Settings::load(home.path()).unwrap().apply(&mut cfg);
        let (name, _, model) = cfg.route().unwrap();
        assert_eq!((name.as_str(), model.as_str()), ("groq", "llama-4"));
    }

    #[test]
    fn the_tray_is_on_until_it_is_turned_off() {
        let home = tempfile::tempdir().unwrap();
        let cfg = crate::config::load_at(home.path()).unwrap();
        assert!(cfg.tray.enabled, "on by default");
        Settings::modify(home.path(), |s| s.tray = Some(false)).unwrap();
        let cfg = crate::config::load_at(home.path()).unwrap();
        assert!(!cfg.tray.enabled);
        Settings::modify(home.path(), |s| s.tray = Some(true)).unwrap();
        assert!(crate::config::load_at(home.path()).unwrap().tray.enabled);
    }

    #[test]
    fn two_edits_keep_each_others_choices() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().to_path_buf();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let p = path.clone();
        let first = std::thread::spawn(move || {
            Settings::modify(&p, |s| {
                s.default_connection = Some("groq".into());
                entered_tx.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(150));
            })
            .unwrap();
        });
        entered_rx.recv().unwrap();
        // Begins while the first edit is open. Without the lock it would
        // read the file from before it, and one of the two saves would be
        // lost.
        Settings::modify(&path, |s| {
            s.models.insert("groq".into(), "llama-4".into());
        })
        .unwrap();
        first.join().unwrap();
        let s = Settings::load(&path).unwrap();
        assert_eq!(s.default_connection.as_deref(), Some("groq"));
        assert_eq!(s.models.get("groq").map(String::as_str), Some("llama-4"));
    }

    const CONFIG: &str = r#"
default_connection = "box"
reasoning = "high"
[connections.box]
kind = "local"
base_url = "http://localhost:8080/v1"
default_model = "qwen3"
[spend]
daily_usd = 2.0
monthly_usd = 20.0
[approvals]
password_minutes = 9
[observer]
temp_warn = 80.0
disk_warn = 0.85
[observer.disk_warn_mounts]
"/boot" = 0.95
"/var" = 0.80
[pricing."qwen3"]
input_per_million = 1.0
output_per_million = 2.0
[pricing."other"]
input_per_million = 3.0
output_per_million = 4.0
"#;

    #[test]
    fn every_setting_round_trips_and_layers_over_config() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("config.toml");
        fs::write(&path, CONFIG).unwrap();
        let before = fs::read(&path).unwrap();
        let modified = fs::metadata(&path).unwrap().modified().unwrap();

        let saved = Settings::modify(home.path(), |s| {
            s.spend.daily_usd = Some(5.0);
            s.spend.warn_usd = Some(0.5);
            s.approvals.undoable = Some(true);
            s.observer.notify = Some(false);
            s.observer.notify_every_minutes = Some(30);
            s.observer.disk_warn_mounts.insert("/home".into(), 0.97);
            s.observer.disk_warn_mounts.insert("/var".into(), 0.0);
            s.observer.temp_warn = Some(95.0);
            s.snapshots.enabled = Some(false);
            s.memory.survey = Some(false);
            s.memory.auto_reflect = Some(false);
            s.updates.check = Some(false);
            s.reasoning = Some("low".into());
            s.pricing.insert(
                "new".into(),
                crate::config::PriceOverride {
                    input_per_million: Some(0.5),
                    output_per_million: Some(1.5),
                    ..Default::default()
                },
            );
            s.pricing
                .insert("other".into(), crate::config::PriceOverride::default());
            s.tray = Some(false);
        })
        .unwrap();
        // What was written is what's read back.
        assert_eq!(Settings::load(home.path()).unwrap(), saved);

        let cfg = crate::config::load_at(home.path()).unwrap();
        // Changed in the app: the app's value.
        assert_eq!(cfg.spend.daily_usd, 5.0);
        assert_eq!(cfg.spend.warn_usd, 0.5);
        assert!(cfg.approvals.undoable);
        assert!(!cfg.observer.notify);
        assert_eq!(cfg.observer.notify_every_minutes, 30);
        assert_eq!(cfg.observer.temp_warn, 95.0);
        assert!(!cfg.snapshots.enabled && !cfg.memory.survey && !cfg.memory.auto_reflect);
        assert!(!cfg.updates.check && !cfg.tray.enabled);
        assert_eq!(cfg.reasoning, "low");
        // Not changed in the app: config.toml's value still shows.
        assert_eq!(cfg.spend.monthly_usd, 20.0);
        assert_eq!(cfg.approvals.password_minutes, 9);
        assert_eq!(cfg.observer.disk_warn, 0.85);
        // Per mount: added, kept, and taken away.
        assert_eq!(cfg.observer.disk_warn_for("/home"), 0.97);
        assert_eq!(cfg.observer.disk_warn_for("/boot"), 0.95);
        assert_eq!(cfg.observer.disk_warn_for("/var"), 0.85);
        // Prices: added, kept, and taken away (unknown again: fails closed).
        assert!(cfg.pricing.contains_key("new") && cfg.pricing.contains_key("qwen3"));
        assert!(!cfg.pricing.contains_key("other"));
        let book = crate::spend::PriceBook::from_config(&cfg);
        assert!(book.rates("other").is_none());

        // config.toml is never written.
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);
    }

    #[test]
    fn settings_never_start_a_session_in_yolo() {
        let home = tempfile::tempdir().unwrap();
        // A hand-written `yolo` is not something the app reads back.
        fs::write(
            Settings::path(home.path()),
            "[approvals]\nyolo = true\nundoable = true\n",
        )
        .unwrap();
        let cfg = crate::config::load_at(home.path()).unwrap();
        assert!(!cfg.approvals.yolo);
        assert!(cfg.approvals.undoable);
        // Saving drops it.
        Settings::modify(home.path(), |_| {}).unwrap();
        let text = fs::read_to_string(Settings::path(home.path())).unwrap();
        assert!(!text.contains("yolo"), "{text}");
    }

    #[test]
    fn a_connection_can_be_readdressed_and_removed_but_not_the_default() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("config.toml"), CONFIG).unwrap();
        Settings::modify(home.path(), |s| {
            s.connection_urls
                .insert("box".into(), "http://127.0.0.1:9000/v1".into());
            s.removed_connections.insert("openai".into());
            // The default can't go: config.toml routes through it.
            s.removed_connections.insert("box".into());
        })
        .unwrap();
        let cfg = crate::config::load_at(home.path()).unwrap();
        assert_eq!(cfg.connections["box"].base_url, "http://127.0.0.1:9000/v1");
        assert!(!cfg.connections.contains_key("openai"));
        assert!(cfg.connections.contains_key("anthropic"));
        assert!(cfg.route().is_ok());
    }

    #[test]
    fn config_tomls_default_goes_when_another_connection_is_in_use() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("config.toml"), CONFIG).unwrap();
        Settings::modify(home.path(), |s| {
            s.default_connection = Some("openai".into());
            s.removed_connections.insert("box".into());
        })
        .unwrap();
        let cfg = crate::config::load_at(home.path()).unwrap();
        assert_eq!(cfg.default_connection, "openai");
        assert!(!cfg.connections.contains_key("box"));
        assert!(cfg.route().is_ok());
    }

    #[test]
    fn try_modify_writes_only_what_it_accepts() {
        let home = tempfile::tempdir().unwrap();
        Settings::modify(home.path(), |s| s.spend.daily_usd = Some(1.0)).unwrap();
        // Refused: the file stays as it was, and the closure saw what's saved.
        let out = Settings::try_modify(home.path(), |s| {
            let seen = s.spend.daily_usd;
            s.spend.daily_usd = Some(9.0);
            Err::<(), _>(seen)
        })
        .unwrap();
        assert_eq!(out, Err(Some(1.0)));
        assert_eq!(
            Settings::load(home.path()).unwrap().spend.daily_usd,
            Some(1.0)
        );
        // Accepted: written.
        let out = Settings::try_modify(home.path(), |s| {
            s.spend.daily_usd = Some(2.0);
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(out, Ok(()));
        assert_eq!(
            Settings::load(home.path()).unwrap().spend.daily_usd,
            Some(2.0)
        );
    }

    #[test]
    fn an_empty_settings_file_writes_nothing_but_its_header() {
        let home = tempfile::tempdir().unwrap();
        Settings::default().save(home.path()).unwrap();
        let text = fs::read_to_string(Settings::path(home.path())).unwrap();
        assert!(text.lines().all(|l| l.starts_with('#')), "{text}");
    }

    #[test]
    fn appearance_layers_over_config_and_never_writes_it() {
        let home = tempfile::tempdir().unwrap();
        let config = "[ui]\ntheme = \"ink\"\nmouse = false\nanimate = true\n";
        fs::write(home.path().join("config.toml"), config).unwrap();
        let cfg = crate::config::load_at(home.path()).unwrap();
        assert_eq!(
            (cfg.ui.theme.as_str(), cfg.ui.mouse, cfg.ui.animate),
            ("ink", false, true)
        );

        // Only the theme set: mouse and animate keep config.toml's.
        Settings::modify(home.path(), |s| {
            s.ui.theme = Some("light".into());
        })
        .unwrap();
        let cfg = crate::config::load_at(home.path()).unwrap();
        assert_eq!(
            (cfg.ui.theme.as_str(), cfg.ui.mouse, cfg.ui.animate),
            ("light", false, true)
        );
        Settings::modify(home.path(), |s| {
            let ui = &mut s.ui;
            ui.animate = Some(false);
            ui.mouse = Some(true);
        })
        .unwrap();
        let cfg = crate::config::load_at(home.path()).unwrap();
        assert_eq!(
            (cfg.ui.theme.as_str(), cfg.ui.mouse, cfg.ui.animate),
            ("light", true, false)
        );

        // Round trip: what was saved reads back the same, and only what
        // was set is written.
        let s = Settings::load(home.path()).unwrap();
        let ui = s.ui.clone();
        assert_eq!(
            ui,
            UiSettings {
                theme: Some("light".into()),
                mouse: Some(true),
                animate: Some(false),
                ..UiSettings::default()
            }
        );
        s.save(home.path()).unwrap();
        assert_eq!(Settings::load(home.path()).unwrap(), s);
        let text = fs::read_to_string(Settings::path(home.path())).unwrap();
        assert!(
            text.contains("[ui]") && text.contains("theme = \"light\""),
            "{text}"
        );
        assert!(!text.contains("colors"), "only what was set: {text}");

        assert_eq!(
            fs::read_to_string(home.path().join("config.toml")).unwrap(),
            config,
            "config.toml is never rewritten"
        );
    }

    #[test]
    fn keys_a_newer_version_wrote_survive_a_save() {
        let home = tempfile::tempdir().unwrap();
        fs::write(
            Settings::path(home.path()),
            "tray = false\nfuture_top = \"x\"\n\n[ui]\ntheme = \"ink\"\nfuture_key = 1\n\n\
             [ui.window]\nwidth = 900\n\n[later]\nthing = true\n",
        )
        .unwrap();
        Settings::modify(home.path(), |s| {
            s.ui.animate = Some(false);
        })
        .unwrap();
        let s = Settings::load(home.path()).unwrap();
        let ui = s.ui.clone();
        assert_eq!(
            (ui.theme.as_deref(), ui.animate),
            (Some("ink"), Some(false))
        );
        assert_eq!(s.kept["ui"]["future_key"], toml::Value::Integer(1));
        assert_eq!(ui.window.and_then(|w| w.width), Some(900));
        assert_eq!(s.tray, Some(false));
        assert_eq!(s.kept["future_top"], toml::Value::String("x".into()));
        assert_eq!(
            s.kept["later"].get("thing"),
            Some(&toml::Value::Boolean(true))
        );
        // And what this version knows isn't kept twice.
        assert!(!s.kept.contains_key("tray"));
        let kept_ui = s.kept["ui"].as_table().unwrap();
        assert!(!kept_ui.contains_key("theme") && !kept_ui.contains_key("window"));
    }

    #[test]
    fn remembered_state_round_trips_and_leaves_config_alone() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config.toml");
        fs::write(&config, "[ui]\nanimate = false\n").unwrap();
        let before = fs::read(&config).unwrap();
        Settings::modify(home.path(), |s| {
            s.ui.filters.insert("activity".into(), "failed".into());
            s.ui.window = Some(WindowState {
                width: Some(1200),
                height: Some(800),
                x: Some(-1900),
                y: Some(40),
                maximized: true,
                panes: [("findings".to_string(), 420)].into(),
            });
        })
        .unwrap();
        let text = fs::read_to_string(Settings::path(home.path())).unwrap();
        assert!(text.contains("[ui.window]"), "{text}");
        assert!(text.contains("[ui.filters]"), "{text}");
        let back = Settings::load(home.path()).unwrap();
        assert_eq!(
            back.ui.filters.get("activity").map(String::as_str),
            Some("failed")
        );
        let w = back.ui.window.unwrap();
        assert_eq!(
            (w.width, w.height, w.x, w.y),
            (Some(1200), Some(800), Some(-1900), Some(40))
        );
        assert!(w.maximized);
        assert_eq!(w.panes.get("findings"), Some(&420));
        // Layered, not merged into config.toml: it's as it was, and what
        // it says still holds.
        assert_eq!(fs::read(&config).unwrap(), before);
        let cfg = crate::config::load_at(home.path()).unwrap();
        assert!(!cfg.ui.animate);
    }

    #[test]
    fn nothing_remembered_writes_no_ui_table() {
        let home = tempfile::tempdir().unwrap();
        Settings::modify(home.path(), |s| s.tray = Some(false)).unwrap();
        let text = fs::read_to_string(Settings::path(home.path())).unwrap();
        assert!(!text.contains("[ui"), "{text}");
        // An older settings.toml (no [ui]) reads as nothing remembered.
        assert!(Settings::load(home.path()).unwrap().ui.is_empty());
    }

    #[test]
    fn a_hand_edited_ui_value_of_the_wrong_type_never_stops_a_start() {
        for bad in [
            "[ui.window]\nwidth = -5\nheight = 700\n",
            "[ui.window]\nmaximized = 1\nheight = 700\n",
            "[ui.window]\nx = 3000000000\nheight = 700\n",
            "[ui.window]\npanes = 3\nheight = 700\n",
            "[ui.window.panes]\nfindings = \"wide\"\n[ui.filters]\nactivity = 2\n",
            "[ui]\nfilters = \"failed\"\n",
            "[ui]\nwindow = \"big\"\n",
            "ui = 7\n",
        ] {
            let home = tempfile::tempdir().unwrap();
            fs::write(Settings::path(home.path()), format!("tray = false\n{bad}")).unwrap();
            let s = Settings::load(home.path()).unwrap_or_else(|e| panic!("{bad}: {e}"));
            assert_eq!(s.tray, Some(false), "{bad}");
            let cfg = crate::config::load_at(home.path()).unwrap_or_else(|e| panic!("{bad}: {e}"));
            assert!(!cfg.tray.enabled, "{bad}");
            assert!(s.ui.filters.is_empty(), "{bad}");
            if let Some(w) = &s.ui.window {
                // What was wrong is gone; what was right stands.
                assert!(w.width.is_none() && w.x.is_none() && !w.maximized, "{bad}");
                assert!(w.panes.is_empty(), "{bad}");
                if bad.contains("height") {
                    assert_eq!(w.height, Some(700), "{bad}");
                }
            }
        }
    }

    #[test]
    fn keys_from_a_newer_version_survive_a_save() {
        let home = tempfile::tempdir().unwrap();
        fs::write(
            Settings::path(home.path()),
            "future = \"yes\"\n[ui]\ntheme = \"ink\"\n[ui.filters]\nactivity = \"failed\"\n\
             [ui.window]\nwidth = 1200\nmonitor = \"DP-1\"\n[ui.sidebar]\nopen = true\n\
             [later]\nwhen = 1979-05-27T07:32:00Z\nlist = [1, 2]\n",
        )
        .unwrap();
        Settings::modify(home.path(), |s| {
            s.ui.filters.insert("findings".into(), "live".into());
            s.ui.window.as_mut().unwrap().height = Some(800);
        })
        .unwrap();
        let back = Settings::load(home.path()).unwrap();
        assert_eq!(
            back.kept.get("future").and_then(|v| v.as_str()),
            Some("yes")
        );
        let later = back.kept.get("later").and_then(|v| v.as_table()).unwrap();
        assert!(later.get("when").unwrap().is_datetime());
        assert_eq!(later.get("list").unwrap().as_array().unwrap().len(), 2);
        assert_eq!(back.ui.theme.as_deref(), Some("ink"));
        assert_eq!(
            back.kept["ui"]
                .get("sidebar")
                .and_then(|v| v.get("open"))
                .and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(back.ui.filters.len(), 2);
        let w = back.ui.window.unwrap();
        assert_eq!((w.width, w.height), (Some(1200), Some(800)));
        assert_eq!(
            back.kept["ui"]["window"]
                .get("monitor")
                .and_then(|v| v.as_str()),
            Some("DP-1")
        );
    }

    /// One way to keep what this version doesn't read, in every table:
    /// /settings's sections as well as [ui]; a yolo is still dropped, and
    /// a value cleared here isn't brought back from what was read.
    #[test]
    fn unknown_keys_survive_in_every_section_but_yolo_does_not() {
        let home = tempfile::tempdir().unwrap();
        fs::write(
            Settings::path(home.path()),
            "yolo = true\n[spend]\ndaily_usd = 5.0\nyearly_usd = 900.0\n\
             [approvals]\nyolo = true\nundoable = true\n\
             [observer]\nnotify = false\nquiet_hours = \"22-7\"\n\
             [privacy]\nlevel = \"strict\"\nfuture_mode = 2\n\
             [pricing.\"my/model\"]\ninput_per_million = 1.0\noutput_per_million = 2.0\ncached = 0.1\n",
        )
        .unwrap();
        Settings::modify(home.path(), |s| {
            s.spend.daily_usd = None;
            s.updates.check = Some(false);
        })
        .unwrap();
        let text = fs::read_to_string(Settings::path(home.path())).unwrap();
        let back = Settings::load(home.path()).unwrap();
        assert_eq!(back.spend.daily_usd, None, "cleared stays cleared: {text}");
        assert_eq!(back.updates.check, Some(false));
        assert_eq!(back.approvals.undoable, Some(true));
        assert_eq!(back.observer.notify, Some(false));
        for (table, key) in [
            ("spend", "yearly_usd"),
            ("observer", "quiet_hours"),
            ("privacy", "future_mode"),
        ] {
            assert!(back.kept[table].get(key).is_some(), "{table}.{key}: {text}");
        }
        assert!(
            back.kept["pricing"]["my/model"].get("cached").is_some(),
            "{text}"
        );
        assert!(!text.contains("yolo"), "{text}");
        assert!(!back.kept.contains_key("approvals"), "{text}");
    }

    #[test]
    fn names_are_file_safe() {
        assert!(valid_connection_name("my-box_2"));
        for bad in ["", "../x", "a b", ".hidden", "a/b"] {
            assert!(!valid_connection_name(bad), "{bad}");
        }
    }
}
