//! `~/.reeve/settings.toml`: choices made inside the TUI (default
//! connection, a model per connection, connections added from
//! `/providers`). Layered over `config.toml`, which Reeve never rewrites.

use std::collections::BTreeMap;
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
    /// What the front ends remember between starts: `[ui.window]` (the
    /// window's geometry) and `[ui.filters]` (each list's filter).
    #[serde(skip_serializing_if = "UiSettings::is_empty")]
    pub ui: UiSettings,
}

/// `[ui]` in `settings.toml`: remembered state, not configuration. It is
/// never read from `config.toml`; each value is checked where it's used
/// (`reeve_app::remember`), so one written by hand that makes no sense is
/// ignored rather than breaking a start.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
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
        self.window.is_none() && self.filters.is_empty()
    }
}

/// `[ui.window]`: in the display's own (physical) pixels, as the window
/// system reports them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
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
            format!("# Written by Reeve's TUI. Edit config.toml instead.\n{text}").as_bytes(),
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
    fn names_are_file_safe() {
        assert!(valid_connection_name("my-box_2"));
        for bad in ["", "../x", "a b", ".hidden", "a/b"] {
            assert!(!valid_connection_name(bad), "{bad}");
        }
    }
}
