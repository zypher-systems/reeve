//! `/settings`: what `config.toml` sets, changed from either front end.
//!
//! One list of fields ([`fields`]) and one check for each ([`validate`]),
//! used by the terminal's form ([`SettingsPanel`]) and the window's page
//! alike, so both accept and refuse the same values. What passes the check
//! is a [`Change`], which goes into `settings.toml` (layered over
//! `config.toml`, which is never rewritten; see `reeve_core::settings`).
//!
//! Rules both front ends get from here:
//! - Raising a spend cap (or turning one off) asks first, with today's
//!   spend beside it ([`Change::raise`]).
//! - A price must name both input and output: a model with a half-known
//!   price would count as cheaper than it is. Taking a price away leaves
//!   the model unknown, which fails closed.
//! - Keys never come here, and neither does a YOLO default.

use crate::key::{KeyCode, KeyEvent, KeyModifiers};
use crate::overlay::Action;
use reeve_core::config::{Config, PriceOverride};
use reeve_core::orders::Order;
use reeve_core::settings::Settings;
use reeve_core::spend::PriceBook;
use std::path::Path;

/// The sections of `/settings` and of the window's Settings page, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Connections,
    Approvals,
    Spend,
    Privacy,
    Observer,
    /// Themes, mouse and animation: [`crate::appearance::AppearancePanel`]
    /// hosted in the form ([`SettingsPanel::appearance`]), with its live
    /// preview; the window draws it from `View::appearance`.
    Appearance,
    Updates,
}

impl Section {
    /// Every section, in order.
    pub const ALL: [Section; 7] = [
        Section::Connections,
        Section::Approvals,
        Section::Spend,
        Section::Privacy,
        Section::Observer,
        Section::Appearance,
        Section::Updates,
    ];

