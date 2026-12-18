//! The standing order form. Every part of an order in plain words, each
//! with a line on what it means, and beside it what the order will do,
//! written out as a sentence. Orders (F7): `n` opens it (empty, or from an
//! example), `e` edits the selected order, and `ctrl+s` checks and saves it
//! to `~/.reeve/orders/`.

use chrono::NaiveTime;

use crate::key::{KeyCode, KeyEvent, KeyModifiers};

pub use reeve_core::orders::slug;
use reeve_core::orders::{
    Budget, EXAMPLES, FINDING_KINDS, Order, Schedule, Scope, TOOL_GROUPS, Trigger, limits_for,
};
use reeve_core::policy::Tier;

use crate::overlay::Action;

/// An editable line or block of text, with a cursor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Text {
    /// The text.
    pub s: String,
    /// Cursor, a byte offset.
    pub cur: usize,
}

impl Text {
    pub fn new(s: impl Into<String>) -> Self {
        let s = s.into();
        let cur = s.len();
        Self { s, cur }
    }

    pub fn insert(&mut self, c: char) {
        self.s.insert(self.cur, c);
        self.cur += c.len_utf8();
    }

    pub fn backspace(&mut self) {
        if let Some((i, _)) = self.s[..self.cur].char_indices().next_back() {
            self.s.replace_range(i..self.cur, "");
            self.cur = i;
        }
    }

    pub fn delete(&mut self) {
        if let Some(c) = self.s[self.cur..].chars().next() {
            self.s.replace_range(self.cur..self.cur + c.len_utf8(), "");
        }
    }

    pub fn left(&mut self) {
        if let Some((i, _)) = self.s[..self.cur].char_indices().next_back() {
            self.cur = i;
        }
    }

    pub fn right(&mut self) {
        if let Some(c) = self.s[self.cur..].chars().next() {
            self.cur += c.len_utf8();
        }
    }

    /// Non-empty lines, trimmed.
    pub fn lines(&self) -> Vec<String> {
        self.s
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect()
    }
}

/// One part of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Begin from an example (new orders only).
    Start,
    /// Its name.
    Name,
    /// What to do.
    Task,
    /// Schedule, findings, or both.
    When,
    /// How often.
    Repeat,
    /// Every how many hours or minutes.
    Every,
    /// At what time.
    Time,
    /// On which day.
    Day,
    /// A finding kind to act on.
    Kind(usize),
    /// Other finding patterns.
    Custom,
    /// The least severe finding that counts.
    Severity,
    /// The highest tier.
    Tier,
    /// A group of tools it may use.
    Tool(usize),
    /// Commands it may run.
    Commands,
    /// Files it may change.
    Paths,
    /// Most per run.
    PerRun,
    /// Most runs a day.
    PerDay,
    /// Least hours between runs.
    Between,
    /// When to tell you.
    Notify,
    /// On or off.
    Enabled,
}

pub enum Kind {
    Line,
    Block,
    Choice,
    Check,
}

impl Field {
    pub fn kind(self) -> Kind {
        match self {
            Field::Task | Field::Custom | Field::Commands | Field::Paths => Kind::Block,
            Field::Name
            | Field::Every
            | Field::Time
            | Field::PerRun
            | Field::PerDay
            | Field::Between => Kind::Line,
            Field::Kind(_) | Field::Tool(_) | Field::Enabled => Kind::Check,
            _ => Kind::Choice,
        }
    }

    /// Which numbered section it's in.
    pub fn section(self) -> usize {
        match self {
            Field::Start | Field::Name | Field::Task => 0,
            Field::When
            | Field::Repeat
            | Field::Every
            | Field::Time
            | Field::Day
            | Field::Kind(_)
            | Field::Custom
            | Field::Severity => 1,
            Field::Tier | Field::Tool(_) | Field::Commands | Field::Paths => 2,
            Field::PerRun | Field::PerDay | Field::Between => 3,
            Field::Notify | Field::Enabled => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Field::Start => "start from",
            Field::Name => "name",
            Field::Task => "what to do",
            Field::When => "it runs",
            Field::Repeat => "how often",
            Field::Every => "every",
            Field::Time => "at",
            Field::Day => "on",
            Field::Kind(0) => "when reeved finds",
            Field::Custom => "other findings",
            Field::Severity => "at least",
            Field::Tier => "at most",
            Field::Tool(0) => "using",
            Field::Commands => "commands",
            Field::Paths => "files",
            Field::PerRun => "per run",
            Field::PerDay => "runs a day",
            Field::Between => "between runs",
            Field::Notify => "tell me",
            Field::Enabled => "turn it on",
            Field::Kind(_) | Field::Tool(_) => "",
        }
    }

