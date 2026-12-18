//! What an opened area shows: the panel the shared controller keeps for it
//! (the same one the TUI draws), as plain data for the window. Settings is
//! the TUI's `/providers` and model picker.

use chrono::{DateTime, Utc};
use serde::Serialize;

use reeve_app::overlay::{Overlay, SpendRange};
use reeve_app::safety::Snapshot;
use reeve_app::view::View;
use reeve_core::findings::FindingStatus;
use reeve_core::memory::{Layer, NoteStatus};

use crate::state::{severity, status, tier};

/// The area on screen, by kind.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Area {
    Needs(Needs),
    Activity(Activity),
    Findings(Findings),
    Orders(Orders),
    Memory(Memory),
    System(System),
    Spend(Spend),
    Settings(Box<Settings>),
}

/// A short local time: `14:05` today, `Mon 14:05` this week, else the date.
pub fn when(t: DateTime<Utc>) -> String {
    let local = t.with_timezone(&reeve_app::view::offset());
    let now = reeve_app::view::now();
    let age = now.signed_duration_since(local);
    if local.date_naive() == now.date_naive() {
        local.format("%H:%M").to_string()
    } else if age.num_days() < 6 {
        local.format("%a %H:%M").to_string()
    } else {
        local.format("%b %-d").to_string()
    }
}

fn note(n: &Option<Result<String, String>>) -> Option<Note> {
    n.as_ref().map(|r| match r {
        Ok(t) => Note {
            ok: true,
            text: t.clone(),
        },
        Err(t) => Note {
            ok: false,
            text: t.clone(),
        },
    })
}

/// A line from the controller after an action: what happened, or why not.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Note {
    pub ok: bool,
    pub text: String,
}

// ── needs you ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Needs {
    /// An approval is waiting in the chat.
    pub asking: bool,
    pub fixes: Vec<Fix>,
    /// A kernel waiting for a reboot.
    pub reboot: Option<String>,
}

/// A drafted fix.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fix {
    pub id: String,
    pub title: String,
    pub severity: &'static str,
    pub detail: String,
    /// The plan, in Markdown.
    pub plan: String,
    pub drafted: String,
    pub model: String,
    pub usd: Option<f64>,
}

// ── activity ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Activity {
    pub receipts: Vec<ReceiptItem>,
    pub note: Option<Note>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReceiptItem {
    pub seq: u64,
    pub at: String,
    pub tool: String,
    pub target: String,
    pub tier: &'static str,
    pub status: &'static str,
    pub summary: String,
    pub approved_by: String,
    pub why: Option<String>,
    /// Reeve can undo it (and hasn't yet).
    pub undoable: bool,
    /// It was undone.
    pub undone: bool,
    /// It undid this receipt.
    pub undoes: Option<u64>,
    /// The snapshot pair taken around it: `snapper root #12..#13`.
    pub snapshot: Option<String>,
    /// snapper covers `/` but the snapshot before it failed: `snapshot
    /// failed: why`. Shown in place of "none", which would read as "none
    /// expected".
    pub snapshot_failed: Option<String>,
    /// The verified change (transaction) it belongs to.
    pub txn: Option<String>,
    /// Why the policy put it at its tier: `a · b`.
    pub risk: Option<String>,
    /// The hash chain: the previous receipt's hash, and this one's.
    pub prev: String,
    pub hash: String,
    /// Its arguments as recorded, as JSON.
    pub args: String,
    pub session: String,
}

/// A receipt's arguments, cut to this many characters for the window.
const ARGS_CHARS: usize = 4000;

// ── findings ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Findings {
    pub items: Vec<FindingItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FindingItem {
    pub id: String,
    pub severity: &'static str,
    pub title: String,
    pub detail: String,
    pub evidence: Vec<String>,
    pub first_seen: String,
    pub last_seen: String,
    pub count: u64,
    /// `open`, `acknowledged`, `resolved`, `dismissed`.
    pub status: &'static str,
    /// Still happening.
    pub live: bool,
    /// The drafter's plan, when there is one.
    pub plan: Option<String>,
    /// Why there's no plan: `no draft: …`.
    pub draft_note: Option<String>,
}

pub fn finding_status(s: FindingStatus) -> &'static str {
    match s {
        FindingStatus::Open => "open",
        FindingStatus::Acknowledged => "acknowledged",
        FindingStatus::Resolved => "resolved",
        FindingStatus::Dismissed => "dismissed",
    }
}

pub fn finding_status_named(s: &str) -> Option<FindingStatus> {
    Some(match s {
        "open" => FindingStatus::Open,
        "acknowledged" => FindingStatus::Acknowledged,
        "resolved" => FindingStatus::Resolved,
        "dismissed" => FindingStatus::Dismissed,
        _ => return None,
    })
}

// ── standing orders ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Orders {
    pub items: Vec<OrderItem>,
    /// Files that didn't read as an order: (file, why).
    pub bad: Vec<(String, String)>,
    pub note: Option<Note>,
    /// Lines the controller wants shown under the orders (the sudoers
    /// lines an order needs).
    pub extra: Vec<String>,
    /// The order form, when it's open.
    pub form: Option<Box<Form>>,
}

/// The standing-order form: its values, the choices each control offers,
/// and what the order will do as it stands.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Form {
    /// The order's id, when editing one.
    pub editing: Option<String>,
    /// The example it started from (0: blank).
    pub start: usize,
    /// The examples to start from, by id.
    pub examples: Vec<&'static str>,
    pub values: FormValues,
    pub when: Vec<&'static str>,
    pub repeat: Vec<&'static str>,
    pub days: Vec<&'static str>,
    /// (pattern, what it means).
    pub kinds: Vec<(&'static str, &'static str)>,
    pub severity: Vec<&'static str>,
    pub tiers: Vec<&'static str>,
    pub tool_groups: Vec<&'static str>,
    /// (setting, what it means).
    pub notify: Vec<(&'static str, &'static str)>,
    /// Why it can't be saved yet, and the part that's wrong.
    pub error: Option<String>,
    pub error_field: Option<String>,
    /// The order in plain words, as it stands (empty until it's valid).
    pub preview: Vec<String>,
    /// It can't run as often as it's scheduled.
    pub pace: Option<String>,
    pub dirty: bool,
    /// Written in by hand since the last example: another example asks
    /// first.
    pub typed: bool,
    /// Brought back from a draft put aside unsaved.
    pub restored: bool,
    /// Closed once already: closing it again throws the draft away.
    pub closed: bool,
}