    /// The id the window's page uses (`sec-<id>`).
    pub fn id(self) -> &'static str {
        match self {
            Section::Connections => "connections",
            Section::Approvals => "approvals",
            Section::Spend => "spend",
            Section::Privacy => "privacy",
            Section::Observer => "observer",
            Section::Appearance => "appearance",
            Section::Updates => "updates",
        }
    }

    /// Its heading.
    pub fn title(self) -> &'static str {
        match self {
            Section::Connections => "Connections",
            Section::Approvals => "Approvals",
            Section::Spend => "Spend",
            Section::Privacy => "Privacy",
            Section::Observer => "Observer",
            Section::Appearance => "Appearance",
            Section::Updates => "Updates",
        }
    }

    /// The section with this id.
    pub fn named(id: &str) -> Option<Section> {
        Section::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// How a field is edited.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// On or off. Its value is `on` or `off`.
    Toggle,
    /// A number, typed in `unit` (`$`, `%`, `min`, `°C`).
    Number {
        unit: &'static str,
        min: f64,
        max: f64,
        step: f64,
    },
    /// One of these (value, what it means).
    Choice(&'static [(&'static str, &'static str)]),
    /// Free text, checked by [`validate`].
    Text { placeholder: &'static str },
}

/// One setting, with its value now.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// What [`validate`] is asked about: `spend.daily_usd`,
    /// `connection:<name>`, `pricing:<model>`, `pricing:+` (a new price)…
    pub key: String,
    pub section: Section,
    pub label: String,
    /// One line on what it does.
    pub about: String,
    pub kind: Kind,
    /// The value now, as typed (a percentage as 90, not 0.9).
    pub value: String,
    /// The row can be taken away: a connection, a price, a mount's level.
    pub removable: bool,
}

/// Reasoning effort.
pub const REASONING: &[(&str, &str)] = &[
    ("default", "the provider's own"),
    ("low", "low"),
    ("medium", "medium"),
    ("high", "high"),
];

/// Most words to mask, and the longest one.
const TERMS_MAX: usize = 100;
const TERM_LEN: usize = 64;
/// The longest value typed into a field.
pub const VALUE_MAX: usize = 300;

const USD: Kind = Kind::Number {
    unit: "$",
    min: 0.0,
    max: 10_000.0,
    step: 0.5,
};

/// A number as it's typed: no trailing zeros.
pub fn num(x: f64) -> String {
    let s = format!("{x:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

fn onoff(b: bool) -> String {
    if b { "on" } else { "off" }.into()
}

/// A price as the field shows it: `input / output [/ cache read / cache write]`.
fn price_text(p: &PriceOverride) -> String {
    let opt = |x: Option<f64>| x.map(num).unwrap_or_else(|| "-".into());
    let mut s = format!(
        "{} / {}",
        opt(p.input_per_million),
        opt(p.output_per_million)
    );
    if p.cache_read_per_million.is_some() || p.cache_write_per_million.is_some() {
        s.push_str(&format!(
            " / {} / {}",
            opt(p.cache_read_per_million),
            opt(p.cache_write_per_million)
        ));
    }
    s
}

/// Every setting the front ends offer, with its value in `cfg`.
pub fn fields(cfg: &Config) -> Vec<Field> {
    let mut out = Vec::new();
    let mut add = |key: &str, section, label: &str, about: &str, kind, value: String| {
        out.push(Field {
            key: key.into(),
            section,
            label: label.into(),
            about: about.into(),
            kind,
            value,
            removable: false,
        });
    };
    use Section::*;
    add(
        "reasoning",
        Connections,
        "Reasoning effort",
        "Sent to OpenRouter and Anthropic: more thinking costs more",
        Kind::Choice(REASONING),
        cfg.reasoning_effort().unwrap_or_else(|| "default".into()),
    );
    add(
        "approvals.undoable",
        Approvals,
        "Undoable changes run without asking",
        "File writes, edits and moves Reeve keeps a copy of. System changes still ask",
        Kind::Toggle,
        onoff(cfg.approvals.undoable),
    );
    add(
        "approvals.password_minutes",
        Approvals,
        "Remember sudo's password for",
        "In memory only, gone when Reeve quits; 0 asks every step. From the next start",
        Kind::Number {
            unit: "min",
            min: 0.0,
            max: 120.0,
            step: 1.0,
        },
        cfg.approvals.password_minutes.to_string(),
    );
    add(
        "snapshots.enabled",
        Approvals,
        "Snapshots around root changes",
        "A snapper pre/post pair, where snapper has a config for /",
        Kind::Toggle,
        onoff(cfg.snapshots.enabled),
    );
    add(
        "spend.session_usd",
        Spend,
        "Session cap",
        "Stops a session at this much; 0 is no cap",
        USD,
        num(cfg.spend.session_usd),
    );
    add(
        "spend.daily_usd",
        Spend,
        "Daily cap",
        "Stops all of Reeve's work, the observer's too, for the day; 0 is no cap",
        USD,
        num(cfg.spend.daily_usd),
    );
    add(
        "spend.monthly_usd",
        Spend,
        "Monthly cap",
        "Stops all of Reeve's work for the month; 0 is no cap",
        USD,
        num(cfg.spend.monthly_usd),
    );
    add(
        "spend.warn_usd",
        Spend,
        "Warn past",
        "The spend panel warns once a session passes this",
        USD,
        num(cfg.spend.warn_usd),
    );
    add(
        "privacy.terms",
        Privacy,
        "Your own words to mask",
        "A company, a project, a name: masked everywhere, comma-separated",
        Kind::Text {
            placeholder: "e.g. acme, project-x",
        },
        cfg.privacy.terms.join(", "),
    );
    let pct = Kind::Number {
        unit: "%",
        min: 50.0,
        max: 99.0,
        step: 1.0,
    };
    add(
        "observer.notify",
        Observer,
        "Notify when a fix is ready",
        "A desktop notification when a proposed fix is drafted, or an order needs you",
        Kind::Toggle,
        onoff(cfg.observer.notify),
    );
    add(
        "observer.notify_findings",
        Observer,
        "Notify for findings too",
        "Off: findings wait in Findings",
        Kind::Toggle,
        onoff(cfg.observer.notify_findings),
    );
    add(
        "observer.notify_every_minutes",
        Observer,
        "At most one findings notification every",
        "New ones in between share it",
        Kind::Number {
            unit: "min",
            min: 1.0,
            max: 1440.0,
            step: 1.0,
        },
        cfg.observer.notify_every_minutes.to_string(),
    );
    add(
        "observer.disk_warn",
        Observer,
        "Disk warning at",
        "Of a disk used; 7 points more is critical",
        pct.clone(),
        num((cfg.observer.disk_warn * 100.0).round()),
    );
    for (mount, level) in &cfg.observer.disk_warn_mounts {
        out.push(Field {
            key: format!("disk_warn:{mount}"),
            section: Observer,
            label: format!("Disk warning for {mount}"),
            about: "This mount's own level".into(),
            kind: pct.clone(),
            value: num((level * 100.0).round()),
            removable: true,
        });
    }
    let mut add = |key: &str, section, label: &str, about: &str, kind, value: String| {
        out.push(Field {
            key: key.into(),
            section,
            label: label.into(),
            about: about.into(),
            kind,
            value,
            removable: false,
        });
    };
    add(
        "disk_warn:+",
        Observer,
        "A mount's own level",
        "A mount point and a percentage",
        Kind::Text {
            placeholder: "e.g. /home 95",
        },
        String::new(),
    );
    add(
        "observer.temp_warn",
        Observer,
        "CPU temperature warning at",
        "When it stays there",
        Kind::Number {
            unit: "°C",
            min: 40.0,
            max: 120.0,
            step: 1.0,
        },
        num(f64::from(cfg.observer.temp_warn)),
    );
    add(
        "memory.survey",
        Observer,
        "Survey this machine",
        "Read-only commands on first run and weekly, so Reeve knows the machine",
        Kind::Toggle,
        onoff(cfg.memory.survey),
    );
    add(
        "memory.auto_reflect",
        Observer,
        "Learn from each session",
        "One model call when a session ends",
        Kind::Toggle,
        onoff(cfg.memory.auto_reflect),
    );
    add(
        "tray.enabled",
        Observer,
        "Tray icon",
        "Reeve's icon in the desktop's tray while reeved runs (with the window installed)",
        Kind::Toggle,
        onoff(cfg.tray.enabled),
    );
    add(
        "updates.check",
        Updates,
        "Check for new releases",
        "reeved asks codevault every 12 hours (or Reeve, when reeved isn't running)",
        Kind::Toggle,
        onoff(cfg.updates.check),
    );
    for (model, p) in &cfg.pricing {
        out.push(Field {
            key: format!("pricing:{model}"),
            section: Spend,
            label: format!("Price of {model}"),
            about: "$ per million tokens: input / output [/ cache read / cache write]".into(),
            kind: Kind::Text {
                placeholder: "input / output",
            },
            value: price_text(p),
            removable: true,
        });
    }
    out.push(Field {
        key: "pricing:+".into(),
        section: Spend,
        label: "A model's price".into(),
        about: "For a model with no live price: its id, then $ per million in and out".into(),
        kind: Kind::Text {
            placeholder: "e.g. my-model 0.5 1.5",
        },
        value: String::new(),
        removable: false,
    });
    for (name, c) in &cfg.connections {
        let mut about = c.kind.clone();
        if *name == cfg.default_connection {
            about.push_str(" · in use");
        }
        out.push(Field {
            key: format!("connection:{name}"),
            section: Connections,
            label: name.clone(),
            about,
            kind: Kind::Text {
                placeholder: "http(s)://host/v1",
            },
            value: c.base_url.clone(),
            removable: true,
        });
    }
    // The sections' order, the order of each section's own rows kept.
    out.sort_by_key(|f| Section::ALL.iter().position(|s| *s == f.section));
    out
}

/// A spend cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    Session,
    Daily,
    Monthly,
}

impl Cap {
    /// In words.
    pub fn name(self) -> &'static str {
        match self {
            Cap::Session => "session cap",
            Cap::Daily => "daily cap",
            Cap::Monthly => "monthly cap",
        }
    }

    fn get(self, cfg: &Config) -> f64 {
        match self {
            Cap::Session => cfg.spend.session_usd,
            Cap::Daily => cfg.spend.daily_usd,
            Cap::Monthly => cfg.spend.monthly_usd,
        }
    }
}

/// A checked change to one setting.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Cap(Cap, f64),
    Warn(f64),
    Terms(Vec<String>),
    Notify(bool),
    NotifyFindings(bool),
    NotifyEvery(u32),
    DiskWarn(f64),
    /// A mount's own level (0–1), or `None` to take it away.
    MountWarn(String, Option<f64>),
    TempWarn(f32),
    Undoable(bool),
    PasswordMinutes(u64),
    Snapshots(bool),
    Survey(bool),
    AutoReflect(bool),
    UpdatesCheck(bool),
    Reasoning(String),
    /// A model's price, or `None` to take it away.
    Price(String, Option<PriceOverride>),
    Tray(bool),
    /// A connection's new address.
    Address(String, String),
}

fn flag(text: &str) -> Result<bool, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Ok(true),
        "off" | "false" | "no" | "0" => Ok(false),
        other => Err(format!("{other:?} isn't on or off")),
    }
}

fn number(text: &str, what: &str, min: f64, max: f64, unit: &str) -> Result<f64, String> {
    let t = text
        .trim()
        .trim_start_matches('$')
        .trim_end_matches('%')
        .trim();
    let x: f64 = t
        .parse()
        .map_err(|_| format!("the {what} must be a number"))?;
    if !x.is_finite() || x < min || x > max {
        let (lo, hi) = (num(min), num(max));
        return Err(match unit {
            "$" => format!("the {what} must be between ${lo} and ${hi}"),
            u => format!("the {what} must be between {lo} and {hi} {u}"),
        });
    }
    Ok(x)
}