    /// One line on what it means. Checkbox groups explain once, on their last row.
    pub fn help(self, repeat: usize) -> &'static str {
        match self {
            Field::Start => "Begin blank, or from an example you can change.",
            Field::Name => "A short name you'll recognize in the list.",
            Field::Task => {
                "In your words: what to check first, what to change, what to report, and when to do nothing. Reeve reads this every time it runs."
            }
            Field::When => {
                "On a schedule, when reeved (Reeve's observer) finds a problem, or both. reeved must be running."
            }
            Field::Repeat => "Missed runs (the machine was off) happen when reeved is next up.",
            Field::Every if repeat == 2 => "How many hours between runs.",
            Field::Every => "How many minutes between runs (at least 5).",
            Field::Time => "24-hour clock, like 03:00.",
            Field::Day => "",
            Field::Kind(i) if i + 1 == FINDING_KINDS.len() => {
                "Tick what should start a run. The findings screen (F3) shows what reeved has found."
            }
            Field::Custom => {
                "Findings by id, one per line. * matches anything: unit-failed:bluetooth*, disk-full:/home"
            }
            Field::Severity => "Findings less serious than this don't start a run.",
            Field::Tier => {
                "The most it may do on its own. Anything more is refused and waits for you as a proposal. The floor (T3) always needs you."
            }
            Field::Tool(i) if i + 1 == TOOL_GROUPS.len() => {
                "How it may change things. Reading is always allowed. None ticked: any, still limited by the lists below."
            }
            Field::Commands => {
                "Commands it may run to change things, one per line. * is one word: sudo journalctl --vacuum-size=*. sudo needs a sudoers rule (s in Orders shows it)."
            }
            Field::Paths => {
                "Files it may write, edit, move, or delete, one per line. ** covers a folder: ~/.cache/thumbnails/**"
            }
            Field::PerRun => "The most one run may spend on the model, in dollars.",
            Field::PerDay => "The most times it runs in one day.",
            Field::Between => "The least time between two runs, in hours.",
            Field::Notify => "A proposal (it needed something it may not do) always pops up.",
            Field::Enabled => {
                "Leave off to read it through first: space in Orders turns it on later."
            }
            Field::Kind(_) | Field::Tool(_) => "",
        }
    }
}

/// `it runs`.
pub const WHEN: [&str; 3] = ["on a schedule", "when reeved finds something", "both"];
/// `how often`.
pub const REPEAT: [&str; 4] = [
    "every day",
    "every week",
    "every few hours",
    "every few minutes",
];
/// `on`.
pub const DAYS: [(&str, &str); 7] = [
    ("mon", "Monday"),
    ("tue", "Tuesday"),
    ("wed", "Wednesday"),
    ("thu", "Thursday"),
    ("fri", "Friday"),
    ("sat", "Saturday"),
    ("sun", "Sunday"),
];
/// `at least`.
pub const SEVERITY: [&str; 3] = ["info", "warning", "critical"];
/// `at most`.
pub const TIERS: [(Tier, &str); 3] = [
    (Tier::T0, "T0 look and report"),
    (Tier::T1, "T1 your files and user services"),
    (Tier::T2, "T2 the system: packages, services, sudo"),
];
/// `tell me`.
pub const NOTIFY: [(&str, &str); 3] = [
    ("never", "only when it needs me"),
    ("after", "after every run"),
    ("before", "when it starts, and after"),
];

/// The form's state.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderForm {
    /// The order's id, when editing one.
    pub editing: Option<String>,
    /// The example it started from (0 is blank).
    pub start: usize,
    /// Name.
    pub name: Text,
    /// What to do.
    pub task: Text,
    /// Index into [`WHEN`].
    pub when: usize,
    /// Index into [`REPEAT`].
    pub repeat: usize,
    /// Hours or minutes.
    pub every: Text,
    /// `03:00`.
    pub time: Text,
    /// Index into [`DAYS`].
    pub day: usize,
    /// Ticked [`FINDING_KINDS`].
    pub kinds: Vec<bool>,
    /// Other finding patterns.
    pub custom: Text,
    /// Index into [`SEVERITY`].
    pub severity: usize,
    /// Index into [`TIERS`].
    pub tier: usize,
    /// Ticked [`TOOL_GROUPS`].
    pub tools: Vec<bool>,
    /// Tools the order names that no group covers (kept as they are).
    pub other_tools: Vec<String>,
    /// Command globs.
    pub commands: Text,
    /// Path globs.
    pub paths: Text,
    /// Dollars.
    pub per_run: Text,
    /// Count.
    pub per_day: Text,
    /// Hours.
    pub between: Text,
    /// Index into [`NOTIFY`].
    pub notify: usize,
    /// On.
    pub enabled: bool,
    /// Kept from the file.
    pub connection: Option<String>,
    /// Kept from the file.
    pub model: Option<String>,
    /// Focused field, an index into [`OrderForm::fields`].
    pub focus: usize,
    /// Changed since opened.
    pub dirty: bool,
    /// Esc was pressed once with changes.
    pub confirm_close: bool,
    /// Why it can't be saved yet.
    pub error: Option<String>,
    /// A word about the last key (what a second press would do), until
    /// the next key.
    pub note: Option<String>,
    /// Typed into since the last "start from" pick: picking another asks.
    pub typed: bool,
    /// "Start from" pressed once over typing.
    pub confirm_start: bool,
    /// The order as it was opened, when editing: saving writes only what
    /// changed since.
    pub base: Option<Order>,
    /// Save anyway: over a clash in the file, or where it was deleted.
    pub over: bool,
    /// Brought back from an unsaved draft.
    pub restored: bool,
    /// The limits were typed by hand: a new schedule leaves them be.
    pub limits_typed: bool,
    /// Closed once with changes: closing it again throws it away.
    pub closed: bool,
}

impl OrderForm {
    /// An empty order, off, with safe limits.
    pub fn new() -> Self {
        Self {
            editing: None,
            start: 0,
            name: Text::default(),
            task: Text::default(),
            when: 0,
            repeat: 0,
            every: Text::new("6"),
            time: Text::new("03:00"),
            day: 6,
            kinds: vec![false; FINDING_KINDS.len()],
            custom: Text::default(),
            severity: 1,
            tier: 1,
            tools: TOOL_GROUPS.iter().map(|(_, t)| t == &["shell"]).collect(),
            other_tools: Vec::new(),
            commands: Text::default(),
            paths: Text::default(),
            per_run: Text::new("0.05"),
            per_day: Text::new(limits_for(Some("daily 03:00")).0.to_string()),
            between: Text::new(number(limits_for(Some("daily 03:00")).1)),
            notify: 0,
            enabled: false,
            connection: None,
            model: None,
            focus: 0,
            dirty: false,
            confirm_close: false,
            error: None,
            note: None,
            typed: false,
            confirm_start: false,
            base: None,
            over: false,
            restored: false,
            limits_typed: false,
            closed: false,
        }
    }