/// The form's fields, as the window's controls hold them.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct FormValues {
    pub name: String,
    pub task: String,
    pub when: usize,
    pub repeat: usize,
    pub every: String,
    pub time: String,
    pub day: usize,
    pub kinds: Vec<bool>,
    pub custom: String,
    pub severity: usize,
    pub tier: usize,
    pub tools: Vec<bool>,
    pub commands: String,
    pub paths: String,
    pub per_run: String,
    pub per_day: String,
    pub between: String,
    pub notify: usize,
    pub enabled: bool,
    #[serde(default)]
    pub limits_typed: bool,
}

impl From<reeve_app::orderform::Values> for FormValues {
    fn from(v: reeve_app::orderform::Values) -> Self {
        Self {
            name: v.name,
            task: v.task,
            when: v.when,
            repeat: v.repeat,
            every: v.every,
            time: v.time,
            day: v.day,
            kinds: v.kinds,
            custom: v.custom,
            severity: v.severity,
            tier: v.tier,
            tools: v.tools,
            commands: v.commands,
            paths: v.paths,
            per_run: v.per_run,
            per_day: v.per_day,
            between: v.between,
            notify: v.notify,
            enabled: v.enabled,
            limits_typed: v.limits_typed,
        }
    }
}

impl From<FormValues> for reeve_app::orderform::Values {
    fn from(v: FormValues) -> Self {
        Self {
            name: v.name,
            task: v.task,
            when: v.when,
            repeat: v.repeat,
            every: v.every,
            time: v.time,
            day: v.day,
            kinds: v.kinds,
            custom: v.custom,
            severity: v.severity,
            tier: v.tier,
            tools: v.tools,
            commands: v.commands,
            paths: v.paths,
            per_run: v.per_run,
            per_day: v.per_day,
            between: v.between,
            notify: v.notify,
            enabled: v.enabled,
            limits_typed: v.limits_typed,
        }
    }
}

fn form(f: &reeve_app::orderform::OrderForm) -> Form {
    use reeve_app::orderform::{DAYS, NOTIFY, REPEAT, SEVERITY, TIERS, WHEN};
    use reeve_core::orders::{EXAMPLES, FINDING_KINDS, TOOL_GROUPS};
    let order = f.order();
    Form {
        editing: f.editing.clone(),
        start: f.start,
        examples: EXAMPLES.iter().map(|(id, _)| *id).collect(),
        values: f.values().into(),
        when: WHEN.to_vec(),
        repeat: REPEAT.to_vec(),
        days: DAYS.iter().map(|(_, d)| *d).collect(),
        kinds: FINDING_KINDS.to_vec(),
        severity: SEVERITY.to_vec(),
        tiers: TIERS.iter().map(|(_, t)| *t).collect(),
        tool_groups: TOOL_GROUPS.iter().map(|(g, _)| *g).collect(),
        notify: NOTIFY.to_vec(),
        error: f.error.clone(),
        error_field: f
            .error
            .as_ref()
            .map(|_| format!("{:?}", f.focused()).to_lowercase()),
        preview: order.as_ref().map(|o| o.describe()).unwrap_or_default(),
        pace: order.ok().and_then(|o| o.pace_warning()),
        dirty: f.dirty,
        typed: f.typed,
        restored: f.restored,
        closed: f.closed,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OrderItem {
    pub id: String,
    pub name: String,
    pub task: String,
    pub enabled: bool,
    /// The order in plain words, a sentence a line.
    pub describe: Vec<String>,
    pub last_run: Option<String>,
    /// The latest runs: (when, status, summary).
    pub runs: Vec<(String, String, String)>,
}

// ── memory ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Memory {
    /// Facts, baselines, runbooks, preferences.
    pub layers: Vec<MemoryLayer>,
    pub skills: Vec<SkillItem>,
    pub skill_errors: Vec<(String, String)>,
    pub note: Option<Note>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemoryLayer {
    /// `facts`, `baselines`, `runbooks`, `preferences`.
    pub layer: &'static str,
    pub notes: Vec<NoteItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NoteItem {
    pub id: String,
    pub title: String,
    pub body: String,
    pub tags: Vec<String>,
    /// `active`, `new`, `pending`, `retired`.
    pub status: &'static str,
    pub source: String,
    pub observed: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub body: String,
}

pub fn layer_name(l: Layer) -> &'static str {
    match l {
        Layer::Facts => "facts",
        Layer::Baselines => "baselines",
        Layer::Runbooks => "runbooks",
        Layer::Preferences => "preferences",
    }
}

pub fn layer_named(s: &str) -> Option<Layer> {
    Some(match s {
        "facts" => Layer::Facts,
        "baselines" => Layer::Baselines,
        "runbooks" => Layer::Runbooks,
        "preferences" => Layer::Preferences,
        _ => return None,
    })
}

fn note_status(s: NoteStatus) -> &'static str {
    match s {
        NoteStatus::Active => "active",
        NoteStatus::New => "new",
        NoteStatus::Pending => "pending",
        NoteStatus::Retired => "retired",
    }
}

// ── health and what changed ─────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct System {
    /// The "what changed" view (else health).
    pub changed: bool,
    pub days: u32,
    pub loading: bool,
    pub report: Option<Box<Report>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub headlines: Vec<(&'static str, String)>,
    /// (what, min, avg, max) for CPU %, memory %, swap %, load, temperature.
    pub stats: Vec<(&'static str, f64, f64, f64)>,
    /// CPU % over the window, a point per bucket (`None`: no data).
    pub cpu: Vec<Option<f64>>,
    pub mem: Vec<Option<f64>>,
    /// Peak °C per bucket (`None`: no data, or no sensor).
    pub temp: Vec<Option<f64>>,
    /// Bytes/s in per bucket.
    pub rx: Vec<Option<f64>>,
    /// The temperature chart's caption (`avg 52 · peak 81°C`, empty with
    /// no sensor). The charts show the window, not the second: the board's
    /// Health tile has the live numbers, so the page isn't redrawn each
    /// second.
    pub temp_caption: String,
    /// The network chart's caption (`peak 2.3M/s`), its top in bytes/s,
    /// and the top's label.
    pub net_caption: String,
    pub net_top: f64,
    pub net_top_label: String,
    /// Half the top, labelled.
    pub net_mid_label: String,
    /// Each disk's use and forecast, the TUI's "grows/day" and "full in".
    pub disks: Vec<DiskRow>,
    pub coverage: f64,
    pub installed: Vec<String>,
    pub upgraded: Vec<String>,
    pub removed: Vec<String>,
    pub reboot_for: Option<String>,
    /// (path, when, receipt that did it).
    pub etc: Vec<(String, String, Option<u64>)>,
    pub etc_total: usize,
    pub units_enabled: Vec<String>,
    pub units_disabled: Vec<String>,
    pub receipts: usize,
}

/// A disk on the Health page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiskRow {
    pub mount: String,
    /// Used now, 0–1.
    pub used: f64,
    /// `+1.2G`, `—`.
    pub grows: String,
    /// `12 days`, `5 months`, `years`.
    pub full_in: String,
    /// Full within two months.
    pub soon: bool,
}

// ── spend ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spend {
    /// `day`, `week`, `month`.
    pub range: &'static str,
    pub total: f64,
    /// (role, model, calls, usd, session, it's this session).
    pub lines: Vec<(String, String, u64, f64, String, bool)>,
    pub caps: Caps,
    pub note: Option<Note>,
}

