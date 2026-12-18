//! Appearance, shared by both front ends: the one list of theme names
//! ([`THEMES`]), what a `[ui] theme` value resolves to, and the one check a
//! new value passes before it's saved. Each front end maps a resolved
//! [`Look`] to its own palette: the TUI's `theme.rs`, the window's CSS
//! variable sets.
//!
//! A name neither knows shows as `auto` with a note in both, so a value
//! written by one front end can never break the other.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use reeve_core::config::UiConfig;

/// A built-in theme name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeName {
    /// What `[ui] theme` holds.
    pub id: &'static str,
    /// What the pickers show.
    pub label: &'static str,
    /// One line on it.
    pub about: &'static str,
}

/// Every theme both front ends offer, in picker order. Custom themes
/// (`custom:<name>`, from `~/.reeve/themes/<name>.toml`) follow them.
pub const THEMES: &[ThemeName] = &[
    ThemeName {
        id: "auto",
        label: "Auto",
        about: "Omarchy's current theme when present; else Slate",
    },
    ThemeName {
        id: "slate",
        label: "Slate",
        about: "cool near-black, sky accents",
    },
    ThemeName {
        id: "ink",
        label: "Ink",
        about: "warm charcoal, the ledger's",
    },
    ThemeName {
        id: "brass",
        label: "Brass",
        about: "deep navy and brass, the original",
    },
    ThemeName {
        id: "light",
        label: "Light",
        about: "dark text on a light ground",
    },
    ThemeName {
        id: "high-contrast",
        label: "High contrast",
        about: "the strongest contrast; emphasis by weight",
    },
    ThemeName {
        id: "omarchy",
        label: "Omarchy",
        about: "Omarchy's current theme, followed live",
    },
];

/// The prefix of a custom theme's name.
pub const CUSTOM: &str = "custom:";

/// The built-in palettes, by id.
pub const BUILTIN: &[&str] = &["slate", "ink", "brass", "light", "high-contrast"];

/// A theme's named colors: Omarchy's `colors.toml`, which custom themes use
/// too. `key = "#rrggbb"` lines; everything else is ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Palette {
    colors: BTreeMap<String, u32>,
}

impl Palette {
    /// Read `colors.toml`.
    pub fn parse(text: &str) -> Self {
        let mut colors = BTreeMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            // A quoted value, maybe followed by a comment.
            let Some(value) = v
                .trim()
                .strip_prefix('"')
                .and_then(|r| r.split_once('"'))
                .map(|(val, _)| val)
            else {
                continue;
            };
            if let Some(c) = hex(value) {
                colors.insert(k.trim().to_string(), c);
            }
        }
        Self { colors }
    }

    /// One color by its key, as `0xrrggbb`.
    pub fn get(&self, key: &str) -> Option<u32> {
        self.colors.get(key).copied()
    }

    /// Every color: (key, `#rrggbb`).
    pub fn css(&self) -> BTreeMap<String, String> {
        self.colors
            .iter()
            .map(|(k, c)| (k.clone(), format!("#{c:06x}")))
            .collect()
    }

    /// A theme can be made from it: it has a background and a foreground.
    pub fn usable(&self) -> bool {
        self.get("background").is_some() && self.get("foreground").is_some()
    }
}

fn hex(v: &str) -> Option<u32> {
    let h = v.trim().strip_prefix('#')?;
    (h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(h, 16).ok())
        .flatten()
}

/// What a theme name shows as now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    /// A built-in palette: one of [`BUILTIN`].
    Builtin(&'static str),
    /// Colors from a file: Omarchy's current theme, or a custom one.
    Palette(Palette),
    /// No palette to follow: the front end's own default (the TUI's Slate;
    /// the window's Slate or Light, by `prefers-color-scheme`).
    Auto,
}

/// One row of a theme picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// What `[ui] theme` holds.
    pub id: String,
    pub label: String,
    pub about: String,
    /// What it shows as on this machine now (the TUI previews it).
    pub look: Look,
}