    /// An existing order, to edit.
    pub fn edit(o: &Order) -> Self {
        let mut f = Self::from_order(o);
        f.editing = Some(o.id.clone());
        f.base = Some(o.clone());
        f
    }

    pub fn from_order(o: &Order) -> Self {
        let mut f = Self::new();
        f.name = Text::new(o.name.clone());
        f.task = Text::new(o.task.trim().to_string());
        let has_schedule = o.trigger.schedule.is_some();
        let has_findings = !o.trigger.findings.is_empty();
        f.when = match (has_schedule, has_findings) {
            (true, true) => 2,
            (false, true) => 1,
            _ => 0,
        };
        if let Some(s) = o
            .trigger
            .schedule
            .as_deref()
            .and_then(|s| Schedule::parse(s).ok())
        {
            match s {
                Schedule::Daily(t) => {
                    f.repeat = 0;
                    f.time = Text::new(t.format("%H:%M").to_string());
                }
                Schedule::Weekly(d, t) => {
                    f.repeat = 1;
                    f.day = d.num_days_from_monday() as usize;
                    f.time = Text::new(t.format("%H:%M").to_string());
                }
                Schedule::Every(min) if min % 60 == 0 => {
                    f.repeat = 2;
                    f.every = Text::new((min / 60).to_string());
                }
                Schedule::Every(min) => {
                    f.repeat = 3;
                    f.every = Text::new(min.to_string());
                }
            }
        }
        let mut custom = Vec::new();
        for pat in &o.trigger.findings {
            match FINDING_KINDS.iter().position(|(k, _)| k == pat) {
                Some(i) => f.kinds[i] = true,
                None => custom.push(pat.clone()),
            }
        }
        f.custom = Text::new(custom.join("\n"));
        f.severity = o
            .trigger
            .min_severity
            .as_deref()
            .and_then(|s| SEVERITY.iter().position(|x| x.eq_ignore_ascii_case(s)))
            .unwrap_or(0);
        f.tier = TIERS
            .iter()
            .position(|(t, _)| *t == o.scope.max_tier)
            .unwrap_or(1);
        f.tools = TOOL_GROUPS
            .iter()
            .map(|(_, names)| names.iter().all(|n| o.scope.tools.iter().any(|t| t == n)))
            .collect();
        f.other_tools = o
            .scope
            .tools
            .iter()
            .filter(|t| {
                !TOOL_GROUPS
                    .iter()
                    .any(|(_, names)| names.contains(&t.as_str()))
            })
            .cloned()
            .collect();
        f.commands = Text::new(o.scope.commands.join("\n"));
        f.paths = Text::new(o.scope.paths.join("\n"));
        f.per_run = Text::new(number(o.budget.per_run_usd));
        f.per_day = Text::new(o.budget.runs_per_day.to_string());
        f.between = Text::new(number(o.budget.cooldown_hours));
        f.notify = NOTIFY.iter().position(|(n, _)| *n == o.notify).unwrap_or(0);
        f.enabled = o.enabled;
        f.connection.clone_from(&o.connection);
        f.model.clone_from(&o.model);
        f
    }

    /// Changed by hand.
    pub fn touch(&mut self) {
        self.dirty = true;
        self.typed = true;
    }

    /// Fill the form from example `i` (0 empties it).
    pub fn start_from(&mut self, i: usize) {
        let focus = self.focus;
        let mut next = match i.checked_sub(1).and_then(|k| EXAMPLES.get(k)) {
            Some((id, text)) => reeve_core::orders::parse(id, text)
                .map(|mut o| {
                    o.enabled = false;
                    Self::from_order(&o)
                })
                .unwrap_or_else(|_| Self::new()),
            None => Self::new(),
        };
        next.start = i;
        next.focus = focus;
        next.dirty = true;
        *self = next;
    }

    /// The fields showing, in order: what's hidden depends on the choices.
    pub fn fields(&self) -> Vec<Field> {
        let mut v = Vec::new();
        if self.editing.is_none() {
            v.push(Field::Start);
        }
        v.extend([Field::Name, Field::Task, Field::When]);
        if self.when != 1 {
            v.push(Field::Repeat);
            match self.repeat {
                0 => v.push(Field::Time),
                1 => v.extend([Field::Day, Field::Time]),
                _ => v.push(Field::Every),
            }
        }
        if self.when != 0 {
            v.extend((0..FINDING_KINDS.len()).map(Field::Kind));
            v.extend([Field::Custom, Field::Severity]);
        }
        v.push(Field::Tier);
        if self.tier > 0 {
            v.extend((0..TOOL_GROUPS.len()).map(Field::Tool));
            v.extend([Field::Commands, Field::Paths]);
        }
        v.extend([
            Field::PerRun,
            Field::PerDay,
            Field::Between,
            Field::Notify,
            Field::Enabled,
        ]);
        v
    }

    /// The field with the focus.
    pub fn focused(&self) -> Field {
        let f = self.fields();
        f[self.focus.min(f.len() - 1)]
    }

    pub fn focus_on(&mut self, field: Field) {
        if let Some(i) = self.fields().iter().position(|f| *f == field) {
            self.focus = i;
        }
    }