/// Spending caps, USD: 0 is off.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Caps {
    pub daily: f64,
    pub session: f64,
    pub monthly: f64,
    /// The drafter's own daily budget, when it's on.
    pub drafter: Option<f64>,
}

pub fn range_named(s: &str) -> Option<SpendRange> {
    Some(match s {
        "day" => SpendRange::Day,
        "week" => SpendRange::Week,
        "month" => SpendRange::Month,
        _ => return None,
    })
}

// ── settings ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Settings {
    pub connections: Vec<Connection>,
    /// The model picker, when it's open.
    pub models: Option<Models>,
    /// Connection kinds a new one can be: (kind, what it is).
    pub kinds: Vec<(&'static str, &'static str)>,
    pub yolo: bool,
    /// Changes Reeve can undo run without asking.
    pub auto_undo: bool,
    /// reeved and the drafter: the TUI's `/observer`.
    pub observer: Option<Observer>,
    /// The drafter's own model picker, when it's open.
    pub drafter_models: Option<Models>,
    /// Masking and OpenRouter routing: the TUI's `/privacy`.
    pub privacy: Option<Privacy>,
    /// The section asked for last (`connections`, `observer`, `privacy`,
    /// `appearance`), for the page to bring into view.
    pub focus: &'static str,
    /// Every setting config.toml has, as the TUI's `/settings` lists them,
    /// and the question it's asking.
    pub form: Option<SettingsForm>,
    /// The theme picker, animate, and the terminal's mouse setting.
    pub appearance: Appearance,
}

/// The settings form: the same fields, checks and questions as the TUI's
/// `/settings` (`reeve_app::settings`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettingsForm {
    pub fields: Vec<FormField>,
    /// The sections that have fields, in order: (id, title).
    pub sections: Vec<(&'static str, &'static str)>,
    /// A raised cap or a removal, waiting for a yes.
    pub confirm: Option<FormConfirm>,
    pub note: Option<Note>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormField {
    pub key: String,
    /// Its section's id.
    pub section: &'static str,
    pub label: String,
    pub about: String,
    /// `toggle`, `number`, `choice` or `text`.
    pub kind: &'static str,
    pub value: String,
    pub unit: &'static str,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    /// (value, what it means), for a choice.
    pub choices: Vec<(&'static str, &'static str)>,
    pub placeholder: &'static str,
    pub removable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormConfirm {
    /// `raise` or `remove`.
    pub kind: &'static str,
    /// The question, as the TUI asks it.
    pub question: String,
    /// What saying yes sends back.
    pub key: String,
    pub value: String,
}

fn settings_form(p: &reeve_app::settings::SettingsPanel) -> SettingsForm {
    use reeve_app::settings::{Confirm, Kind};
    SettingsForm {
        fields: p
            .fields
            .iter()
            .map(|f| {
                let (kind, unit, min, max, step, choices, placeholder) = match &f.kind {
                    Kind::Toggle => ("toggle", "", None, None, None, Vec::new(), ""),
                    Kind::Number {
                        unit,
                        min,
                        max,
                        step,
                    } => (
                        "number",
                        *unit,
                        Some(*min),
                        Some(*max),
                        Some(*step),
                        Vec::new(),
                        "",
                    ),
                    Kind::Choice(c) => ("choice", "", None, None, None, c.to_vec(), ""),
                    Kind::Text { placeholder } => {
                        ("text", "", None, None, None, Vec::new(), *placeholder)
                    }
                };
                FormField {
                    key: f.key.clone(),
                    section: f.section.id(),
                    label: f.label.clone(),
                    about: f.about.clone(),
                    kind,
                    value: f.value.clone(),
                    unit,
                    min,
                    max,
                    step,
                    choices,
                    placeholder,
                    removable: f.removable,
                }
            })
            .collect(),
        sections: p.sections().iter().map(|s| (s.id(), s.title())).collect(),
        confirm: p.confirm.as_ref().map(|c| FormConfirm {
            kind: match c {
                Confirm::Raise { .. } => "raise",
                Confirm::Remove(_) => "remove",
            },
            question: c.question(),
            key: match c {
                Confirm::Raise { key, .. } => key.clone(),
                Confirm::Remove(name) => name.clone(),
            },
            value: match c {
                Confirm::Raise { value, .. } => value.clone(),
                Confirm::Remove(_) => String::new(),
            },
        }),
        note: note(&p.note),
    }
}

/// Appearance: the shared theme list, and the `[ui]` toggles.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Appearance {
    /// The picker's row in use (`custom:` spelled out).
    pub theme: String,
    /// The shared list's rows, in its order, then custom themes.
    pub choices: Vec<ThemeChoice>,
    pub animate: bool,
    /// `[ui] mouse`: shown, but it's the terminal app's.
    pub mouse: bool,
    /// Why the theme shows as something else (an unknown name).
    pub fallback: Option<String>,
    /// The last save from the section, or why it failed (the form's
    /// Appearance note, as the TUI shows it).
    pub note: Option<Note>,
}