/// Appearance as both front ends show it: the `[ui]` values in use, what
/// the theme resolved to, and the picker's rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appearance {
    /// `[ui] theme` as set.
    pub theme: String,
    /// What it shows as.
    pub look: Look,
    /// Why it shows as something else (an unknown name, a missing file).
    pub note: Option<String>,
    /// `[ui] mouse`: terminal mouse capture (the TUI's only).
    pub mouse: bool,
    /// `[ui] animate`.
    pub animate: bool,
    /// The picker's rows: [`THEMES`], then each custom theme found.
    pub choices: Vec<Choice>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            look: Look::Auto,
            note: None,
            mouse: true,
            animate: true,
            choices: THEMES
                .iter()
                .map(|t| Choice {
                    id: t.id.into(),
                    label: t.label.into(),
                    about: t.about.into(),
                    look: builtin(t.id).map_or(Look::Auto, Look::Builtin),
                })
                .collect(),
        }
    }
}

impl Appearance {
    /// Read the `[ui]` values and the files they name. `reeve_home` holds
    /// `themes/`; `home` is the person's, where Omarchy keeps its state.
    pub fn read(ui: &UiConfig, reeve_home: &Path, home: Option<&Path>) -> Self {
        let (look, note) = resolve(&ui.theme, reeve_home, home);
        Self {
            theme: ui.theme.clone(),
            look,
            note,
            mouse: ui.mouse,
            animate: ui.animate,
            choices: choices(reeve_home, home),
        }
    }

    /// The picker row the setting is (custom themes by either spelling).
    pub fn chosen(&self) -> usize {
        let want = normalize(&self.theme);
        self.choices.iter().position(|c| c.id == want).unwrap_or(0)
    }
}

/// `name` as the picker spells it: a bare custom name gets its prefix.
fn normalize(name: &str) -> String {
    let n = name.trim();
    if n.is_empty() {
        "auto".into()
    } else if THEMES.iter().any(|t| t.id == n) || n.starts_with(CUSTOM) {
        n.into()
    } else {
        format!("{CUSTOM}{n}")
    }
}

fn builtin(id: &str) -> Option<&'static str> {
    BUILTIN.iter().copied().find(|b| *b == id)
}

/// A custom theme's name is a file name under `themes/`.
fn file_safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Where a custom theme's colors are.
pub fn custom_file(reeve_home: &Path, name: &str) -> PathBuf {
    reeve_home.join("themes").join(format!("{name}.toml"))
}

/// Omarchy's current `colors.toml`, newest layout first.
pub fn omarchy_files(home: Option<&Path>) -> Vec<PathBuf> {
    home.map(|h| {
        vec![
            // Omarchy 4, then earlier releases.
            h.join(".local/state/omarchy/current/theme/colors.toml"),
            h.join(".config/omarchy/current/theme/colors.toml"),
        ]
    })
    .unwrap_or_default()
}

fn read_palette(files: &[PathBuf]) -> Option<Palette> {
    files
        .iter()
        .find_map(|f| std::fs::read_to_string(f).ok())
        .map(|t| Palette::parse(&t))
        .filter(Palette::usable)
}

/// Omarchy's current theme, when Omarchy is here.
pub fn omarchy(home: Option<&Path>) -> Option<Palette> {
    read_palette(&omarchy_files(home))
}

/// Custom themes found in `reeve_home/themes`, by name, sorted.
pub fn custom_names(reeve_home: &Path) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(reeve_home.join("themes")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = dir
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".toml")?;
            file_safe(stem).then(|| stem.to_string())
        })
        .collect();
    names.sort();
    names
}

/// The picker's rows: [`THEMES`], then each custom theme found.
pub fn choices(reeve_home: &Path, home: Option<&Path>) -> Vec<Choice> {
    let omarchy = omarchy(home);
    let mut out: Vec<Choice> = THEMES
        .iter()
        .map(|t| {
            let (look, about) = match t.id {
                "auto" => (
                    omarchy.clone().map_or(Look::Auto, Look::Palette),
                    t.about.to_string(),
                ),
                "omarchy" => match &omarchy {
                    Some(p) => (Look::Palette(p.clone()), t.about.to_string()),
                    None => (
                        Look::Auto,
                        "not found on this machine: shows as auto".into(),
                    ),
                },
                id => (
                    builtin(id).map_or(Look::Auto, Look::Builtin),
                    t.about.to_string(),
                ),
            };
            Choice {
                id: t.id.into(),
                label: t.label.into(),
                about,
                look,
            }
        })
        .collect();
    for name in custom_names(reeve_home) {
        let path = custom_file(reeve_home, &name);
        let palette = read_palette(std::slice::from_ref(&path));
        let about = if palette.is_some() {
            format!("~/.reeve/themes/{name}.toml")
        } else {
            format!("~/.reeve/themes/{name}.toml has no background and foreground")
        };
        out.push(Choice {
            id: format!("{CUSTOM}{name}"),
            label: name,
            about,
            look: palette.map_or(Look::Auto, Look::Palette),
        });
    }
    out
}