    pub fn text_mut(&mut self, f: Field) -> Option<&mut Text> {
        Some(match f {
            Field::Name => &mut self.name,
            Field::Task => &mut self.task,
            Field::Every => &mut self.every,
            Field::Time => &mut self.time,
            Field::Custom => &mut self.custom,
            Field::Commands => &mut self.commands,
            Field::Paths => &mut self.paths,
            Field::PerRun => &mut self.per_run,
            Field::PerDay => &mut self.per_day,
            Field::Between => &mut self.between,
            _ => return None,
        })
    }

    pub fn text(&self, f: Field) -> Option<&Text> {
        Some(match f {
            Field::Name => &self.name,
            Field::Task => &self.task,
            Field::Every => &self.every,
            Field::Time => &self.time,
            Field::Custom => &self.custom,
            Field::Commands => &self.commands,
            Field::Paths => &self.paths,
            Field::PerRun => &self.per_run,
            Field::PerDay => &self.per_day,
            Field::Between => &self.between,
            _ => return None,
        })
    }

    /// Step a choice by `d` (±1), wrapping.
    pub fn choose(&mut self, f: Field, d: isize) {
        let step = |v: usize, n: usize| ((v as isize + d).rem_euclid(n as isize)) as usize;
        match f {
            Field::Start => {
                if self.typed && !self.confirm_start {
                    self.confirm_start = true;
                    self.note = Some(
                        "that replaces what you've written here: press it again to switch".into(),
                    );
                    return;
                }
                let i = step(self.start, EXAMPLES.len() + 1);
                self.start_from(i);
                return;
            }
            Field::When => self.when = step(self.when, WHEN.len()),
            Field::Repeat => self.repeat = step(self.repeat, REPEAT.len()),
            Field::Day => self.day = step(self.day, DAYS.len()),
            Field::Severity => self.severity = step(self.severity, SEVERITY.len()),
            Field::Tier => self.tier = step(self.tier, TIERS.len()),
            Field::Notify => self.notify = step(self.notify, NOTIFY.len()),
            _ => return,
        }
        self.touch();
    }

    pub fn toggle(&mut self, f: Field) {
        match f {
            Field::Kind(i) => self.kinds[i] = !self.kinds[i],
            Field::Tool(i) => self.tools[i] = !self.tools[i],
            Field::Enabled => self.enabled = !self.enabled,
            _ => return,
        }
        self.touch();
    }

    /// The schedule, as the order file writes it.
    pub fn schedule(&self) -> Result<String, (Field, String)> {
        let time = self.time.s.trim();
        let t = || {
            NaiveTime::parse_from_str(time, "%H:%M")
                .map(|t| t.format("%H:%M").to_string())
                .map_err(|_| (Field::Time, format!("{time:?} isn't a time like 03:00")))
        };
        let n = || {
            self.every
                .s
                .trim()
                .parse::<u32>()
                .map_err(|_| (Field::Every, "give a whole number".to_string()))
        };
        let s = match self.repeat {
            0 => format!("daily {}", t()?),
            1 => format!("weekly {} {}", DAYS[self.day].0, t()?),
            2 => match n()? {
                0 => return Err((Field::Every, "at least every hour".into())),
                h => format!("every {h}h"),
            },
            _ => match n()? {
                m if m < 5 => return Err((Field::Every, "at least every 5 minutes".into())),
                m => format!("every {m}m"),
            },
        };
        Schedule::parse(&s).map_err(|e| (Field::Repeat, e))?;
        Ok(s)
    }

    /// The schedule it would save, if any.
    pub fn saved_schedule(&self) -> Option<String> {
        (self.when != 1).then(|| self.schedule().ok()).flatten()
    }

    pub fn findings(&self) -> Vec<String> {
        let mut v: Vec<String> = FINDING_KINDS
            .iter()
            .zip(&self.kinds)
            .filter(|(_, on)| **on)
            .map(|((k, _), _)| (*k).to_string())
            .collect();
        v.extend(self.custom.lines());
        v
    }

    pub fn tool_names(&self) -> Vec<String> {
        let mut v: Vec<String> = TOOL_GROUPS
            .iter()
            .zip(&self.tools)
            .filter(|(_, on)| **on)
            .flat_map(|((_, names), _)| names.iter().map(|n| (*n).to_string()))
            .collect();
        v.extend(self.other_tools.iter().cloned());
        v
    }

