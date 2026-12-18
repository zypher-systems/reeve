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
    /// `[ui]`, as set in Appearance (`/appearance`, Settings → Appearance).
    /// Each value left out keeps config.toml's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui: Option<UiSettings>,
    /// Keys this version doesn't know (a newer Reeve's), kept as read so a
    /// save here never drops them.
    #[serde(flatten, skip_serializing_if = "BTreeMap::is_empty")]
    pub other: BTreeMap<String, toml::Value>,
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