/// The one check a new `[ui] theme` passes, in both front ends: a name
/// from [`THEMES`], or a custom theme whose file is there and has a
/// background and a foreground. Gives the name to save (a bare custom name
/// gets its `custom:` prefix).
pub fn validate_theme(name: &str, reeve_home: &Path) -> Result<String, String> {
    let n = name.trim();
    if THEMES.iter().any(|t| t.id == n) {
        return Ok(n.to_string());
    }
    let custom = n.strip_prefix(CUSTOM).unwrap_or(n);
    if !file_safe(custom) {
        return Err(format!("no theme called \"{n}\""));
    }
    let path = custom_file(reeve_home, custom);
    match std::fs::read_to_string(&path) {
        Ok(text) if Palette::parse(&text).usable() => Ok(format!("{CUSTOM}{custom}")),
        Ok(_) => Err(format!(
            "~/.reeve/themes/{custom}.toml needs a background and a foreground color"
        )),
        Err(_) => Err(format!(
            "no theme called \"{n}\": choose one of {}, or put a colors.toml in ~/.reeve/themes/{custom}.toml",
            THEMES.iter().map(|t| t.id).collect::<Vec<_>>().join(", ")
        )),
    }
}

/// What a `[ui] theme` value shows as, and why it isn't what it says when
/// it can't be. Unknown names and missing files show as `auto`.
pub fn resolve(name: &str, reeve_home: &Path, home: Option<&Path>) -> (Look, Option<String>) {
    let n = name.trim();
    let auto = || omarchy(home).map_or(Look::Auto, Look::Palette);
    match n {
        "" | "auto" => (auto(), None),
        "omarchy" => match omarchy(home) {
            Some(p) => (Look::Palette(p), None),
            None => (
                Look::Auto,
                Some(
                    "theme \"omarchy\": Omarchy's current theme wasn't found, so it shows as auto"
                        .into(),
                ),
            ),
        },
        id if builtin(id).is_some() => (Look::Builtin(builtin(id).unwrap_or("slate")), None),
        other => {
            let custom = other.strip_prefix(CUSTOM).unwrap_or(other);
            if !file_safe(custom) {
                return (
                    auto(),
                    Some(format!(
                        "theme \"{other}\" isn't one Reeve knows, so it shows as auto"
                    )),
                );
            }
            match std::fs::read_to_string(custom_file(reeve_home, custom)) {
                Ok(text) => {
                    let p = Palette::parse(&text);
                    if p.usable() {
                        (Look::Palette(p), None)
                    } else {
                        (
                            auto(),
                            Some(format!(
                                "theme \"{other}\": ~/.reeve/themes/{custom}.toml has no background and foreground, so it shows as auto"
                            )),
                        )
                    }
                }
                Err(_) => (
                    auto(),
                    Some(format!(
                        "theme \"{other}\" isn't one Reeve knows (no ~/.reeve/themes/{custom}.toml), so it shows as auto"
                    )),
                ),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKYO: &str = "background = \"#1a1b26\"\nforeground = \"#a9b1d6\"   # note\naccent = \"#7aa2f7\"\nmode = \"dark\"\n";

    fn dirs() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let (home, reeve) = (d.path().join("home"), d.path().join("reeve"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(reeve.join("themes")).unwrap();
        (d, home, reeve)
    }

    #[test]
    fn the_list_is_the_one_both_front_ends_offer() {
        let ids: Vec<&str> = THEMES.iter().map(|t| t.id).collect();
        assert_eq!(
            ids,
            [
                "auto",
                "slate",
                "ink",
                "brass",
                "light",
                "high-contrast",
                "omarchy"
            ]
        );
        for b in BUILTIN {
            assert!(ids.contains(b), "{b}");
        }
    }

    #[test]
    fn palettes_read_omarchys_colors_toml() {
        let p = Palette::parse(TOKYO);
        assert_eq!(p.get("foreground"), Some(0xa9b1d6));
        assert_eq!(p.get("mode"), None, "not a color");
        assert!(p.usable());
        assert_eq!(p.css().get("accent").map(String::as_str), Some("#7aa2f7"));
        assert!(!Palette::parse("accent = \"#ffffff\"").usable());
    }

    #[test]
    fn validation_takes_the_list_and_custom_themes_that_exist() {
        let (_d, _home, reeve) = dirs();
        for t in THEMES {
            assert_eq!(validate_theme(t.id, &reeve).as_deref(), Ok(t.id));
        }
        assert!(validate_theme("tokyo", &reeve).is_err(), "no file yet");
        assert!(validate_theme("custom:tokyo", &reeve).is_err());
        std::fs::write(custom_file(&reeve, "tokyo"), TOKYO).unwrap();
        assert_eq!(
            validate_theme("tokyo", &reeve).as_deref(),
            Ok("custom:tokyo")
        );
        assert_eq!(
            validate_theme("custom:tokyo", &reeve).as_deref(),
            Ok("custom:tokyo")
        );
        std::fs::write(custom_file(&reeve, "half"), "accent = \"#ffffff\"").unwrap();
        let e = validate_theme("custom:half", &reeve).unwrap_err();
        assert!(e.contains("background"), "{e}");
        for bad in [
            "",
            "../x",
            "custom:../../etc/passwd",
            "a/b",
            ".hidden",
            "Dracula!",
        ] {
            assert!(validate_theme(bad, &reeve).is_err(), "{bad}");
        }
    }

    #[test]
    fn unknown_names_show_as_auto_with_a_note() {
        let (_d, home, reeve) = dirs();
        for name in ["purple", "custom:gone", "../x"] {
            let (look, note) = resolve(name, &reeve, Some(&home));
            assert_eq!(look, Look::Auto, "{name}");
            let note = note.unwrap();
            assert!(
                note.contains("shows as auto") && note.contains(name),
                "{note}"
            );
        }
        let (look, note) = resolve("omarchy", &reeve, Some(&home));
        assert_eq!(look, Look::Auto);
        assert!(note.unwrap().contains("Omarchy"));
        for b in BUILTIN {
            assert_eq!(resolve(b, &reeve, Some(&home)), (Look::Builtin(b), None));
        }
        assert_eq!(resolve("", &reeve, Some(&home)), (Look::Auto, None));
    }

    #[test]
    fn auto_and_omarchy_follow_omarchys_current_theme() {
        let (_d, home, reeve) = dirs();
        let cur = home.join(".local/state/omarchy/current/theme");
        std::fs::create_dir_all(&cur).unwrap();
        std::fs::write(cur.join("colors.toml"), TOKYO).unwrap();
        let want = Look::Palette(Palette::parse(TOKYO));
        assert_eq!(resolve("auto", &reeve, Some(&home)), (want.clone(), None));
        assert_eq!(
            resolve("omarchy", &reeve, Some(&home)),
            (want.clone(), None)
        );
        // An unknown name falls back to auto, which is Omarchy here.
        assert_eq!(resolve("nope", &reeve, Some(&home)).0, want);
    }

    #[test]
    fn custom_themes_join_the_picker_and_resolve() {
        let (_d, home, reeve) = dirs();
        std::fs::write(custom_file(&reeve, "tokyo"), TOKYO).unwrap();
        std::fs::write(reeve.join("themes/notes.txt"), "not a theme").unwrap();
        let ui = UiConfig {
            theme: "tokyo".into(),
            ..UiConfig::default()
        };
        let a = Appearance::read(&ui, &reeve, Some(&home));
        assert_eq!(a.note, None);
        assert_eq!(a.look, Look::Palette(Palette::parse(TOKYO)));
        let ids: Vec<&str> = a.choices.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), THEMES.len() + 1, "{ids:?}");
        assert_eq!(ids.last(), Some(&"custom:tokyo"));
        assert_eq!(a.chosen(), THEMES.len(), "a bare name finds its row");
        let omarchy = &a.choices[6];
        assert_eq!(omarchy.look, Look::Auto);
        assert!(omarchy.about.contains("not found"), "{}", omarchy.about);
    }
}