fn whole(text: &str, what: &str, min: u64, max: u64, unit: &str) -> Result<u64, String> {
    let x = number(text, what, min as f64, max as f64, unit)?;
    if x.fract() != 0.0 {
        return Err(format!("the {what} must be a whole number of {unit}"));
    }
    Ok(x as u64)
}

fn cents(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// A mount point: absolute, plain, no spaces.
fn mount(text: &str) -> Result<String, String> {
    let m = text.trim();
    let ok = m.starts_with('/')
        && m.len() <= 200
        && !m.chars().any(|c| c.is_whitespace() || c.is_control())
        && !m.split('/').any(|part| part == "..");
    if ok {
        Ok(m.to_string())
    } else {
        Err(format!("{m:?} isn't a mount point (like /home)"))
    }
}

/// A model id for a price: what an API names a model.
fn model_id(text: &str) -> Result<String, String> {
    let m = text.trim();
    let ok = !m.is_empty()
        && m.len() <= 200
        && m.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:@+".contains(c));
    if ok {
        Ok(m.to_string())
    } else {
        Err(format!("{m:?} isn't a model id"))
    }
}

/// Dollars per million tokens: input and output, then optionally cache
/// reads and writes. Both of the first two are needed: a missing one would
/// count as free.
fn price(parts: &[&str]) -> Result<PriceOverride, String> {
    if !(2..=4).contains(&parts.len()) {
        return Err("a price is input and output, $ per million tokens (then cache read and cache write, if you like)".into());
    }
    let each = |i: usize, what: &str| -> Result<Option<f64>, String> {
        match parts.get(i) {
            None | Some(&"-") => Ok(None),
            Some(t) => number(t, what, 0.0, 10_000.0, "$").map(Some),
        }
    };
    let p = PriceOverride {
        input_per_million: each(0, "input price")?,
        output_per_million: each(1, "output price")?,
        cache_read_per_million: each(2, "cache read price")?,
        cache_write_per_million: each(3, "cache write price")?,
    };
    if p.input_per_million.is_none() || p.output_per_million.is_none() {
        return Err(
            "a price needs both input and output: a missing one would count as free".into(),
        );
    }
    Ok(p)
}

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| c.is_whitespace() || c == '/' || c == ',')
        .filter(|w| !w.is_empty())
        .collect()
}

/// A connection's new address, checked as the client will dial it: a web
/// address, and for a `local` connection one on this machine (local turns
/// masking off and counts the calls as free).
pub fn check_address(cfg: &Config, name: &str, url: &str) -> Result<String, String> {
    let conn = cfg
        .connections
        .get(name)
        .ok_or_else(|| format!("there's no connection called {name}"))?;
    let url = url.trim().trim_end_matches('/').to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("the address must start with http:// or https://".into());
    }
    if url.len() > VALUE_MAX || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("that isn't an address".into());
    }
    let Ok(parsed) = url::Url::parse(&url) else {
        return Err("that isn't an address Reeve can read".into());
    };
    // settings.toml keeps no secrets: a key goes in the key entry.
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(
            "an address can't carry a name or password: set the key in /providers (Connections in the window)".into(),
        );
    }
    let mut c = conn.clone();
    c.base_url = url.clone();
    if let Some(host) = c.local_url_problem() {
        return Err(format!(
            "{name} is a local connection, and {host} isn't this machine: a local connection isn't masked and counts as free"
        ));
    }
    Ok(url)
}

/// Whether a connection may be removed: it exists, and isn't the one in
/// use, the drafter's, or one a standing order names (whose runs would
/// otherwise quietly do nothing).
pub fn check_removal(cfg: &Config, orders: &[Order], name: &str) -> Result<(), String> {
    if !cfg.connections.contains_key(name) {
        return Err(format!("there's no connection called {name}"));
    }
    if cfg.default_connection == name {
        return Err(format!(
            "{name} is the connection in use: use another one first"
        ));
    }
    if cfg.observer.drafter.connection.as_deref() == Some(name) {
        return Err(format!(
            "the drafter uses {name}: give the drafter another connection first"
        ));
    }
    if let Some(o) = orders
        .iter()
        .find(|o| o.connection.as_deref() == Some(name))
    {
        let label = if o.name.is_empty() { &o.id } else { &o.name };
        return Err(format!(
            "the standing order {label} uses {name}: give it another connection first"
        ));
    }
    Ok(())
}

/// Why [`save_setting`] or [`save_removal`] wrote nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum Refused {
    /// The value doesn't pass [`validate`] (or [`check_removal`]), or
    /// the saved settings couldn't be read.
    Invalid(String),
    /// It raises a cap from what's saved now: asked about first.
    Raise(Cap, f64, f64),
}

/// The saved settings as they are under the lock: config.toml, then
/// `s` (what `settings.toml` holds now) over it.
fn saved_config(home: &Path) -> Result<Config, Refused> {
    reeve_core::config::load_at(home).map_err(|e| Refused::Invalid(e.to_string()))
}

/// Check `key = text` and save it, both under `settings.toml`'s lock and
/// against what's saved now, not against what this process loaded
/// earlier: another Reeve (the terminal beside the window) may have
/// changed it since. A raise from what's saved is refused unless
/// `agreed_from` is the level the user agreed to raise from. `live` holds
/// the catalogs' prices this process has read ([`check_price`]).
pub fn save_setting(
    home: &Path,
    key: &str,
    text: &str,
    agreed_from: Option<f64>,
    live: &PriceBook,
) -> reeve_core::Result<Result<Change, Refused>> {
    Settings::try_modify(home, |s| {
        let cfg = saved_config(home)?;
        let change = validate(&cfg, key, text).map_err(Refused::Invalid)?;
        check_price(live, &change).map_err(Refused::Invalid)?;
        if let Some((cap, from, to)) = change.raise(&cfg) {
            if agreed_from != Some(from) {
                return Err(Refused::Raise(cap, from, to));
            }
        }
        change.apply(s, &cfg);
        Ok(change)
    })
}

/// A price of your own is for a model with no live price. One below the
/// price a catalog lists would count that model's calls as cheaper than
/// they are, and let them past the caps without the question a raised cap
/// asks, so it's refused. One at or above the live price only counts more.
pub fn check_price(live: &PriceBook, change: &Change) -> Result<(), String> {
    let Change::Price(model, Some(p)) = change else {
        return Ok(());
    };
    let Some(r) = live.rates(model) else {
        return Ok(());
    };
    let below = |mine: Option<f64>, theirs: f64| mine.is_some_and(|m| m < theirs);
    let low = below(p.input_per_million, r.input_per_million)
        || below(p.output_per_million, r.output_per_million)
        || r.cache_read_per_million
            .is_some_and(|t| below(p.cache_read_per_million, t))
        || r.cache_write_per_million
            .is_some_and(|t| below(p.cache_write_per_million, t));
    if low {
        return Err(format!(
            "{model} has a live price, {}: a lower one would count its calls as cheaper than they are, past the spend caps",
            reeve_core::spend::format_rates(Some(r))
        ));
    }
    Ok(())
}