    /// The order the form describes, or the first thing that stops it, and where.
    pub fn order(&self) -> Result<Order, (Field, String)> {
        let name = self.name.s.trim();
        if name.is_empty() {
            return Err((Field::Name, "give it a name".into()));
        }
        let task = self.task.s.trim();
        if task.is_empty() {
            return Err((Field::Task, "say what Reeve should do".into()));
        }
        let schedule = if self.when != 1 {
            Some(self.schedule()?)
        } else {
            None
        };
        let findings = if self.when != 0 {
            self.findings()
        } else {
            Vec::new()
        };
        if self.when != 0 && findings.is_empty() {
            return Err((
                Field::Kind(0),
                "tick at least one thing reeved finds (or run it on a schedule)".into(),
            ));
        }
        let money = |t: &Text, f: Field| {
            t.s.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .ok_or((f, format!("{:?} isn't a number", t.s.trim())))
        };
        let per_run = money(&self.per_run, Field::PerRun)?;
        if per_run <= 0.0 {
            return Err((
                Field::PerRun,
                "give it something to spend, like 0.05".into(),
            ));
        }
        let per_day = self
            .per_day
            .s
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|n| *n >= 1)
            .ok_or((Field::PerDay, "at least 1 run a day".to_string()))?;
        let between = money(&self.between, Field::Between)?;
        let tier = TIERS[self.tier].0;
        let changes = tier > Tier::T0;
        Ok(Order {
            id: self.editing.clone().unwrap_or_default(),
            name: name.to_string(),
            task: task.to_string(),
            enabled: self.enabled,
            trigger: Trigger {
                findings,
                schedule,
                // info is every finding, which is what leaving it out means.
                min_severity: (self.when != 0 && self.severity > 0)
                    .then(|| SEVERITY[self.severity].to_string()),
            },
            scope: Scope {
                max_tier: tier,
                tools: if changes {
                    self.tool_names()
                } else {
                    Vec::new()
                },
                commands: if changes {
                    self.commands.lines()
                } else {
                    Vec::new()
                },
                paths: if changes {
                    self.paths.lines()
                } else {
                    Vec::new()
                },
            },
            budget: Budget {
                per_run_usd: per_run,
                runs_per_day: per_day,
                cooldown_hours: between,
            },
            connection: self.connection.clone(),
            model: self.model.clone(),
            notify: NOTIFY[self.notify].0.to_string(),
        })
    }

    /// Handle a key.
    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let n = self.fields().len();
        let f = self.focused();
        if k.code != KeyCode::Esc {
            self.confirm_close = false;
        }
        let before = self.saved_schedule();
        // Only what types into them (a ctrl+key doesn't).
        if matches!(f, Field::PerDay | Field::Between)
            && (matches!(k.code, KeyCode::Backspace | KeyCode::Delete)
                || matches!(k.code, KeyCode::Char(_)) && !ctrl)
        {
            self.limits_typed = true;
        }
        let picking = f == Field::Start
            && matches!(k.code, KeyCode::Left | KeyCode::Right | KeyCode::Char(' '));
        if !picking {
            self.confirm_start = false;
        }
        self.note = None;
        match k.code {
            KeyCode::Esc => {
                if self.dirty && !self.confirm_close {
                    self.confirm_close = true;
                    self.error = None;
                    self.note = Some(if self.closed {
                        "esc again to throw this draft away".into()
                    } else {
                        "esc again to close: n brings it back until you quit".into()
                    });
                    return Action::None;
                }
                return Action::Close;
            }
            KeyCode::Char('s') if ctrl => return self.save(),
            KeyCode::Up | KeyCode::BackTab => self.focus = self.focus.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => self.focus = (self.focus + 1).min(n - 1),
            KeyCode::PageUp => self.focus = self.focus.saturating_sub(5),
            KeyCode::PageDown => self.focus = (self.focus + 5).min(n - 1),
            KeyCode::Enter => match f.kind() {
                Kind::Block if !alt => {
                    if let Some(t) = self.text_mut(f) {
                        t.insert('\n');
                        self.touch();
                    }
                }
                Kind::Check => self.toggle(f),
                _ => self.focus = (self.focus + 1).min(n - 1),
            },
            KeyCode::Left => match f.kind() {
                Kind::Choice => self.choose(f, -1),
                _ => {
                    if let Some(t) = self.text_mut(f) {
                        t.left();
                    }
                }
            },
            KeyCode::Right => match f.kind() {
                Kind::Choice => self.choose(f, 1),
                _ => {
                    if let Some(t) = self.text_mut(f) {
                        t.right();
                    }
                }
            },
            KeyCode::Char(' ') if matches!(f.kind(), Kind::Check) => self.toggle(f),
            KeyCode::Char(' ') if matches!(f.kind(), Kind::Choice) => self.choose(f, 1),
            KeyCode::Home => {
                if let Some(t) = self.text_mut(f) {
                    t.cur = 0;
                }
            }
            KeyCode::End => {
                if let Some(t) = self.text_mut(f) {
                    t.cur = t.s.len();
                }
            }
            KeyCode::Backspace => {
                if let Some(t) = self.text_mut(f) {
                    t.backspace();
                    self.touch();
                }
            }
            KeyCode::Delete => {
                if let Some(t) = self.text_mut(f) {
                    t.delete();
                    self.touch();
                }
            }
            KeyCode::Char(c) if !ctrl => {
                if fits(f, c) {
                    if let Some(t) = self.text_mut(f) {
                        t.insert(c);
                        self.touch();
                    }
                }
            }
            _ => {}
        }
        if f != Field::Start {
            self.settle(before);
        }
        Action::None
    }

    /// After a change: a new schedule (it was `before`) brings limits
    /// that let it run each time it's due, unless they were set by hand,
    /// or (editing) the old ones still fit; and the error about what's
    /// being fixed goes once something changes.
    fn settle(&mut self, before: Option<String>) {
        let after = self.saved_schedule();
        if after != before && !self.limits_typed {
            let fits = self.order().is_ok_and(|o| o.pace_warning().is_none());
            if self.editing.is_none() || !fits {
                let (per_day, between) = limits_for(after.as_deref());
                self.per_day = Text::new(per_day.to_string());
                self.between = Text::new(number(between));
            }
        }
        if self.dirty && self.order().is_ok() {
            self.error = None;
        }
    }

    /// Pasted text goes into the focused text field, as typing it would:
    /// only what the field takes, a limit pasted is one set by hand, and a
    /// pasted schedule brings its limits.
    pub fn paste(&mut self, s: &str) {
        let f = self.focused();
        let block = matches!(f.kind(), Kind::Block);
        if self.text(f).is_none() {
            return;
        }
        self.confirm_close = false;
        self.confirm_start = false;
        self.note = None;
        let before = self.saved_schedule();
        let mut changed = false;
        if let Some(t) = self.text_mut(f) {
            for c in s.chars() {
                let take = if c == '\n' { block } else { fits(f, c) };
                if take {
                    t.insert(c);
                    changed = true;
                }
            }
        }
        if !changed {
            return;
        }
        if matches!(f, Field::PerDay | Field::Between) {
            self.limits_typed = true;
        }
        self.touch();
        self.settle(before);
    }
}