/// One row of the theme picker, with what its swatch shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ThemeChoice {
    pub id: String,
    pub label: String,
    pub about: String,
    /// What it shows as here: as [`crate::state::Ui`]'s `theme`.
    pub look: crate::state::Ui,
}

fn appearance(
    a: &reeve_app::ui::Appearance,
    form: Option<&reeve_app::settings::SettingsPanel>,
) -> Appearance {
    Appearance {
        theme: a
            .choices
            .get(a.chosen())
            .map_or_else(|| "auto".into(), |c| c.id.clone()),
        choices: a
            .choices
            .iter()
            .map(|c| ThemeChoice {
                id: c.id.clone(),
                label: c.label.clone(),
                about: c.about.clone(),
                look: crate::state::look(&c.look, a.animate),
            })
            .collect(),
        animate: a.animate,
        mouse: a.mouse,
        fallback: a.note.clone(),
        note: form
            .and_then(|p| p.appearance.as_ref())
            .and_then(|p| note(&p.note)),
    }
}

/// reeved's service and heartbeat, and the drafter's settings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Observer {
    /// `active`, `inactive`, `not installed`…
    pub service: String,
    /// When reeved started and last checked in (local times, not ages, so
    /// the page isn't redrawn every second).
    pub started: Option<String>,
    pub beat: Option<String>,
    /// It can read the system journal.
    pub journal: Option<bool>,
    pub last_error: Option<String>,
    /// What it's busy with now: `drafting a proposal`, …
    pub busy: Vec<String>,
    pub drafter: Drafter,
    /// Connections the drafter can use.
    pub connections: Vec<String>,
    /// The main model, the drafter's default.
    pub main_model: String,
    pub spent_today: f64,
    pub drafts_today: u32,
    pub note: Option<Note>,
}

/// The drafter's settings, as the form edits them.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct Drafter {
    pub enabled: bool,
    pub connection: Option<String>,
    pub model: Option<String>,
    pub daily_usd: f64,
    pub per_draft_usd: f64,
    pub max_drafts_per_day: u32,
    /// `info`, `warning` or `critical`.
    pub min_severity: String,
}

impl From<&reeve_core::config::DrafterConfig> for Drafter {
    fn from(d: &reeve_core::config::DrafterConfig) -> Self {
        Self {
            enabled: d.enabled,
            connection: d.connection.clone(),
            model: d.model.clone(),
            daily_usd: d.daily_usd,
            per_draft_usd: d.per_draft_usd,
            max_drafts_per_day: d.max_drafts_per_day,
            min_severity: d.min_severity.clone(),
        }
    }
}