/// [`check_removal`] and [`remove_connection`] under the lock, against
/// what's saved now and the standing orders as they are.
pub fn save_removal(home: &Path, name: &str) -> reeve_core::Result<Result<(), Refused>> {
    Settings::try_modify(home, |s| {
        let cfg = saved_config(home)?;
        let orders = reeve_core::orders::Orders::new(home).load().0;
        check_removal(&cfg, &orders, name).map_err(Refused::Invalid)?;
        remove_connection(s, name);
        // The removal has to take: the caller deletes the stored key next.
        let mut after = cfg.clone();
        s.apply(&mut after);
        if after.connections.contains_key(name) {
            return Err(Refused::Invalid(format!("{name} can't be removed now")));
        }
        Ok(())
    })
}

/// Take a connection away in `s` (its address change and model go too).
pub fn remove_connection(s: &mut Settings, name: &str) {
    s.connections.remove(name);
    s.connection_urls.remove(name);
    s.models.remove(name);
    s.removed_connections.insert(name.to_string());
}

/// The one check for every setting: what `text` typed into `key`'s field
/// changes, or why it can't.
pub fn validate(cfg: &Config, key: &str, text: &str) -> Result<Change, String> {
    if text.chars().count() > VALUE_MAX * 4 {
        return Err("that's too long".into());
    }
    if let Some(name) = key.strip_prefix("connection:") {
        return Ok(Change::Address(
            name.to_string(),
            check_address(cfg, name, text)?,
        ));
    }
    if key == "pricing:+" {
        // The id may hold a `/` (vendor/model): it's the first word.
        let t = text.trim();
        let (model, rest) = t.split_once(char::is_whitespace).unwrap_or((t, ""));
        if model.is_empty() {
            return Err("a model id, then its prices".into());
        }
        let model = model_id(model)?;
        return Ok(Change::Price(model, Some(price(&words(rest))?)));
    }
    if let Some(model) = key.strip_prefix("pricing:") {
        let model = model_id(model)?;
        if text.trim().is_empty() {
            return Ok(Change::Price(model, None));
        }
        return Ok(Change::Price(model, Some(price(&words(text))?)));
    }
    let pct = |t: &str, what: &str| number(t, what, 50.0, 99.0, "%").map(|x| x.round() / 100.0);
    if key == "disk_warn:+" {
        let w: Vec<&str> = text.split_whitespace().collect();
        let [m, level] = w.as_slice() else {
            return Err("a mount point, then a percentage: /home 95".into());
        };
        return Ok(Change::MountWarn(
            mount(m)?,
            Some(pct(level, "disk warning")?),
        ));
    }
    if let Some(m) = key.strip_prefix("disk_warn:") {
        let m = mount(m)?;
        if text.trim().is_empty() {
            return Ok(Change::MountWarn(m, None));
        }
        return Ok(Change::MountWarn(m, Some(pct(text, "disk warning")?)));
    }
    Ok(match key {
        "reasoning" => {
            let r = text.trim().to_ascii_lowercase();
            if !REASONING.iter().any(|(v, _)| *v == r) {
                return Err(format!(
                    "reasoning effort is default, low, medium or high, not {r:?}"
                ));
            }
            Change::Reasoning(r)
        }
        "approvals.undoable" => Change::Undoable(flag(text)?),
        "approvals.password_minutes" => {
            Change::PasswordMinutes(whole(text, "password time", 0, 120, "min")?)
        }
        "snapshots.enabled" => Change::Snapshots(flag(text)?),
        "spend.session_usd" => Change::Cap(
            Cap::Session,
            cents(number(text, "session cap", 0.0, 10_000.0, "$")?),
        ),
        "spend.daily_usd" => Change::Cap(
            Cap::Daily,
            cents(number(text, "daily cap", 0.0, 10_000.0, "$")?),
        ),
        "spend.monthly_usd" => Change::Cap(
            Cap::Monthly,
            cents(number(text, "monthly cap", 0.0, 10_000.0, "$")?),
        ),
        "spend.warn_usd" => Change::Warn(cents(number(text, "warning level", 0.0, 10_000.0, "$")?)),
        "privacy.terms" => {
            let mut terms: Vec<String> = Vec::new();
            for t in text.split([',', '\n']) {
                let t = t.trim();
                if t.is_empty() {
                    continue;
                }
                if t.chars().count() < 3 {
                    return Err(format!(
                        "{t:?} is too short to mask: it would turn up inside other words"
                    ));
                }
                if t.chars().count() > TERM_LEN || t.chars().any(char::is_control) {
                    return Err(format!("{t:?} isn't a word Reeve can mask"));
                }
                if !terms.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                    terms.push(t.to_string());
                }
            }
            if terms.len() > TERMS_MAX {
                return Err(format!("at most {TERMS_MAX} words"));
            }
            Change::Terms(terms)
        }
        "observer.notify" => Change::Notify(flag(text)?),
        "observer.notify_findings" => Change::NotifyFindings(flag(text)?),
        "observer.notify_every_minutes" => {
            Change::NotifyEvery(whole(text, "time between notifications", 1, 1440, "min")? as u32)
        }
        "observer.disk_warn" => Change::DiskWarn(pct(text, "disk warning")?),
        "observer.temp_warn" => {
            Change::TempWarn(number(text, "temperature warning", 40.0, 120.0, "°C")?.round() as f32)
        }
        "memory.survey" => Change::Survey(flag(text)?),
        "memory.auto_reflect" => Change::AutoReflect(flag(text)?),
        "tray.enabled" => Change::Tray(flag(text)?),
        "updates.check" => Change::UpdatesCheck(flag(text)?),
        other => return Err(format!("there's no setting called {other}")),
    })
}

impl Change {
    /// Put it in `settings.toml`'s values. `cfg` is what's in effect now:
    /// load it under the lock (see [`save_setting`]), or a value saved by
    /// another Reeve meanwhile is put back.
    pub fn apply(&self, s: &mut Settings, cfg: &Config) {
        match self.clone() {
            Change::Cap(Cap::Session, x) => s.spend.session_usd = Some(x),
            Change::Cap(Cap::Daily, x) => s.spend.daily_usd = Some(x),
            Change::Cap(Cap::Monthly, x) => s.spend.monthly_usd = Some(x),
            Change::Warn(x) => s.spend.warn_usd = Some(x),
            Change::Terms(t) => {
                // Only the terms: the rest as settings.toml has it now.
                let mut p = s.privacy.clone().unwrap_or_else(|| cfg.privacy.clone());
                p.terms = t;
                s.privacy = Some(p);
            }
            Change::Notify(b) => s.observer.notify = Some(b),
            Change::NotifyFindings(b) => s.observer.notify_findings = Some(b),
            Change::NotifyEvery(m) => s.observer.notify_every_minutes = Some(m),
            Change::DiskWarn(x) => s.observer.disk_warn = Some(x),
            // 0 takes config.toml's level away (see reeve_core::settings).
            Change::MountWarn(m, x) => {
                s.observer.disk_warn_mounts.insert(m, x.unwrap_or(0.0));
            }
            Change::TempWarn(x) => s.observer.temp_warn = Some(x),
            Change::Undoable(b) => s.approvals.undoable = Some(b),
            Change::PasswordMinutes(m) => s.approvals.password_minutes = Some(m),
            Change::Snapshots(b) => s.snapshots.enabled = Some(b),
            Change::Survey(b) => s.memory.survey = Some(b),
            Change::AutoReflect(b) => s.memory.auto_reflect = Some(b),
            Change::UpdatesCheck(b) => s.updates.check = Some(b),
            Change::Reasoning(r) => s.reasoning = Some(r),
            // An empty price takes config.toml's away.
            Change::Price(m, p) => {
                s.pricing.insert(m, p.unwrap_or_default());
            }
            Change::Tray(b) => s.tray = Some(b),
            Change::Address(name, url) => match s.connections.get_mut(&name) {
                Some(c) => c.base_url = url,
                None => {
                    s.connection_urls.insert(name, url);
                }
            },
        }
    }