/// A character the field takes when typed (or pasted) into it.
fn fits(f: Field, c: char) -> bool {
    match f {
        Field::Every | Field::PerDay => c.is_ascii_digit(),
        Field::PerRun | Field::Between => c.is_ascii_digit() || c == '.',
        Field::Time => c.is_ascii_digit() || c == ':',
        _ => c == '\t' || !c.is_control(),
    }
}

/// Every field of the form as plain values, for a front end that edits
/// them with its own controls (the window) rather than with keys.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values {
    pub name: String,
    pub task: String,
    /// Index into [`WHEN`].
    pub when: usize,
    /// Index into [`REPEAT`].
    pub repeat: usize,
    pub every: String,
    pub time: String,
    /// Index into [`DAYS`].
    pub day: usize,
    /// One per [`FINDING_KINDS`].
    pub kinds: Vec<bool>,
    pub custom: String,
    /// Index into [`SEVERITY`].
    pub severity: usize,
    /// Index into [`TIERS`].
    pub tier: usize,
    /// One per [`TOOL_GROUPS`].
    pub tools: Vec<bool>,
    pub commands: String,
    pub paths: String,
    pub per_run: String,
    pub per_day: String,
    pub between: String,
    /// Index into [`NOTIFY`].
    pub notify: usize,
    pub enabled: bool,
    /// The person changed the limits themselves: a new schedule leaves
    /// them be.
    pub limits_typed: bool,
}

impl OrderForm {
    /// What the form holds, as plain values.
    pub fn values(&self) -> Values {
        Values {
            name: self.name.s.clone(),
            task: self.task.s.clone(),
            when: self.when,
            repeat: self.repeat,
            every: self.every.s.clone(),
            time: self.time.s.clone(),
            day: self.day,
            kinds: self.kinds.clone(),
            custom: self.custom.s.clone(),
            severity: self.severity,
            tier: self.tier,
            tools: self.tools.clone(),
            commands: self.commands.s.clone(),
            paths: self.paths.s.clone(),
            per_run: self.per_run.s.clone(),
            per_day: self.per_day.s.clone(),
            between: self.between.s.clone(),
            notify: self.notify,
            enabled: self.enabled,
            limits_typed: self.limits_typed,
        }
    }

    /// Take every field from `v`, as typing them would: out-of-range
    /// choices are clamped, and a new schedule brings limits that let it
    /// run when due unless the limits were set by hand.
    pub fn set(&mut self, v: Values) {
        if v == self.values() {
            return;
        }
        let before = self.saved_schedule();
        let fit = |i: usize, n: usize| i.min(n.saturating_sub(1));
        self.name = Text::new(v.name);
        self.task = Text::new(v.task);
        self.when = fit(v.when, WHEN.len());
        self.repeat = fit(v.repeat, REPEAT.len());
        self.every = Text::new(v.every);
        self.time = Text::new(v.time);
        self.day = fit(v.day, DAYS.len());
        if v.kinds.len() == FINDING_KINDS.len() {
            self.kinds = v.kinds;
        }
        self.custom = Text::new(v.custom);
        self.severity = fit(v.severity, SEVERITY.len());
        self.tier = fit(v.tier, TIERS.len());
        if v.tools.len() == TOOL_GROUPS.len() {
            self.tools = v.tools;
        }
        self.commands = Text::new(v.commands);
        self.paths = Text::new(v.paths);
        self.per_run = Text::new(v.per_run);
        self.per_day = Text::new(v.per_day);
        self.between = Text::new(v.between);
        self.notify = fit(v.notify, NOTIFY.len());
        self.enabled = v.enabled;
        self.limits_typed |= v.limits_typed;
        self.touch();
        self.settle(before);
    }

    /// Take what the window changed: the fields where `v` (its
    /// controls) differs from `base` (the values its page was drawn
    /// from). The rest stay as the form holds them, so a page drawn
    /// before the form last changed (a new example, limits a new schedule
    /// brought) can't write back what it showed then. A limit the window
    /// changed is one set by hand.
    pub fn merge(&mut self, base: &Values, v: Values) {
        let mut next = self.values();
        macro_rules! take {
            ($($f:ident),*) => {$(
                if v.$f != base.$f {
                    next.$f = v.$f;
                }
            )*};
        }
        take!(
            name, task, when, repeat, every, time, day, custom, severity, tier, commands, paths,
            per_run, notify, enabled
        );
        let ticks = |next: &mut Vec<bool>, base: &[bool], v: &[bool]| {
            if base.len() == next.len() && v.len() == next.len() {
                for (i, (b, x)) in base.iter().zip(v).enumerate() {
                    if b != x {
                        next[i] = *x;
                    }
                }
            }
        };
        ticks(&mut next.kinds, &base.kinds, &v.kinds);
        ticks(&mut next.tools, &base.tools, &v.tools);
        let mut by_hand = v.limits_typed && !base.limits_typed;
        if v.per_day != base.per_day {
            next.per_day = v.per_day;
            by_hand = true;
        }
        if v.between != base.between {
            next.between = v.between;
            by_hand = true;
        }
        next.limits_typed |= by_hand;
        self.set(next);
    }

    /// Save, as ctrl+s does: the order to write, or the first thing that
    /// stops it, said on the form with its field focused.
    pub fn save(&mut self) -> Action {
        match self.order() {
            Ok(o) => Action::SaveOrder {
                editing: self.editing.clone(),
                order: Box::new(o),
            },
            Err((field, why)) => {
                self.focus_on(field);
                self.error = Some(why);
                Action::None
            }
        }
    }
}