/// Masking levels, OpenRouter routing, and what's been masked.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Privacy {
    /// `off`, `standard` or `strict`.
    pub level: &'static str,
    pub background: &'static str,
    pub no_training: bool,
    pub zdr: bool,
    /// Your own words to mask (config.toml).
    pub terms: Vec<String>,
    /// The connection in use is local: nothing is masked.
    pub local: bool,
    pub openrouter: bool,
    /// (placeholder, what it is, a safe preview).
    pub masked: Vec<(String, &'static str, String)>,
    pub note: Option<Note>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Connection {
    pub name: String,
    pub kind: String,
    pub base_url: String,
    /// Where its key comes from (never the key).
    pub key: Option<String>,
    pub active: bool,
    pub model: Option<String>,
    pub status: Option<Note>,
}

/// A model in the picker: id, name, input and output $/M, context.
pub type ModelRow = (
    String,
    Option<String>,
    Option<f64>,
    Option<f64>,
    Option<u64>,
);

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Models {
    pub connection: String,
    pub loading: bool,
    pub error: Option<String>,
    pub current: Option<String>,
    /// (id, name, input $/M, output $/M, context).
    pub list: Vec<ModelRow>,
    /// Every model is listed, those Reeve can't drive too.
    pub show_all: bool,
    /// How many are left out while `show_all` is off.
    pub hidden: usize,
}

// ── building it ─────────────────────────────────────────────────────────────

fn cut(s: &str, n: usize) -> String {
    match s.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

fn names(p: &[reeve_observer::report::drift::Pkg]) -> Vec<String> {
    p.iter()
        .map(|p| match (&p.from, &p.to) {
            (Some(a), Some(b)) => format!("{} {a} → {b}", p.name),
            (None, Some(b)) => format!("{} {b}", p.name),
            _ => p.name.clone(),
        })
        .collect()
}

fn report(r: &reeve_observer::report::Report) -> Report {
    use reeve_app::vitals;
    use reeve_observer::report::Tone;
    let mut stats = vec![
        ("CPU %", r.cpu.min, r.cpu.avg, r.cpu.max),
        ("Memory %", r.mem.min, r.mem.avg, r.mem.max),
        ("Swap %", r.swap.min, r.swap.avg, r.swap.max),
        ("Load", r.load.min, r.load.avg, r.load.max),
    ];
    if let Some(t) = &r.temp {
        stats.push(("Temp °C", t.min, t.avg, t.max));
    }
    let d = &r.drift;
    Report {
        headlines: r
            .headlines
            .iter()
            .map(|h| {
                let tone = match h.tone {
                    Tone::Bad => "bad",
                    Tone::Warn => "warn",
                    Tone::Info => "info",
                    Tone::Good => "good",
                };
                (tone, h.text.clone())
            })
            .collect(),
        stats,
        cpu: r
            .points
            .iter()
            .map(|(_, p)| p.as_ref().map(|p| p.cpu))
            .collect(),
        mem: r
            .points
            .iter()
            .map(|(_, p)| p.as_ref().map(|p| p.mem))
            .collect(),
        temp: r
            .points
            .iter()
            .map(|(_, p)| p.as_ref().and_then(|p| p.temp))
            .collect(),
        rx: r
            .points
            .iter()
            .map(|(_, p)| p.as_ref().map(|p| p.rx))
            .collect(),
        temp_caption: r.temp.as_ref().map_or(String::new(), vitals::temp_caption),
        net_caption: vitals::net_caption(r),
        net_top: vitals::net_peak(r).max(1.0),
        net_top_label: vitals::rate(vitals::net_peak(r).max(1.0)),
        net_mid_label: vitals::rate(vitals::net_peak(r).max(1.0) / 2.0),
        disks: r
            .disks
            .iter()
            .map(|d| {
                let f = vitals::forecast(d);
                DiskRow {
                    mount: d.mount.clone(),
                    used: d.now,
                    grows: f.grows,
                    full_in: f.full_in,
                    soon: f.soon,
                }
            })
            .collect(),
        coverage: r.coverage,
        installed: names(&d.installed),
        upgraded: names(&d.upgraded),
        removed: names(&d.removed),
        reboot_for: d.reboot_for.clone(),
        etc: d
            .etc
            .iter()
            .map(|e| (e.path.clone(), when(e.at), e.by_reeve))
            .collect(),
        etc_total: d.etc_total,
        units_enabled: d.units_enabled.clone(),
        units_disabled: d.units_disabled.clone(),
        receipts: r.receipts.len(),
    }
}

/// The item a search pick opened, for the window to select, show (past
/// its own filters and tabs) and scroll to. The window keeps its own
/// selection on each page, so the panel's isn't in [`Area`]: this is sent
/// once, after the pick, and later clicks stay the person's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reveal {
    Receipt {
        seq: u64,
    },
    Finding {
        id: String,
    },
    Order {
        id: String,
    },
    /// Note ids are unique only within a layer: the layer says which.
    Note {
        layer: &'static str,
        id: String,
    },
}

/// What `action` (a search pick, just performed) opened, as the panel now
/// has it selected. `None` when it opens no one item, or the panel didn't
/// land on the item asked for (it's gone, say): nothing is selected for it.
pub fn reveal(action: &reeve_app::overlay::Action, v: &View) -> Option<Reveal> {
    use reeve_app::overlay::Action;
    use reeve_app::view::Tile;
    let panel = v.overlays.first()?;
    match (action, panel) {
        (Action::ShowReceipt(seq), Overlay::Receipts(p)) => p
            .selected()
            .filter(|r| r.seq == *seq)
            .map(|r| Reveal::Receipt { seq: r.seq }),
        (Action::OpenSelect(Tile::Findings, id), Overlay::Findings(p)) => p
            .selected()
            .filter(|f| &f.id == id)
            .map(|f| Reveal::Finding { id: f.id.clone() }),
        (Action::OpenSelect(Tile::Orders, id), Overlay::Orders(p)) => p
            .selected()
            .filter(|o| &o.id == id)
            .map(|o| Reveal::Order { id: o.id.clone() }),
        (Action::OpenSelect(Tile::Memory, id), Overlay::Memory(p)) => {
            p.selected().filter(|n| &n.id == id).map(|n| Reveal::Note {
                layer: layer_name(n.layer),
                id: n.id.clone(),
            })
        }
        (Action::ShowNote(layer, id), Overlay::Memory(p)) => p
            .selected()
            .filter(|n| n.layer == *layer && &n.id == id)
            .map(|n| Reveal::Note {
                layer: layer_name(n.layer),
                id: n.id.clone(),
            }),
        _ => None,
    }
}

/// The area that's open, read from the controller's panels.
pub fn of(v: &View) -> Option<Area> {
    // Settings sits on top of whatever was open.
    if v.overlays.iter().any(is_settings) {
        return Some(Area::Settings(Box::new(settings(v))));
    }
    Some(match v.overlays.first()? {
        Overlay::Needs(p) => Area::Needs(Needs {
            asking: v.approval.is_some(),
            fixes: p
                .fixes
                .iter()
                .filter_map(|f| {
                    let pr = f.proposal.as_ref()?;
                    Some(Fix {
                        id: f.id.clone(),
                        title: f.title.clone(),
                        severity: severity(f.severity),
                        detail: f.detail.clone(),
                        plan: pr.text.clone(),
                        drafted: when(pr.drafted_at),
                        model: pr.model.clone(),
                        usd: pr.usd,
                    })
                })
                .collect(),
            reboot: p.reboot.clone(),
        }),
        Overlay::Receipts(p) => Area::Activity(Activity {
            receipts: p
                .items
                .iter()
                .map(|r| {
                    let undone = p.undone.contains(&r.seq);
                    let facts = reeve_app::safety::ReceiptFacts::of(r);
                    let (snapshot, snapshot_failed) = match facts.snapshot {
                        Some(Snapshot::Taken(l)) => (Some(l), None),
                        Some(Snapshot::Failed(l)) => (None, Some(cut(&l, 300))),
                        None => (None, None),
                    };
                    ReceiptItem {
                        seq: r.seq,
                        at: when(r.ts),
                        tool: r.tool.clone(),
                        target: r.target(),
                        tier: tier(r.tier),
                        status: status(r.outcome.status),
                        summary: cut(&r.outcome.summary, 600),
                        approved_by: r.approved_by.clone(),
                        why: r.why.clone(),
                        undoable: r.undo.is_some() && !undone,
                        undone,
                        undoes: r.undoes,
                        snapshot,
                        snapshot_failed,
                        txn: facts.txn,
                        risk: facts.risk,
                        prev: facts.prev,
                        hash: facts.hash,
                        args: cut(&facts.args, ARGS_CHARS),
                        session: r.session.clone(),
                    }
                })
                .collect(),
            note: note(&p.note),
        }),
        Overlay::Findings(p) => Area::Findings(Findings {
            items: p
                .items
                .iter()
                .map(|f| FindingItem {
                    id: f.id.clone(),
                    severity: severity(f.severity),
                    title: f.title.clone(),
                    detail: f.detail.clone(),
                    evidence: f.evidence.iter().take(12).cloned().collect(),
                    first_seen: when(f.first_seen),
                    last_seen: when(f.last_seen),
                    count: f.count,
                    status: finding_status(f.status),
                    live: f.is_live(),
                    plan: f.proposal.as_ref().map(|p| p.text.clone()),
                    draft_note: reeve_app::safety::draft_note(f),
                })
                .collect(),
        }),
        Overlay::Orders(p) => Area::Orders(Orders {
            items: p
                .items
                .iter()
                .map(|o| {
                    let st = p.states.get(&o.id);
                    OrderItem {
                        id: o.id.clone(),
                        name: o.name.clone(),
                        task: o.task.clone(),
                        enabled: o.enabled,
                        describe: o.describe(),
                        last_run: st.and_then(|s| s.last_run).map(when),
                        runs: st
                            .map(|s| {
                                s.runs
                                    .iter()
                                    .rev()
                                    .take(5)
                                    .map(|r| (when(r.ts), r.status.clone(), r.summary.clone()))
                                    .collect()
                            })
                            .unwrap_or_default(),
                    }
                })
                .collect(),
            bad: p.bad.clone(),
            note: note(&p.note),
            extra: p.extra.clone(),
            form: v.overlays.iter().rev().find_map(|o| match o {
                Overlay::OrderForm(f) => Some(Box::new(form(f))),
                _ => None,
            }),
        }),
        Overlay::Memory(p) => Area::Memory(Memory {
            layers: [
                Layer::Facts,
                Layer::Baselines,
                Layer::Runbooks,
                Layer::Preferences,
            ]
            .into_iter()
            .map(|l| MemoryLayer {
                layer: layer_name(l),
                notes: p
                    .notes
                    .iter()
                    .flatten()
                    .filter(|n| n.layer == l)
                    .map(|n| NoteItem {
                        id: n.id.clone(),
                        title: n.title.clone(),
                        body: cut(&n.body, 4000),
                        tags: n.tags.clone(),
                        status: note_status(n.status),
                        source: n.source.clone(),
                        observed: when(n.observed),
                    })
                    .collect(),
            })
            .collect(),
            skills: p
                .skills
                .iter()
                .map(|s| SkillItem {
                    id: s.id.clone(),
                    name: s.name.clone(),
                    description: s.description.clone(),
                    body: cut(&s.body, 4000),
                })
                .collect(),
            skill_errors: p.skill_errors.clone(),
            note: note(&p.note),
        }),
        // The form opened from elsewhere (search): the orders area, with it.
        Overlay::OrderForm(f) => Area::Orders(Orders {
            items: vec![],
            bad: vec![],
            note: None,
            extra: vec![],
            form: Some(Box::new(form(f))),
        }),
        Overlay::System(p) => Area::System(System {
            changed: p.changed,
            days: p.days,
            loading: p.loading,
            report: p.report.as_deref().map(|r| Box::new(report(r))),
        }),
        Overlay::Spend(p) => Area::Spend(Spend {
            range: match p.range {
                SpendRange::Day => "day",
                SpendRange::Week => "week",
                SpendRange::Month => "month",
            },
            total: p.records.iter().filter_map(|r| r.usd).sum(),
            lines: p
                .lines()
                .into_iter()
                .map(|l| {
                    let now = l.session == p.current;
                    (l.role, l.model, l.calls, l.usd, l.session, now)
                })
                .collect(),
            caps: Caps {
                daily: p.caps.0,
                session: p.caps.1,
                monthly: p.caps.2,
                drafter: p.drafter_cap,
            },
            note: note(&p.note),
        }),
        _ => return None,
    })
}

/// A panel the window shows on its Settings page.
pub fn is_settings(o: &Overlay) -> bool {
    matches!(
        o,
        Overlay::Providers(_)
            | Overlay::Models(_)
            | Overlay::Key(_)
            | Overlay::Add(_)
            | Overlay::Observer(_)
            | Overlay::Privacy(_)
            | Overlay::Settings(_)
    )
}

/// The Settings section a panel belongs to.
pub fn section(o: &Overlay) -> Option<&'static str> {
    Some(match o {
        Overlay::Observer(_)
        | Overlay::Models(reeve_app::overlay::ModelPicker {
            for_drafter: true, ..
        }) => "observer",
        Overlay::Privacy(_) => "privacy",
        Overlay::Settings(p) => p.section.id(),
        o if is_settings(o) => "connections",
        _ => return None,
    })
}