    /// A cap raised (or turned off, which is no cap at all): which, from
    /// what, to what. Asked about first.
    pub fn raise(&self, cfg: &Config) -> Option<(Cap, f64, f64)> {
        let Change::Cap(cap, to) = *self else {
            return None;
        };
        let from = cap.get(cfg);
        let raised = from > 0.0 && (to == 0.0 || to > from);
        raised.then_some((cap, from, to))
    }

    /// The agent reads it: rebuild it from the new settings.
    pub fn reconnects(&self) -> bool {
        matches!(
            self,
            Change::Cap(..)
                | Change::Terms(_)
                | Change::Undoable(_)
                | Change::Snapshots(_)
                | Change::Reasoning(_)
                | Change::Price(..)
                | Change::Address(..)
                | Change::AutoReflect(_)
        )
    }

    /// What was saved, in words.
    pub fn said(&self) -> String {
        let usd = |x: f64| format!("${x:.2}");
        let cap = |x: f64| if x == 0.0 { "none".into() } else { usd(x) };
        let on = |b: bool| if b { "on" } else { "off" };
        match self {
            Change::Cap(c, x) => format!("{}: {}", c.name(), cap(*x)),
            Change::Warn(x) => format!("warn past {}", usd(*x)),
            Change::Terms(t) if t.is_empty() => "no words of your own to mask".into(),
            Change::Terms(t) => format!(
                "masking {} word{} of your own",
                t.len(),
                if t.len() == 1 { "" } else { "s" }
            ),
            Change::Notify(b) => format!("notifications for fixes {}", on(*b)),
            Change::NotifyFindings(b) => format!("notifications for findings {}", on(*b)),
            Change::NotifyEvery(m) => format!("at most one findings notification every {m} min"),
            Change::DiskWarn(x) => format!("disks warn at {}%", num(x * 100.0)),
            Change::MountWarn(m, Some(x)) => format!("{m} warns at {}%", num(x * 100.0)),
            Change::MountWarn(m, None) => format!("{m} warns at the level for every disk"),
            Change::TempWarn(x) => format!("CPU temperature warns at {x}°C"),
            Change::Undoable(b) => format!("undoable changes without asking: {}", on(*b)),
            Change::PasswordMinutes(m) => {
                format!("sudo's password kept for {m} min (from the next start)")
            }
            Change::Snapshots(b) => format!("snapshots {}", on(*b)),
            Change::Survey(b) => format!("the survey {}", on(*b)),
            Change::AutoReflect(b) => format!("learning from sessions {}", on(*b)),
            Change::UpdatesCheck(b) => format!("checking for releases {}", on(*b)),
            Change::Reasoning(r) => format!("reasoning effort: {r}"),
            Change::Price(m, Some(p)) => format!("{m}: {} per million", price_text(p)),
            Change::Price(m, None) => {
                format!("{m} has no price of yours: unknown prices don't run under a cap")
            }
            Change::Tray(true) => "the tray icon is on: it shows while reeved runs".into(),
            Change::Tray(false) => "the tray icon is off".into(),
            Change::Address(n, u) => format!("{n} is at {u}"),
        }
    }
}

// ── the terminal's form ─────────────────────────────────────────────────────

/// What `/settings` asks before it saves.
#[derive(Debug, Clone, PartialEq)]
pub enum Confirm {
    /// A cap raised or turned off: today's spend beside it.
    Raise {
        key: String,
        value: String,
        cap: Cap,
        from: f64,
        to: f64,
        today: f64,
        month: f64,
        session: f64,
    },
    /// Remove this connection (and its stored key).
    Remove(String),
}

impl Confirm {
    /// The question, in one line.
    pub fn question(&self) -> String {
        match self {
            Confirm::Raise {
                cap,
                from,
                to,
                today,
                month,
                session,
                ..
            } => {
                let to = if *to == 0.0 {
                    "no cap at all".to_string()
                } else {
                    format!("${to:.2}")
                };
                format!(
                    "Raise the {} from ${from:.2} to {to}? Spent so far: ${today:.2} today, ${month:.2} this month, ${session:.2} this session.",
                    cap.name()
                )
            }
            Confirm::Remove(name) => format!(
                "Remove the connection {name}? Its stored key in ~/.reeve/keys is deleted too; config.toml isn't changed."
            ),
        }
    }

    /// The answer that goes ahead.
    pub fn yes(&self) -> Action {
        match self {
            Confirm::Raise { key, value, .. } => Action::SetSetting {
                key: key.clone(),
                value: value.clone(),
                confirmed: true,
            },
            Confirm::Remove(name) => Action::RemoveConnection {
                name: name.clone(),
                confirmed: true,
            },
        }
    }
}

/// `/settings`: one section at a time, a row per setting.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsPanel {
    /// Every field, from [`fields`].
    pub fields: Vec<Field>,
    pub section: Section,
    /// The row picked, within the section.
    pub row: usize,
    /// The text being typed into the picked row.
    pub edit: Option<String>,
    /// A question waiting for y or n.
    pub confirm: Option<Confirm>,
    /// The last save, or why it was refused.
    pub note: Option<Result<String, String>>,
    /// The Appearance section: the theme picker (the screen previews the
    /// pick, see [`Self::preview`]) and the mouse and animate toggles.
    /// Their saves are the controller's `SetTheme`, `SetMouse` and
    /// `SetAnimate`, with the note on this panel.
    pub appearance: Option<crate::appearance::AppearancePanel>,
}

impl SettingsPanel {
    /// On the first section.
    pub fn new(fields: Vec<Field>) -> Self {
        Self {
            fields,
            section: Section::Connections,
            row: 0,
            edit: None,
            confirm: None,
            note: None,
            appearance: None,
        }
    }

    /// With the Appearance section, on what's in use.
    pub fn with_appearance(mut self, a: &crate::ui::Appearance) -> Self {
        self.appearance = Some(crate::appearance::AppearancePanel::new(a));
        self
    }