impl Default for OrderForm {
    fn default() -> Self {
        Self::new()
    }
}

/// `0.05`, `6`: short, and it reads back as the same number.
pub fn number(v: f64) -> String {
    let s = format!("{v}");
    s.strip_suffix(".0").map(String::from).unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn typed(f: &mut OrderForm, s: &str) {
        for c in s.chars() {
            f.on_key(key(KeyCode::Char(c)));
        }
    }

    #[test]
    fn a_new_order_filled_in_saves_as_a_valid_file() {
        let mut f = OrderForm::new();
        // start from → name → what to do.
        f.on_key(key(KeyCode::Down));
        typed(&mut f, "Tidy the journal");
        f.on_key(key(KeyCode::Down));
        typed(&mut f, "Vacuum the journal to 1 GB.");
        // It runs: both a schedule and findings.
        f.focus_on(Field::When);
        f.on_key(key(KeyCode::Left));
        assert_eq!(f.when, 2);
        f.focus_on(Field::Repeat);
        f.on_key(key(KeyCode::Right));
        assert_eq!(f.repeat, 1, "every week");
        f.focus_on(Field::Kind(0));
        f.on_key(key(KeyCode::Char(' ')));
        f.focus_on(Field::Tier);
        f.on_key(key(KeyCode::Right));
        f.focus_on(Field::Commands);
        typed(&mut f, "sudo journalctl --vacuum-size=*");
        let ctrl_s = KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL);
        let Action::SaveOrder { editing, order } = f.on_key(ctrl_s) else {
            panic!("didn't save: {:?}", f.error);
        };
        assert_eq!(editing, None);
        assert_eq!(order.trigger.schedule.as_deref(), Some("weekly sun 03:00"));
        assert_eq!(order.trigger.findings, vec!["disk-full:*"]);
        assert_eq!(order.scope.max_tier, Tier::T2);
        assert_eq!(order.scope.tools, vec!["shell"]);
        assert!(!order.enabled, "new orders start off");
        let text = reeve_core::orders::render(&order);
        assert!(
            reeve_core::orders::parse("tidy-the-journal", &text).is_ok(),
            "{text}"
        );
        assert_eq!(slug(&order.name), "tidy-the-journal");
    }

    #[test]
    fn what_stops_a_save_is_named_and_focused() {
        let mut f = OrderForm::new();
        f.name = Text::new("x");
        f.when = 1;
        let ctrl_s = KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL);
        assert_eq!(f.on_key(ctrl_s), Action::None);
        assert_eq!(f.focused(), Field::Task);
        f.task = Text::new("do it");
        f.on_key(ctrl_s);
        assert_eq!(f.focused(), Field::Kind(0));
        assert!(f.error.as_deref().unwrap().contains("tick"));
    }

    #[test]
    fn every_example_edits_back_to_itself() {
        for (id, text) in EXAMPLES {
            let mut o = reeve_core::orders::parse(id, text).unwrap();
            let again = OrderForm::edit(&o).order().unwrap();
            // The form trims the task; a """ block ends with a newline.
            o.task = o.task.trim().to_string();
            assert_eq!(again, o, "{id}");
        }
    }

    #[test]
    fn starting_from_an_example_fills_the_form_and_stays_off() {
        let mut f = OrderForm::new();
        f.on_key(key(KeyCode::Right));
        assert_eq!(f.start, 1);
        assert!(!f.name.s.is_empty() && !f.task.s.is_empty());
        assert!(!f.enabled);
        // Esc with changes asks once more.
        assert_eq!(f.on_key(key(KeyCode::Esc)), Action::None);
        assert_eq!(f.on_key(key(KeyCode::Esc)), Action::Close);
    }

    #[test]
    fn picking_an_example_over_typing_asks_first() {
        let mut f = OrderForm::new();
        f.on_key(key(KeyCode::Down));
        typed(&mut f, "My own order");
        f.on_key(key(KeyCode::Up));
        f.on_key(key(KeyCode::Right));
        assert_eq!(f.name.s, "My own order", "kept");
        assert!(f.note.as_deref().unwrap().contains("again"));
        // Anything else in between, and it asks again.
        f.on_key(key(KeyCode::Down));
        f.on_key(key(KeyCode::Up));
        f.on_key(key(KeyCode::Right));
        assert_eq!(f.name.s, "My own order");
        f.on_key(key(KeyCode::Right));
        assert_eq!(f.start, 1);
        assert_ne!(f.name.s, "My own order");
        // An untouched example switches at once.
        f.on_key(key(KeyCode::Right));
        assert_eq!(f.start, 2);
    }

    #[test]
    fn values_set_by_controls_save_as_typing_them_would() {
        let mut f = OrderForm::new();
        let mut v = f.values();
        v.name = "Tidy the journal".into();
        v.task = "Vacuum the journal to 1 GB.".into();
        v.repeat = 1;
        v.day = 2;
        v.time = "04:30".into();
        v.tools[0] = true;
        v.commands = "journalctl --vacuum-size=1G".into();
        f.set(v.clone());
        assert!(f.dirty);
        assert_eq!(f.values().name, "Tidy the journal");
        assert_eq!(f.saved_schedule().as_deref(), Some("weekly wed 04:30"));
        // The new schedule brought the limits that let it run when due.
        let (per_day, _) = limits_for(Some("weekly wed 04:30"));
        assert_eq!(f.values().per_day, per_day.to_string());
        match f.save() {
            Action::SaveOrder { editing, order } => {
                assert_eq!(editing, None);
                assert_eq!(order.name, "Tidy the journal");
                assert_eq!(order.trigger.schedule.as_deref(), Some("weekly wed 04:30"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_bad_value_is_named_and_out_of_range_choices_are_clamped() {
        let mut f = OrderForm::new();
        let mut v = f.values();
        v.name = "Check".into();
        v.task = "Check things.".into();
        v.time = "25:99".into();
        v.tier = 40;
        f.set(v);
        assert_eq!(f.tier, TIERS.len() - 1);
        assert_eq!(f.save(), Action::None);
        assert!(f.error.as_deref().unwrap().contains("25:99"));
        assert_eq!(f.focused(), Field::Time);
    }

    #[test]
    fn limits_set_by_hand_survive_a_new_schedule() {
        let mut f = OrderForm::new();
        let mut v = f.values();
        v.per_day = "9".into();
        v.limits_typed = true;
        f.set(v.clone());
        v.repeat = 2;
        v.every = "2".into();
        f.set(v);
        assert_eq!(f.values().per_day, "9");
    }

    /// Clear a line field and put `s` in it by pasting.
    fn pasted(f: &mut OrderForm, field: Field, s: &str) {
        f.focus_on(field);
        while !f.text(field).unwrap().s.is_empty() {
            f.on_key(key(KeyCode::Backspace));
        }
        f.paste(s);
    }

    #[test]
    fn a_pasted_limit_is_kept_like_a_typed_one() {
        for field in [Field::PerDay, Field::Between] {
            // Typed and pasted end the same way, whichever limit it is.
            let mut typed_in = OrderForm::new();
            typed_in.focus_on(field);
            while !typed_in.text(field).unwrap().s.is_empty() {
                typed_in.on_key(key(KeyCode::Backspace));
            }
            typed(&mut typed_in, "5");
            let mut pasted_in = OrderForm::new();
            // Only the paste touches the limit: no key went to it.
            pasted_in.text_mut(field).unwrap().s.clear();
            pasted_in.text_mut(field).unwrap().cur = 0;
            pasted_in.focus_on(field);
            pasted_in.paste("5");
            for f in [&mut typed_in, &mut pasted_in] {
                assert!(f.limits_typed, "{field:?}");
                // Repeat one to the right: every week.
                f.focus_on(Field::Repeat);
                f.on_key(key(KeyCode::Right));
                assert_eq!(f.repeat, 1);
                assert_eq!(f.text(field).unwrap().s, "5", "{field:?} kept");
            }
            assert_eq!(typed_in.values(), pasted_in.values(), "{field:?}");
        }
    }

    #[test]
    fn a_pasted_interval_brings_the_limits_it_needs() {
        let mut f = OrderForm::new();
        f.focus_on(Field::Repeat);
        f.on_key(key(KeyCode::Right));
        f.on_key(key(KeyCode::Right));
        assert_eq!(f.saved_schedule().as_deref(), Some("every 6h"));
        pasted(&mut f, Field::Every, "2");
        assert_eq!(f.saved_schedule().as_deref(), Some("every 2h"));
        let (per_day, between) = limits_for(Some("every 2h"));
        assert_eq!(f.per_day.s, per_day.to_string());
        assert_eq!(f.between.s, number(between));
        assert!(!f.limits_typed, "the limits are still Reeve's");
        // The window, setting the same values, ends the same way.
        let mut w = OrderForm::new();
        let mut v = w.values();
        v.repeat = 2;
        w.set(v.clone());
        v = w.values();
        v.every = "2".into();
        w.set(v);
        assert_eq!(w.values(), f.values());
    }

    #[test]
    fn a_paste_takes_only_what_typing_would() {
        let mut f = OrderForm::new();
        pasted(&mut f, Field::PerDay, " 1,2x\n");
        assert_eq!(f.per_day.s, "12");
        pasted(&mut f, Field::Time, "04:30pm");
        assert_eq!(f.time.s, "04:30");
    }

    #[test]
    fn the_window_writes_back_only_what_it_changed() {
        let mut f = OrderForm::new();
        // The page was drawn, then the form moved on under it: a new
        // schedule brought new limits.
        let drawn = f.values();
        let mut v = f.values();
        v.repeat = 3;
        v.every = "10".into();
        f.set(v);
        let (per_day, _) = limits_for(Some("every 10m"));
        assert_eq!(f.per_day.s, per_day.to_string());
        // The page, still showing what it drew, sends a name: only the
        // name changes, and the old limits don't come back.
        let mut stale = drawn.clone();
        stale.name = "Check".into();
        f.merge(&drawn, stale);
        assert_eq!(f.name.s, "Check");
        assert_eq!(f.repeat, 3);
        assert_eq!(f.per_day.s, per_day.to_string());
        assert!(!f.limits_typed);
        // A limit the page changed is one set by hand, flag or not.
        let base = f.values();
        let mut v = base.clone();
        v.per_day = "3".into();
        f.merge(&base, v);
        assert!(f.limits_typed);
        let base = f.values();
        let mut v = base.clone();
        v.repeat = 0;
        f.merge(&base, v);
        assert_eq!(f.per_day.s, "3", "kept over a new schedule");
    }

    #[test]
    fn a_draft_put_aside_says_what_esc_will_do() {
        let mut f = OrderForm::new();
        f.focus_on(Field::Name);
        typed(&mut f, "x");
        f.on_key(key(KeyCode::Esc));
        assert!(f.note.as_deref().unwrap().contains("brings it back"));
        let mut again = f.clone();
        again.closed = true;
        again.confirm_close = false;
        again.on_key(key(KeyCode::Esc));
        assert!(
            again
                .note
                .as_deref()
                .unwrap()
                .contains("throw this draft away")
        );
    }
}