fn picker(m: &reeve_app::overlay::ModelPicker) -> Models {
    Models {
        connection: m.connection.clone(),
        loading: m.loading,
        error: m.error.clone(),
        current: m.current.clone(),
        // The same models the TUI lists: those Reeve can drive (and the one
        // in use), or every one with "show all".
        list: m
            .models
            .iter()
            .filter(|x| m.shown(x))
            .map(|x| {
                (
                    x.id.clone(),
                    x.name.clone(),
                    x.input_per_million,
                    x.output_per_million,
                    x.context_length,
                )
            })
            .collect(),
        show_all: m.show_all,
        hidden: m.hidden(),
    }
}

fn observer(p: &reeve_app::overlay::ObserverPanel) -> Observer {
    let st = p.status.as_ref();
    Observer {
        service: p.service.clone(),
        started: st.and_then(|s| s.started).map(when),
        beat: st.and_then(|s| s.beat).map(when),
        journal: st.map(|s| s.journal),
        last_error: st.and_then(|s| s.last_error.clone()),
        busy: st
            .map(|s| {
                [
                    (s.drafting_since, "drafting a proposal"),
                    (s.checking_since, "running the 6-hourly checks"),
                ]
                .into_iter()
                .filter_map(|(since, what)| since.map(|t| format!("{what} (since {})", when(t))))
                .collect()
            })
            .unwrap_or_default(),
        drafter: Drafter::from(&p.drafter),
        connections: p.connections.clone(),
        main_model: p.main_model.clone(),
        spent_today: st.map_or(0.0, |s| s.drafter_usd_today),
        drafts_today: st.map_or(0, |s| s.drafts_today),
        note: note(&p.note),
    }
}

fn privacy(p: &reeve_app::overlay::PrivacyPanel) -> Privacy {
    use reeve_core::privacy::Level;
    Privacy {
        level: Level::parse(&p.cfg.level).as_str(),
        background: Level::parse(&p.cfg.background).as_str(),
        no_training: p.cfg.no_training,
        zdr: p.cfg.zdr,
        terms: p.cfg.terms.clone(),
        local: p.local,
        openrouter: p.openrouter,
        masked: p
            .state
            .as_ref()
            .map(|s| {
                s.entries
                    .iter()
                    .map(|e| (e.placeholder.clone(), e.kind.label(), e.preview()))
                    .collect()
            })
            .unwrap_or_default(),
        note: note(&p.note),
    }
}