    /// The sections that have something to show: fields, or Appearance's
    /// picker.
    pub fn sections(&self) -> Vec<Section> {
        Section::ALL
            .into_iter()
            .filter(|s| {
                self.fields.iter().any(|f| f.section == *s)
                    || (*s == Section::Appearance && self.appearance.is_some())
            })
            .collect()
    }

    /// The Appearance picker, while its section is shown.
    pub fn appearance_shown(&self) -> Option<&crate::appearance::AppearancePanel> {
        self.appearance
            .as_ref()
            .filter(|_| self.section == Section::Appearance)
    }

    /// The theme to show while the form is open: the pick on Appearance
    /// (the screen previews it), else none (the one in use).
    pub fn preview(&self) -> Option<&crate::ui::Choice> {
        self.appearance_shown().and_then(|a| a.preview())
    }

    /// The section's rows.
    pub fn rows(&self) -> Vec<&Field> {
        self.fields
            .iter()
            .filter(|f| f.section == self.section)
            .collect()
    }

    /// The row picked.
    pub fn selected(&self) -> Option<&Field> {
        self.rows().get(self.row).copied()
    }

    /// New values after a save: the same row stays picked (by key), or
    /// the nearest one when it went.
    pub fn refresh(&mut self, fields: Vec<Field>) {
        let key = self.selected().map(|f| f.key.clone());
        self.fields = fields;
        if !self.sections().contains(&self.section) {
            self.section = Section::Connections;
        }
        let rows = self.rows();
        self.row = key
            .and_then(|k| rows.iter().position(|f| f.key == k))
            .unwrap_or(self.row)
            .min(rows.len().saturating_sub(1));
    }

    /// Show `section` (the window's buttons and the tab key).
    pub fn show(&mut self, section: Section) {
        if self.section != section {
            self.section = section;
            self.row = 0;
        }
        self.edit = None;
    }

