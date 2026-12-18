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

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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
    /// `[ui]`, as set in Appearance (`/appearance`, Settings → Appearance).
    /// Each value left out keeps config.toml's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui: Option<UiSettings>,
    /// Keys this version doesn't know (a newer Reeve's), kept as read so a
    /// save here never drops them.
    #[serde(flatten, skip_serializing_if = "BTreeMap::is_empty")]
    pub other: BTreeMap<String, toml::Value>,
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

/// `[ui]` choices made in a front end. Every field is optional: one set
/// here wins over config.toml, one left out keeps it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
    /// `[ui]` keys this version doesn't know (a newer Reeve's, such as a
    /// later `[ui.window]`), kept as read so a save here never drops them.
    #[serde(flatten, skip_serializing_if = "BTreeMap::is_empty")]
    pub other: BTreeMap<String, toml::Value>,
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
                toml::from_str(&text).map_err(|e| Error::Config(format!("{}: {e}", path.display())))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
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
        let text = toml::to_string_pretty(&clean).map_err(|e| Error::Config(e.to_string()))?;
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
        for name in &self.removed_connections {
            // config.toml's default stays, or nothing would route.
            if *name != cfg.default_connection {
                cfg.connections.remove(name);
            }
        }
        if let Some(d) = &self.default_connection {
            if cfg.connections.contains_key(d) {
                cfg.default_connection = d.clone();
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
        if let Some(ui) = &self.ui {
            if let Some(t) = &ui.theme {
                cfg.ui.theme.clone_from(t);
            }
            if let Some(on) = ui.mouse {
                cfg.ui.mouse = on;
            }
            if let Some(on) = ui.animate {
                cfg.ui.animate = on;
            }
        }
        // A model picked in the TUI for the active connection beats a
        // global `model =` from config.toml, or the pick would do nothing.
        if self.models.contains_key(&cfg.default_connection) {
            cfg.model = None;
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
            s.ui.get_or_insert_with(Default::default).theme = Some("light".into());
        })
        .unwrap();
        let cfg = crate::config::load_at(home.path()).unwrap();
        assert_eq!(
            (cfg.ui.theme.as_str(), cfg.ui.mouse, cfg.ui.animate),
            ("light", false, true)
        );
        Settings::modify(home.path(), |s| {
            let ui = s.ui.get_or_insert_with(Default::default);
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
        let ui = s.ui.clone().unwrap();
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
            s.ui.get_or_insert_with(UiSettings::default).animate = Some(false);
        })
        .unwrap();
        let s = Settings::load(home.path()).unwrap();
        let ui = s.ui.clone().unwrap();
        assert_eq!(
            (ui.theme.as_deref(), ui.animate),
            (Some("ink"), Some(false))
        );
        assert_eq!(ui.other["future_key"], toml::Value::Integer(1));
        assert_eq!(
            ui.other["window"].get("width"),
            Some(&toml::Value::Integer(900))
        );
        assert_eq!(s.tray, Some(false));
        assert_eq!(s.other["future_top"], toml::Value::String("x".into()));
        assert_eq!(
            s.other["later"].get("thing"),
            Some(&toml::Value::Boolean(true))
        );
        // And what this version knows isn't read twice into `other`.
        assert!(!s.other.contains_key("ui") && !s.other.contains_key("tray"));
        assert!(!ui.other.contains_key("theme"));
    }

    #[test]
    fn names_are_file_safe() {
        assert!(valid_connection_name("my-box_2"));
        for bad in ["", "../x", "a b", ".hidden", "a/b"] {
            assert!(!valid_connection_name(bad), "{bad}");
        }
    }
}