fn settings(v: &View) -> Settings {
    let rows = v.overlays.iter().find_map(|o| match o {
        Overlay::Providers(p) => Some(&p.rows),
        _ => None,
    });
    let models = v.overlays.iter().rev().find_map(|o| match o {
        Overlay::Models(m) if !m.for_drafter => Some(picker(m)),
        _ => None,
    });
    let drafter_models = v.overlays.iter().rev().find_map(|o| match o {
        Overlay::Models(m) if m.for_drafter => Some(picker(m)),
        _ => None,
    });
    Settings {
        connections: rows
            .map(|rows| {
                rows.iter()
                    .map(|r| Connection {
                        name: r.name.clone(),
                        kind: r.kind.clone(),
                        base_url: r.base_url.clone(),
                        key: r.key.clone(),
                        active: r.active,
                        model: r.model.clone(),
                        status: note(&r.status),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        models,
        kinds: reeve_app::overlay::KINDS.to_vec(),
        yolo: v.yolo,
        auto_undo: v.auto_undo,
        observer: v.overlays.iter().rev().find_map(|o| match o {
            Overlay::Observer(p) => Some(observer(p)),
            _ => None,
        }),
        drafter_models,
        privacy: v.overlays.iter().rev().find_map(|o| match o {
            Overlay::Privacy(p) => Some(privacy(p)),
            _ => None,
        }),
        focus: v
            .overlays
            .iter()
            .rev()
            .find_map(section)
            .unwrap_or("connections"),
        form: v.overlays.iter().rev().find_map(|o| match o {
            Overlay::Settings(p) => Some(settings_form(p)),
            _ => None,
        }),
        appearance: appearance(
            &v.appearance,
            v.overlays.iter().rev().find_map(|o| match o {
                Overlay::Settings(p) => Some(&**p),
                _ => None,
            }),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_app::overlay::{Providers, ReceiptsPanel};
    use reeve_observer::HostInfo;

    #[test]
    fn the_open_panel_is_the_area_and_settings_sits_on_top() {
        let mut v = View::new(HostInfo::default());
        assert_eq!(of(&v), None, "the board has no area");
        v.overlays.push(Overlay::Receipts(ReceiptsPanel::default()));
        assert!(matches!(of(&v), Some(Area::Activity(a)) if a.receipts.is_empty()));
        v.overlays.push(Overlay::Providers(Providers::default()));
        assert!(matches!(of(&v), Some(Area::Settings(_))));
        assert_eq!(crate::state::of(&v).open, "settings");
    }

    #[test]
    fn settings_holds_the_observer_and_privacy_and_says_which_was_asked_for() {
        use reeve_app::overlay::{ObserverPanel, PrivacyPanel};
        let mut v = View::new(HostInfo::default());
        let obs = || {
            Overlay::Observer(ObserverPanel {
                service: "active".into(),
                status: None,
                drafter: reeve_core::config::DrafterConfig::default(),
                connections: vec!["openrouter".into()],
                main_model: "m".into(),
                field: 0,
                note: None,
            })
        };
        let priv_ = || {
            Overlay::Privacy(PrivacyPanel {
                cfg: reeve_core::config::PrivacyConfig::default(),
                state: None,
                local: false,
                openrouter: true,
                scroll: 0,
                note: None,
            })
        };
        v.overlays = vec![priv_(), Overlay::Providers(Providers::default()), obs()];
        let Some(Area::Settings(s)) = of(&v) else {
            panic!("settings")
        };
        assert_eq!(s.focus, "observer");
        assert_eq!(s.observer.as_ref().unwrap().service, "active");
        assert_eq!(s.privacy.as_ref().unwrap().level, "standard");
        assert_eq!(crate::state::of(&v).open, "settings");
        v.overlays = vec![obs(), priv_(), Overlay::Providers(Providers::default())];
        let Some(Area::Settings(s)) = of(&v) else {
            panic!("settings")
        };
        assert_eq!(s.focus, "connections");
        // The drafter's picker is the observer's, not the main one.
        let mut m = reeve_app::overlay::ModelPicker::loading("openrouter", None, None);
        m.for_drafter = true;
        v.overlays.push(Overlay::Models(m));
        let Some(Area::Settings(s)) = of(&v) else {
            panic!("settings")
        };
        assert_eq!(s.focus, "observer");
        assert!(s.drafter_models.is_some() && s.models.is_none());
    }

    #[test]
    fn a_failed_snapshot_reaches_the_page() {
        let mut r = reeve_core::receipts::Receipt::draft(
            "s",
            "shell",
            serde_json::json!({"command": "sudo dnf install htop"}),
            reeve_core::policy::Tier::T2,
        );
        r.seq = 1;
        r.snapshot_failed = Some("Creating snapshot failed.".into());
        let mut plain = r.clone();
        plain.seq = 2;
        plain.snapshot_failed = None;
        let mut blank = r.clone();
        blank.seq = 3;
        blank.snapshot_failed = Some("\x07".into());
        let mut v = View::new(HostInfo::default());
        v.overlays
            .push(Overlay::Receipts(ReceiptsPanel::new(vec![plain, r, blank])));
        let Some(Area::Activity(a)) = of(&v) else {
            panic!("activity")
        };
        let failed = a.receipts.iter().find(|r| r.seq == 1).unwrap();
        assert_eq!(failed.snapshot, None);
        assert_eq!(
            failed.snapshot_failed.as_deref(),
            Some("snapshot failed: Creating snapshot failed.")
        );
        let plain = a.receipts.iter().find(|r| r.seq == 2).unwrap();
        assert_eq!(plain.snapshot_failed, None);
        // A stored reason that cleans to nothing still reaches the page
        // as a failure, never as an empty (falsy) string.
        let blank = a.receipts.iter().find(|r| r.seq == 3).unwrap();
        assert_eq!(
            blank.snapshot_failed.as_deref(),
            Some("snapshot failed: snapper gave no reason")
        );
        // The page reads it by this name.
        let json = serde_json::to_value(failed).unwrap();
        assert_eq!(
            json["snapshot_failed"],
            "snapshot failed: Creating snapshot failed."
        );
    }

    /// The receipt detail gets the TUI's words (#104): the change, the
    /// snapper range, the risk, the hash chain and the arguments.
    #[test]
    fn a_receipt_carries_its_change_snapshots_and_chain() {
        let mut r = reeve_core::receipts::Receipt::draft(
            "s",
            "pkg_install",
            serde_json::json!({"packages": ["htop"]}),
            reeve_core::policy::Tier::T2,
        );
        r.seq = 4;
        r.txn = Some("tx-9".into());
        r.reasons = vec!["changes installed packages".into(), "as root".into()];
        r.prev = "0123456789abcdef".into();
        r.hash = "fedcba9876543210".into();
        r.snapshot = Some(reeve_core::snapshots::SnapPair {
            config: "root".into(),
            pre: 12,
            post: Some(13),
        });
        let facts = reeve_app::safety::ReceiptFacts::of(&r);
        let mut v = View::new(HostInfo::default());
        v.overlays
            .push(Overlay::Receipts(ReceiptsPanel::new(vec![r])));
        let Some(Area::Activity(a)) = of(&v) else {
            panic!("activity")
        };
        let got = &a.receipts[0];
        assert_eq!(got.snapshot.as_deref(), Some("snapper root #12..#13"));
        assert_eq!(got.snapshot_failed, None);
        assert_eq!(got.txn.as_deref(), Some("tx-9"));
        assert_eq!(
            got.risk.as_deref(),
            Some("changes installed packages · as root")
        );
        assert_eq!(got.prev, "0123456789abcdef");
        assert_eq!(got.hash, "fedcba9876543210");
        assert_eq!(got.args, r#"{"packages":["htop"]}"#);
        // The same facts the TUI draws.
        assert_eq!(got.txn, facts.txn);
        assert_eq!(got.risk, facts.risk);
        assert_eq!(
            Some(reeve_app::safety::Snapshot::Taken(
                got.snapshot.clone().unwrap()
            )),
            facts.snapshot
        );
        assert_eq!(got.args, facts.args);
        let json = serde_json::to_value(got).unwrap();
        for k in ["snapshot", "txn", "risk", "prev", "hash", "args"] {
            assert!(json.get(k).is_some(), "the page reads {k}");
        }
    }

    /// A finding the drafter passed over says why, as the TUI does (#104).
    #[test]
    fn a_finding_carries_its_draft_note() {
        let mut f: reeve_core::findings::Finding = serde_json::from_value(serde_json::json!({
            "id": "f1", "severity": "warning", "title": "t", "detail": "",
            "first_seen": "2026-12-01T00:00:00Z", "last_seen": "2026-12-01T00:00:00Z",
            "count": 1, "status": "open",
        }))
        .unwrap();
        f.draft_note = Some("today's drafting budget is spent".into());
        let mut v = View::new(HostInfo::default());
        v.overlays
            .push(Overlay::Findings(reeve_app::overlay::FindingsPanel {
                items: vec![f.clone()],
                ..Default::default()
            }));
        let Some(Area::Findings(a)) = of(&v) else {
            panic!("findings")
        };
        assert_eq!(
            a.items[0].draft_note.as_deref(),
            Some("no draft: today's drafting budget is spent")
        );
        assert_eq!(a.items[0].draft_note, reeve_app::safety::draft_note(&f));
    }

    #[test]
    fn names_round_trip_for_the_buttons() {
        for s in ["open", "acknowledged", "resolved", "dismissed"] {
            assert_eq!(finding_status(finding_status_named(s).unwrap()), s);
        }
        for s in ["facts", "baselines", "runbooks", "preferences"] {
            assert_eq!(layer_name(layer_named(s).unwrap()), s);
        }
        assert!(range_named("day").is_some() && range_named("year").is_none());
    }

    #[test]
    fn spend_caps_keep_their_names() {
        let mut v = View::new(HostInfo::default());
        v.overlays
            .push(Overlay::Spend(reeve_app::overlay::SpendPanel {
                caps: (2.0, 0.5, 30.0, 0.0),
                drafter_cap: Some(1.0),
                ..Default::default()
            }));
        let Some(Area::Spend(s)) = of(&v) else {
            panic!("spend")
        };
        assert_eq!(
            (s.caps.daily, s.caps.session, s.caps.monthly),
            (2.0, 0.5, 30.0)
        );
        assert_eq!(s.caps.drafter, Some(1.0));
    }

    /// The Health page's history has the TUI's temperature and network
    /// charts and its disk forecast, in the same words.
    #[test]
    fn health_history_has_temperature_network_and_the_disk_forecast() {
        use reeve_observer::report::{DiskTrend, Point, Stat};
        let home = tempfile::tempdir().unwrap();
        let mut r = reeve_observer::report::gather(home.path(), 1);
        let t = chrono::Utc::now();
        r.points = vec![
            (
                t,
                Some(Point {
                    temp: Some(61.0),
                    rx: 2_300_000.0,
                    ..Default::default()
                }),
            ),
            (t, None),
            (
                t,
                Some(Point {
                    temp: None,
                    rx: 500.0,
                    ..Default::default()
                }),
            ),
        ];
        r.temp = Some(Stat {
            min: 40.0,
            avg: 52.0,
            max: 81.0,
            max_at: None,
        });
        r.disks = vec![DiskTrend {
            mount: "/home".into(),
            now: 0.8,
            total: 100 << 30,
            used: 80 << 30,
            per_day: 0.01,
            days_to_full: Some(20.0),
            series: vec![],
        }];
        let g = report(&r);
        assert_eq!(g.temp, [Some(61.0), None, None]);
        assert_eq!(g.rx, [Some(2_300_000.0), None, Some(500.0)]);
        assert_eq!(g.temp_caption, "avg 52 · peak 81°C");
        assert_eq!(g.net_caption, "peak 2.3M/s");
        assert_eq!(g.net_top, 2_300_000.0);
        assert_eq!(g.net_top_label, "2.3M/s");
        assert_eq!(g.net_mid_label, "1.1M/s");
        assert_eq!(
            g.disks,
            [DiskRow {
                mount: "/home".into(),
                used: 0.8,
                grows: "+1.0G".into(),
                full_in: "20 days".into(),
                soon: true,
            }]
        );
        r.temp = None;
        assert_eq!(report(&r).temp_caption, "", "no sensor: no chart");
    }
}