    fn step_section(&mut self, by: isize) {
        let all = self.sections();
        let Some(i) = all.iter().position(|s| *s == self.section) else {
            if let Some(s) = all.first() {
                self.show(*s);
            }
            return;
        };
        let n = all.len() as isize;
        self.show(all[(i as isize + by).rem_euclid(n) as usize]);
    }

    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if let Some(c) = &self.confirm {
            return match k.code {
                // The question stays until the controller acts on the yes:
                // a yes counts only for the question asked.
                KeyCode::Char('y' | 'Y') | KeyCode::Enter => c.yes(),
                KeyCode::Char('n' | 'N') | KeyCode::Esc => {
                    self.confirm = None;
                    self.note = Some(Ok("kept as it was".into()));
                    Action::None
                }
                _ => Action::None,
            };
        }
        if let Some(text) = self.edit.as_mut() {
            match k.code {
                KeyCode::Esc => self.edit = None,
                KeyCode::Enter => {
                    let value = text.clone();
                    let Some(f) = self.selected() else {
                        return Action::None;
                    };
                    return Action::SetSetting {
                        key: f.key.clone(),
                        value,
                        confirmed: false,
                    };
                }
                KeyCode::Backspace => {
                    text.pop();
                }
                KeyCode::Char('u') if ctrl => text.clear(),
                KeyCode::Char(c) if !ctrl && text.chars().count() < VALUE_MAX => text.push(c),
                _ => {}
            }
            return Action::None;
        }
        // Appearance: its picker takes the keys the section doesn't.
        if let Some(a) = self
            .appearance
            .as_mut()
            .filter(|_| self.section == Section::Appearance)
        {
            match k.code {
                KeyCode::Esc => return Action::Close,
                KeyCode::Tab | KeyCode::Right => self.step_section(1),
                KeyCode::BackTab | KeyCode::Left => self.step_section(-1),
                _ => return a.on_key(k),
            }
            return Action::None;
        }
        let n = self.rows().len();
        match k.code {
            KeyCode::Esc => return Action::Close,
            KeyCode::Tab | KeyCode::Right => self.step_section(1),
            KeyCode::BackTab | KeyCode::Left => self.step_section(-1),
            KeyCode::Up | KeyCode::Char('k') => self.row = self.row.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.row = (self.row + 1).min(n.saturating_sub(1));
            }
            KeyCode::Home => self.row = 0,
            KeyCode::End => self.row = n.saturating_sub(1),
            KeyCode::Enter | KeyCode::Char(' ') => {
                let Some(f) = self.selected().cloned() else {
                    return Action::None;
                };
                self.note = None;
                match &f.kind {
                    Kind::Toggle => {
                        let on = f.value == "on";
                        return Action::SetSetting {
                            key: f.key,
                            value: onoff(!on),
                            confirmed: false,
                        };
                    }
                    Kind::Choice(opts) => {
                        let i = opts.iter().position(|(v, _)| *v == f.value).unwrap_or(0);
                        return Action::SetSetting {
                            key: f.key,
                            value: opts[(i + 1) % opts.len()].0.to_string(),
                            confirmed: false,
                        };
                    }
                    Kind::Number { .. } | Kind::Text { .. } => self.edit = Some(f.value),
                }
            }
            KeyCode::Char('d') | KeyCode::Delete => {
                let Some(f) = self.selected().filter(|f| f.removable).cloned() else {
                    return Action::None;
                };
                self.note = None;
                return match f.key.strip_prefix("connection:") {
                    Some(name) => Action::RemoveConnection {
                        name: name.to_string(),
                        confirmed: false,
                    },
                    None => Action::SetSetting {
                        key: f.key,
                        value: String::new(),
                        confirmed: false,
                    },
                };
            }
            _ => {}
        }
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::KeyModifiers;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    fn cfg() -> Config {
        let mut c = Config::default();
        c.spend.daily_usd = 5.0;
        c
    }

    #[test]
    fn every_field_validates_its_own_value_and_round_trips() {
        let cfg = cfg();
        for f in fields(&cfg) {
            if f.key.ends_with(":+") {
                continue;
            }
            let ch = validate(&cfg, &f.key, &f.value)
                .unwrap_or_else(|e| panic!("{}={:?}: {e}", f.key, f.value));
            // Saved and read back, the field shows the same value.
            let mut s = Settings::default();
            ch.apply(&mut s, &cfg);
            let mut after = cfg.clone();
            s.apply(&mut after);
            let again = fields(&after);
            let same = again.iter().find(|g| g.key == f.key).unwrap();
            assert_eq!(same.value, f.value, "{}", f.key);
        }
    }

    #[test]
    fn values_out_of_range_are_refused_with_a_reason() {
        let cfg = cfg();
        for (key, bad) in [
            ("spend.daily_usd", "-1"),
            ("spend.daily_usd", "nan"),
            ("spend.daily_usd", "inf"),
            ("spend.monthly_usd", "20000"),
            ("observer.disk_warn", "30"),
            ("observer.disk_warn", "100"),
            ("observer.temp_warn", "200"),
            ("observer.notify_every_minutes", "0"),
            ("observer.notify_every_minutes", "1.5"),
            ("approvals.password_minutes", "500"),
            ("approvals.undoable", "maybe"),
            ("reasoning", "max"),
            ("privacy.terms", "ab"),
            ("disk_warn:+", "home 95"),
            ("disk_warn:+", "/home"),
            ("disk_warn:/../etc", "90"),
            ("disk_warn:/home", "9e"),
            ("disk_warn:/home", "-"),
            ("pricing:+", "my-model 1"),
            ("pricing:+", "my-model - 2"),
            ("pricing:+", "bad model! 1 2"),
            ("connection:openrouter", "ftp://x"),
            ("connection:nope", "https://x/v1"),
            ("connection:openai", "https://u:sk-secret@api.openai.com/v1"),
            ("connection:openai", "https://sk-secret@api.openai.com/v1"),
            ("connection:openai", "https://:sk-secret@api.openai.com/v1"),
            ("approvals.yolo", "on"),
        ] {
            assert!(
                validate(&cfg, key, bad).is_err(),
                "{key}={bad:?} should be refused"
            );
        }
    }

    #[test]
    fn values_are_read_as_typed() {
        let cfg = cfg();
        let v = |k: &str, t: &str| validate(&cfg, k, t).unwrap();
        assert_eq!(v("spend.daily_usd", "$7.499"), Change::Cap(Cap::Daily, 7.5));
        assert_eq!(v("observer.disk_warn", "85%"), Change::DiskWarn(0.85));
        assert_eq!(
            v("disk_warn:+", "/home 95"),
            Change::MountWarn("/home".into(), Some(0.95))
        );
        assert_eq!(
            v("disk_warn:/home", ""),
            Change::MountWarn("/home".into(), None)
        );
        assert_eq!(
            v("privacy.terms", "Acme, project-x, acme,, "),
            Change::Terms(vec!["Acme".into(), "project-x".into()])
        );
        assert_eq!(v("reasoning", "HIGH"), Change::Reasoning("high".into()));
        match v("pricing:+", "vendor/model-1 0.5 1.5") {
            Change::Price(m, Some(p)) => {
                assert_eq!(m, "vendor/model-1");
                assert_eq!(
                    (p.input_per_million, p.output_per_million),
                    (Some(0.5), Some(1.5))
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(v("pricing:x", " "), Change::Price("x".into(), None));
    }

    #[test]
    fn raising_a_cap_or_turning_it_off_asks_and_lowering_does_not() {
        let cfg = cfg();
        let raise = |t: &str| validate(&cfg, "spend.daily_usd", t).unwrap().raise(&cfg);
        assert_eq!(raise("10"), Some((Cap::Daily, 5.0, 10.0)));
        assert_eq!(raise("0"), Some((Cap::Daily, 5.0, 0.0)));
        assert_eq!(raise("2"), None);
        assert_eq!(raise("5"), None);
        // From no cap, any cap is lower.
        let none = Config::default();
        assert_eq!(
            validate(&none, "spend.monthly_usd", "50")
                .unwrap()
                .raise(&none),
            None
        );
    }

    #[test]
    fn a_local_connection_keeps_a_local_address() {
        let mut cfg = cfg();
        cfg.connections.insert(
            "box".into(),
            reeve_core::config::connection_template("local").unwrap(),
        );
        assert!(validate(&cfg, "connection:box", "http://127.0.0.1:9/v1/").is_ok());
        let e = validate(&cfg, "connection:box", "http://10.0.0.5:8080/v1").unwrap_err();
        assert!(e.contains("isn't this machine"), "{e}");
        assert!(validate(&cfg, "connection:openai", "https://example.com/v1").is_ok());
    }

    #[test]
    fn the_connection_in_use_and_the_drafters_cannot_be_removed() {
        let mut cfg = cfg();
        assert!(check_removal(&cfg, &[], "openrouter").is_err(), "in use");
        assert!(check_removal(&cfg, &[], "openai").is_ok());
        cfg.observer.drafter.connection = Some("openai".into());
        assert!(check_removal(&cfg, &[], "openai").is_err(), "the drafter's");
        assert!(check_removal(&cfg, &[], "nope").is_err());
        // A standing order that names it would quietly stop running.
        let order = reeve_core::orders::parse(
            "nightly",
            "name = \"Nightly tidy\"\ntask = \"tidy\"\nconnection = \"anthropic\"\n[trigger]\nschedule = \"daily 03:00\"\n",
        )
        .unwrap();
        let e = check_removal(&cfg, &[order], "anthropic").unwrap_err();
        assert!(e.contains("Nightly tidy"), "{e}");
    }

    #[test]
    fn saving_checks_against_what_is_saved_under_the_lock() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        std::fs::write(h.join("config.toml"), "[spend]\ndaily_usd = 5.0\n").unwrap();
        // Lowered by someone else after this process loaded $5.
        Settings::modify(h, |s| s.spend.daily_usd = Some(1.0)).unwrap();
        let out = save_setting(h, "spend.daily_usd", "4", None, &PriceBook::new()).unwrap();
        assert_eq!(out, Err(Refused::Raise(Cap::Daily, 1.0, 4.0)));
        assert_eq!(Settings::load(h).unwrap().spend.daily_usd, Some(1.0));
        // A yes from another level isn't this one's.
        let out = save_setting(h, "spend.daily_usd", "4", Some(5.0), &PriceBook::new()).unwrap();
        assert!(matches!(out, Err(Refused::Raise(..))), "{out:?}");
        let out = save_setting(h, "spend.daily_usd", "4", Some(1.0), &PriceBook::new()).unwrap();
        assert_eq!(out, Ok(Change::Cap(Cap::Daily, 4.0)));
        assert_eq!(Settings::load(h).unwrap().spend.daily_usd, Some(4.0));
        // Refused values write nothing.
        let before = std::fs::read(Settings::path(h)).unwrap();
        let out = save_setting(h, "spend.daily_usd", "lots", None, &PriceBook::new()).unwrap();
        assert!(matches!(out, Err(Refused::Invalid(_))), "{out:?}");
        assert_eq!(std::fs::read(Settings::path(h)).unwrap(), before);
        // config.toml is never written.
        assert_eq!(
            std::fs::read_to_string(h.join("config.toml")).unwrap(),
            "[spend]\ndaily_usd = 5.0\n"
        );
    }

    #[test]
    fn removal_checks_the_standing_orders_under_the_lock() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        std::fs::create_dir_all(h.join("orders")).unwrap();
        std::fs::write(
            h.join("orders/nightly.toml"),
            "task = \"tidy\"\nconnection = \"openai\"\n[trigger]\nschedule = \"daily 03:00\"\n",
        )
        .unwrap();
        let out = save_removal(h, "openai").unwrap();
        assert!(
            matches!(&out, Err(Refused::Invalid(e)) if e.contains("nightly")),
            "{out:?}"
        );
        assert!(!Settings::path(h).exists(), "nothing written");
        std::fs::remove_file(h.join("orders/nightly.toml")).unwrap();
        assert_eq!(save_removal(h, "openai").unwrap(), Ok(()));
        assert!(
            Settings::load(h)
                .unwrap()
                .removed_connections
                .contains("openai")
        );
    }

    #[test]
    fn a_price_below_the_live_one_is_refused_so_the_caps_still_count() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        let mut live = PriceBook::new();
        live.ingest(&[reeve_core::llm::ModelInfo {
            id: "anthropic/claude-opus-4".into(),
            input_per_million: Some(15.0),
            output_per_million: Some(75.0),
            ..Default::default()
        }]);
        for text in [
            "anthropic/claude-opus-4 0 0",
            "anthropic/claude-opus-4 15 1",
        ] {
            let out = save_setting(h, "pricing:+", text, None, &live).unwrap();
            assert!(
                matches!(&out, Err(Refused::Invalid(e)) if e.contains("live price")),
                "{text}: {out:?}"
            );
        }
        assert!(!Settings::path(h).exists(), "nothing written");
        // At or above it only counts more; a model with no live price takes any.
        for text in ["anthropic/claude-opus-4 15 80", "my/model 0 0"] {
            assert!(
                save_setting(h, "pricing:+", text, None, &live)
                    .unwrap()
                    .is_ok(),
                "{text}"
            );
        }
        // An existing row is edited through the same check.
        let out = save_setting(h, "pricing:anthropic/claude-opus-4", "1 2", None, &live).unwrap();
        assert!(matches!(out, Err(Refused::Invalid(_))), "{out:?}");
    }

    #[test]
    fn removing_config_tomls_default_while_another_is_in_use_removes_it() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        std::fs::write(
            h.join("config.toml"),
            "default_connection = \"box\"\n[connections.box]\nkind = \"openai\"\nbase_url = \"https://box.example/v1\"\n",
        )
        .unwrap();
        // The connection in use is openai, picked in /providers.
        Settings::modify(h, |s| s.default_connection = Some("openai".into())).unwrap();
        assert_eq!(
            reeve_core::config::load_at(h).unwrap().default_connection,
            "openai"
        );
        assert_eq!(save_removal(h, "box").unwrap(), Ok(()));
        let cfg = reeve_core::config::load_at(h).unwrap();
        assert!(!cfg.connections.contains_key("box"), "box is gone");
        assert_eq!(cfg.default_connection, "openai");
        assert!(cfg.route().is_ok());
        // The one in use still can't go.
        assert!(matches!(
            save_removal(h, "openai").unwrap(),
            Err(Refused::Invalid(_))
        ));
    }

    #[test]
    fn the_form_walks_sections_edits_and_asks() {
        let mut p = SettingsPanel::new(fields(&cfg()));
        assert!(
            !p.sections().contains(&Section::Appearance),
            "no picker, no section"
        );
        p.on_key(key(KeyCode::Tab));
        assert_eq!(p.section, Section::Approvals);
        p.on_key(key(KeyCode::BackTab));
        p.on_key(key(KeyCode::BackTab));
        assert_eq!(p.section, Section::Updates, "wraps around");
        // A toggle saves at once.
        assert_eq!(
            p.on_key(key(KeyCode::Enter)),
            Action::SetSetting {
                key: "updates.check".into(),
                value: "off".into(),
                confirmed: false
            }
        );
        // A number is typed, then saved; esc drops what was typed.
        p.show(Section::Spend);
        p.row = 1;
        assert_eq!(p.selected().unwrap().key, "spend.daily_usd");
        p.on_key(key(KeyCode::Enter));
        assert_eq!(p.edit.as_deref(), Some("5"));
        p.on_key(key(KeyCode::Backspace));
        p.on_key(key(KeyCode::Char('9')));
        assert_eq!(
            p.on_key(key(KeyCode::Enter)),
            Action::SetSetting {
                key: "spend.daily_usd".into(),
                value: "9".into(),
                confirmed: false
            }
        );
        assert_eq!(p.on_key(key(KeyCode::Esc)), Action::None);
        assert!(p.edit.is_none());
        assert_eq!(p.on_key(key(KeyCode::Esc)), Action::Close);
        // A question waits for y or n.
        p.confirm = Some(Confirm::Remove("openai".into()));
        assert_eq!(p.on_key(key(KeyCode::Char('x'))), Action::None);
        assert_eq!(
            p.on_key(key(KeyCode::Char('y'))),
            Action::RemoveConnection {
                name: "openai".into(),
                confirmed: true
            }
        );
        p.confirm = Some(Confirm::Remove("openai".into()));
        assert_eq!(p.on_key(key(KeyCode::Esc)), Action::None);
        assert!(p.confirm.is_none());
        // d on a connection asks to remove it.
        p.show(Section::Connections);
        p.row = p
            .rows()
            .iter()
            .position(|f| f.key == "connection:openai")
            .unwrap();
        assert_eq!(
            p.on_key(key(KeyCode::Char('d'))),
            Action::RemoveConnection {
                name: "openai".into(),
                confirmed: false
            }
        );
    }

    #[test]
    fn appearance_is_a_section_once_and_its_picker_takes_the_keys() {
        let a = crate::ui::Appearance {
            theme: "ink".into(),
            ..crate::ui::Appearance::default()
        };
        let mut p = SettingsPanel::new(fields(&cfg())).with_appearance(&a);
        let secs = p.sections();
        assert_eq!(
            secs.iter().filter(|s| **s == Section::Appearance).count(),
            1
        );
        let at = |s: Section| secs.iter().position(|x| *x == s).unwrap();
        assert!(at(Section::Observer) < at(Section::Appearance));
        assert!(at(Section::Appearance) < at(Section::Updates));
        assert_eq!(p.preview(), None, "elsewhere: the theme in use");
        p.show(Section::Appearance);
        assert_eq!(p.preview().map(|c| c.id.as_str()), Some("ink"));
        // Down twice: Light, previewed; enter saves it.
        p.on_key(key(KeyCode::Down));
        p.on_key(key(KeyCode::Down));
        assert_eq!(p.preview().map(|c| c.id.as_str()), Some("light"));
        assert_eq!(
            p.on_key(key(KeyCode::Enter)),
            Action::SetTheme("light".into())
        );
        assert_eq!(p.on_key(key(KeyCode::Char('m'))), Action::SetMouse(false));
        assert_eq!(p.on_key(key(KeyCode::Char('a'))), Action::SetAnimate(false));
        // Tab still moves between sections; esc closes.
        p.on_key(key(KeyCode::Tab));
        assert_eq!(p.section, Section::Updates);
        assert_eq!(p.preview(), None);
        p.on_key(key(KeyCode::BackTab));
        assert_eq!(p.section, Section::Appearance);
        assert_eq!(p.on_key(key(KeyCode::Esc)), Action::Close);
    }
}
