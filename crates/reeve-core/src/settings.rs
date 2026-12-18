//! `~/.reeve/settings.toml`: choices made inside the TUI (default
//! connection, a model per connection, connections added from
//! `/providers`). Layered over `config.toml`, which Reeve never rewrites.

use std::collections::BTreeMap;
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
    /// What the front ends remember between starts: `[ui.window]` (the
    /// window's geometry) and `[ui.filters]` (each list's filter).
    #[serde(skip_serializing_if = "UiSettings::is_empty")]
    pub ui: UiSettings,
    /// Tables and keys this version doesn't know (written by a newer
    /// Reeve), kept as they are so a save doesn't drop them.
    #[serde(flatten)]
    pub extra: BTreeMap<String, toml::Value>,
}

/// `[ui]` in `settings.toml`: remembered state, not configuration. It is
/// never read from `config.toml`. It's read leniently: a value of the
/// wrong type (written by hand) is dropped here rather than failing the
/// whole file, and each value that does parse is checked again where it's
/// used (`reeve_app::remember`), so nonsense never breaks a start. Keys
/// this version doesn't know are kept.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct UiSettings {
    /// The window's size, position and pane widths (the window only: the
    /// terminal fills whatever it's given).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowState>,
    /// The filter last picked on each list, by screen (`activity`,
    /// `findings`): a name from that screen's filters.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub filters: BTreeMap<String, String>,
    /// Keys this version doesn't know (a newer Reeve's), kept as written.
    #[serde(flatten)]
    pub extra: BTreeMap<String, toml::Value>,
}

impl UiSettings {
    /// Nothing remembered: the table is left out of the file.
    pub fn is_empty(&self) -> bool {
        self.window.is_none() && self.filters.is_empty() && self.extra.is_empty()
    }

    /// Read from whatever `[ui]` holds, keeping what makes sense.
    fn from_value(v: toml::Value) -> Self {
        let toml::Value::Table(t) = v else {
            return Self::default();
        };
        let mut ui = Self::default();
        for (k, v) in t {
            match k.as_str() {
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
                _ => {
                    ui.extra.insert(k, v);
                }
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
    /// Keys this version doesn't know, kept as written.
    #[serde(flatten)]
    pub extra: BTreeMap<String, toml::Value>,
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
                _ => {
                    w.extra.insert(k, v);
                }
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
                ..WindowState::default()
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
            back.extra.get("future").and_then(|v| v.as_str()),
            Some("yes")
        );
        let later = back.extra.get("later").and_then(|v| v.as_table()).unwrap();
        assert!(later.get("when").unwrap().is_datetime());
        assert_eq!(later.get("list").unwrap().as_array().unwrap().len(), 2);
        assert_eq!(
            back.ui.extra.get("theme").and_then(|v| v.as_str()),
            Some("ink")
        );
        assert_eq!(
            back.ui
                .extra
                .get("sidebar")
                .and_then(|v| v.get("open"))
                .and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(back.ui.filters.len(), 2);
        let w = back.ui.window.unwrap();
        assert_eq!((w.width, w.height), (Some(1200), Some(800)));
        assert_eq!(
            w.extra.get("monitor").and_then(|v| v.as_str()),
            Some("DP-1")
        );
    }

    #[test]
    fn names_are_file_safe() {
        assert!(valid_connection_name("my-box_2"));
        for bad in ["", "../x", "a b", ".hidden", "a/b"] {
            assert!(!valid_connection_name(bad), "{bad}");
        }
    }
}
