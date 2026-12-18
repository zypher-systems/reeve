//! Floating panels (`/providers`, the model picker, key entry, adding a
//! connection, help) and the slash-command palette. Pure state and key
//! handling: side effects come back as an [`Action`] for `run.rs` to perform.

use crate::key::{KeyCode, KeyEvent, KeyModifiers};
use reeve_core::config::{ConnectionConfig, connection_template};
use reeve_core::llm::ModelInfo;
use reeve_core::settings::valid_connection_name;

/// A slash command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    /// `/providers`.
    pub name: &'static str,
    /// One line on what it does.
    pub about: &'static str,
}

/// Every slash command, in palette order.
pub const COMMANDS: &[Command] = &[
    Command {
        name: "/providers",
        about: "connections and API keys",
    },
    Command {
        name: "/model",
        about: "choose the model (live prices)",
    },
    Command {
        name: "/orders",
        about: "standing orders: what Reeve may do unattended",
    },
    Command {
        name: "/findings",
        about: "what the observer noticed; drafted fixes",
    },
    Command {
        name: "/observer",
        about: "the reeved service and the drafter's budget",
    },
    Command {
        name: "/spend",
        about: "what it cost: day, week, month, by session and role",
    },
    Command {
        name: "/system",
        about: "vitals over time, disks, what changed",
    },
    Command {
        name: "/report",
        about: "the state of the machine as a page: charts, drift, findings",
    },
    Command {
        name: "/update",
        about: "is a newer Reeve out, and how to get it",
    },
    Command {
        name: "/privacy",
        about: "what the model sees; OpenRouter routing",
    },
    Command {
        name: "/settings",
        about: "spend caps, approvals, notifications, thresholds, appearance, updates",
    },
    Command {
        name: "/appearance",
        about: "/settings on Appearance: theme (previewed as you pick), mouse, animation",
    },
    Command {
        name: "/memory",
        about: "what Reeve knows: facts, runbooks, preferences",
    },
    Command {
        name: "/reflect",
        about: "learn from this session now",
    },
    Command {
        name: "/receipts",
        about: "everything Reeve did; undo and verify",
    },
    Command {
        name: "/new",
        about: "start a fresh session: clear the chat, keep everything else (ctrl+n)",
    },
    Command {
        name: "/yolo",
        about: "toggle auto-approve (the floor still asks)",
    },
    Command {
        name: "/help",
        about: "keys and commands",
    },
    Command {
        name: "/quit",
        about: "leave Reeve",
    },
];

/// Commands matching what's typed, while the composer holds a bare `/word`.
pub fn palette(input: &str, skills: &[(String, String)]) -> Vec<PaletteItem> {
    if !input.starts_with('/') || input.contains(char::is_whitespace) {
        return Vec::new();
    }
    let q = input.to_ascii_lowercase();
    let mut out: Vec<PaletteItem> = COMMANDS
        .iter()
        .filter(|c| c.name.starts_with(&q))
        .map(|c| PaletteItem {
            name: c.name.to_string(),
            about: c.about.to_string(),
            skill: false,
        })
        .collect();
    // A skill named like a command stays reachable from ⌃K and F8.
    out.extend(
        skills
            .iter()
            .filter(|(id, _)| {
                format!("/{id}").starts_with(&q) && !COMMANDS.iter().any(|c| c.name[1..] == **id)
            })
            .map(|(id, about)| PaletteItem {
                name: format!("/{id}"),
                about: about.clone(),
                skill: true,
            }),
    );
    out
}

/// A row of the slash palette: a command, or one of the owner's skills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteItem {
    /// `/name`.
    pub name: String,
    /// What it does.
    pub about: String,
    /// One of the owner's skills (Reeve runs it), not a command.
    pub skill: bool,
}

/// What to send Reeve to run a skill, with anything typed after its name.
pub fn skill_request(id: &str, rest: &str) -> String {
    let rest = rest.trim();
    if rest.is_empty() {
        format!("Use the skill {id}.")
    } else {
        format!("Use the skill {id}: {rest}")
    }
}

/// What an overlay asks `run.rs` to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Nothing to do.
    None,
    /// Close the top panel.
    Close,
    /// Open a panel on top.
    Push(Overlay),
    /// Store a key; with `then_use`, switch to the connection afterwards.
    SaveKey {
        /// Connection.
        connection: String,
        /// The key. Never logged or drawn.
        secret: String,
        /// Switch to it once saved.
        then_use: bool,
    },
    /// Delete a stored key.
    ForgetKey(String),
    /// Ask the provider whether the key works.
    Verify(String),
    /// Switch to a connection.
    Use(String),
    /// Open the model picker for a connection.
    OpenModels(String),
    /// Use this model (and its connection).
    ChooseModel {
        /// Connection.
        connection: String,
        /// Model id.
        model: String,
    },
    /// Undo the action on this receipt.
    Undo(u64),
    /// Answer sudo's password request (`None` refuses).
    Password(Option<(String, bool)>),
    /// Check the whole receipt chain.
    VerifyReceipts,
    /// Put a new or pending memory in effect.
    MemoryAccept(reeve_core::memory::Layer, String),
    /// Retire (or restore) a memory.
    MemoryRetire(reeve_core::memory::Layer, String),
    /// Delete a memory's file.
    MemoryDelete(reeve_core::memory::Layer, String),
    /// Open a memory in `$EDITOR`.
    MemoryEdit(reeve_core::memory::Layer, String),
    /// Re-run the survey.
    Survey,
    /// Ask Reeve to investigate a finding, in the chat.
    Diagnose(String),
    /// Carry out a finding's drafted proposal, in the chat.
    UseProposal(String),
    /// Set a finding's status.
    FindingStatus(String, reeve_core::findings::FindingStatus),
    /// Turn a standing order on or off.
    OrderToggle(String, bool),
    /// Ask reeved to run an order now.
    OrderRun(String),
    /// Open an order's file in `$EDITOR`.
    OrderEdit(String),
    /// Open the order form: a new order, or this one to edit.
    OrderForm(Option<String>),
    /// Save the form's order (a new one when `editing` is `None`).
    SaveOrder {
        /// The id of the order edited.
        editing: Option<String>,
        /// What the form says.
        order: Box<reeve_core::orders::Order>,
    },
    /// Delete an order's file.
    OrderDelete(String),
    /// Show an order's sudoers lines.
    OrderSudoers(String),
    /// Install and start reeved.
    InstallDaemon,
    /// Stop and remove reeved.
    UninstallDaemon,
    /// Save the drafter's settings.
    SaveDrafter(reeve_core::config::DrafterConfig),
    /// Pick the drafter's model.
    DrafterModel(String),
    /// Use this model for the drafter.
    ChooseDrafterModel {
        /// Connection.
        connection: String,
        /// Model id.
        model: String,
    },
    /// Save privacy settings.
    SavePrivacy(reeve_core::config::PrivacyConfig),
    /// Reflect on this session now.
    Reflect,
    /// Open the conversation.
    Chat,
    /// Open a tile.
    Open(crate::view::Tile),
    /// Open a tile and select this item there (finding, order, or memory id).
    OpenSelect(crate::view::Tile, String),
    /// Send this to Reeve, in the chat.
    Ask(String),
    /// Run a slash command.
    Command(&'static str),
    /// Open a skill's file in `$EDITOR`.
    SkillEdit(String),
    /// Delete a skill (with a receipt, so it can be undone).
    SkillDelete(String),
    /// Start a new skill: describe it to Reeve, who writes it for a yes.
    SkillNew,
    /// Open the receipts panel on this receipt.
    ShowReceipt(u64),
    /// Put this on the clipboard (the terminal: "copy the target").
    Copy(String),
    /// Open memory on this note: its layer's tab, the note with this id
    /// there. Ids are unique only within a layer, so the layer says which.
    ShowNote(reeve_core::memory::Layer, String),
    /// Gather health and what changed for this many days.
    SystemReport(u32),
    /// Open the full report page in the browser.
    OpenReport,
    /// Write the statement shown to a CSV file.
    ExportSpend,
    /// Change one setting (see [`crate::settings::validate`]). A raised
    /// spend cap asks first unless `confirmed`.
    SetSetting {
        /// The field's key.
        key: String,
        /// What was typed or picked.
        value: String,
        /// The raise was confirmed.
        confirmed: bool,
    },
    /// Remove a connection; asks first unless `confirmed`.
    RemoveConnection {
        /// Its name.
        name: String,
        /// Confirmed.
        confirmed: bool,
    },
    /// Drop the question `/settings` is asking.
    SettingsCancel,
    /// Save `[ui] theme` (checked by [`crate::ui::validate_theme`]).
    SetTheme(String),
    /// Save `[ui] mouse`.
    SetMouse(bool),
    /// Save `[ui] animate`.
    SetAnimate(bool),
    /// Save a new connection.
    AddConnection {
        /// Name (also the key's file name).
        name: String,
        /// Its settings.
        conn: ConnectionConfig,
    },
}

/// A floating panel.
#[derive(Debug, Clone, PartialEq)]
pub enum Overlay {
    /// `/providers`.
    Providers(Providers),
    /// Masked key entry.
    Key(KeyEntry),
    /// `/model`.
    Models(ModelPicker),
    /// New connection form.
    Add(AddForm),
    /// `/receipts`.
    Receipts(ReceiptsPanel),
    /// sudo's password.
    Password(PasswordEntry),
    /// `/memory`.
    Memory(MemoryPanel),
    /// `/findings`.
    Findings(FindingsPanel),
    /// `/observer`.
    Observer(ObserverPanel),
    /// `/orders`.
    Orders(OrdersPanel),
    /// The spend tab.
    Spend(SpendPanel),
    /// The system tab.
    System(SystemPanel),
    /// ⌃K: search everything.
    Everything(EverythingPanel),
    /// F1: what's waiting on you.
    Needs(NeedsPanel),
    /// The standing order form.
    OrderForm(Box<crate::orderform::OrderForm>),
    /// `/privacy`.
    Privacy(PrivacyPanel),
    /// `/help`.
    Help(HelpPanel),
    /// `/settings`.
    Settings(Box<crate::settings::SettingsPanel>),
}

impl Overlay {
    /// Handle a key.
    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        // The form decides what esc means (it asks before dropping changes).
        if let Self::OrderForm(f) = self {
            return f.on_key(k);
        }
        // So does settings' (esc drops what's typed, or the question).
        if let Self::Settings(p) = self {
            return p.on_key(k);
        }
        // A filter being typed takes every key, esc included (it ends the
        // typing, not the panel).
        if self.typing() {
            return match self {
                Self::Findings(f) => f.on_key(k),
                Self::Receipts(r) => r.on_key(k),
                _ => Action::None,
            };
        }
        if k.code == KeyCode::Esc {
            return Action::Close;
        }
        match self {
            Self::Providers(p) => p.on_key(k),
            Self::Key(e) => e.on_key(k),
            Self::Models(m) => m.on_key(k),
            Self::Add(a) => a.on_key(k),
            Self::Receipts(r) => r.on_key(k),
            Self::Password(p) => p.on_key(k),
            Self::Memory(m) => m.on_key(k),
            Self::Findings(f) => f.on_key(k),
            Self::Observer(o) => o.on_key(k),
            Self::Orders(o) => o.on_key(k),
            Self::Spend(s) => s.on_key(k),
            Self::System(s) => s.on_key(k),
            Self::Everything(e) => e.on_key(k),
            Self::Needs(n) => n.on_key(k),
            Self::OrderForm(f) => f.on_key(k),
            Self::Privacy(p) => p.on_key(k),
            Self::Help(h) => h.on_key(k),
            Self::Settings(p) => p.on_key(k),
        }
    }

    /// A filter is being typed: keys are text, not commands.
    pub fn typing(&self) -> bool {
        match self {
            Self::Findings(f) => f.list.typing,
            Self::Receipts(r) => r.list.typing,
            Self::Settings(p) => p.edit.is_some() || p.confirm.is_some(),
            _ => false,
        }
    }

    /// The arrow keys move this panel's pick (or scroll it), so the wheel
    /// over it may press them. Not where the arrows mean something else:
    /// help scrolls as a whole (see [`Self::scroll_detail`]), the forms
    /// and the observer move between
    /// fields, the key and password entries take text, and health and
    /// what changed don't use them.
    pub fn wheel_moves_pick(&self) -> bool {
        match self {
            Self::Providers(_)
            | Self::Models(_)
            | Self::Receipts(_)
            | Self::Memory(_)
            | Self::Findings(_)
            | Self::Orders(_)
            | Self::Spend(_)
            | Self::Everything(_)
            | Self::Needs(_)
            | Self::Privacy(_)
            | Self::Settings(_) => !self.typing(),
            Self::Key(_)
            | Self::Add(_)
            | Self::Password(_)
            | Self::Observer(_)
            | Self::System(_)
            | Self::OrderForm(_)
            | Self::Help(_) => false,
        }
    }

    /// The tile this panel is, when it's one of the board's screens.
    pub fn tile(&self) -> Option<crate::view::Tile> {
        use crate::view::Tile;
        match self {
            Self::Needs(_) => Some(Tile::Needs),
            Self::System(p) if p.changed => Some(Tile::Changed),
            Self::System(_) => Some(Tile::Health),
            Self::Findings(_) => Some(Tile::Findings),
            Self::Receipts(_) => Some(Tile::Activity),
            Self::Spend(_) => Some(Tile::Spend),
            Self::Orders(_) => Some(Tile::Orders),
            Self::Memory(_) => Some(Tile::Memory),
            _ => None,
        }
    }

    /// Handle pasted text.
    pub fn on_paste(&mut self, s: &str) {
        let line = s.trim();
        match self {
            Self::Everything(e) => {
                e.query.push_str(line);
                e.sel = 0;
            }
            Self::Key(e) => e.secret.push_str(line),
            Self::OrderForm(f) => f.paste(s),
            Self::Password(p) => p.secret.push_str(line),
            Self::Models(m) => {
                m.query.push_str(line);
                m.sel = 0;
            }
            Self::Add(a) => {
                if let Some(f) = a.text_field() {
                    f.push_str(line);
                }
            }
            // A filter being typed (after `s`).
            Self::Findings(f) if f.list.typing => {
                paste_line(&mut f.list.query, s, FILTER_MAX);
                f.sel = settle(&f.shown(), f.sel);
                f.scroll = 0;
            }
            Self::Receipts(r) if r.list.typing => {
                paste_line(&mut r.list.query, s, FILTER_MAX);
                r.sel = settle(&r.shown(), r.sel);
                r.scroll = 0;
            }
            Self::Settings(p) => {
                if let Some(e) = p.edit.as_mut() {
                    paste_line(e, s, crate::settings::VALUE_MAX);
                }
            }
            _ => {}
        }
    }
}

impl Overlay {
    /// Pick row `i` of the panel's list, as a click does: the index the
    /// panel's own selection uses (an item for most lists, a row of
    /// [`NeedsPanel::rows`], a filtered model or hit, and for providers the
    /// "add" row after the last connection). Moving the pick does what the
    /// arrow keys do to it: the detail goes back to its top and a pending
    /// "press D again" is forgotten. `false` if there's no such row.
    pub fn select(&mut self, i: usize) -> bool {
        match self {
            Self::Providers(p) if i <= p.rows.len() => p.sel = i,
            Self::Receipts(r) if r.items.get(i).is_some_and(|x| r.shows(x)) => {
                r.sel = i;
                r.scroll = 0;
            }
            Self::Findings(f) if f.items.get(i).is_some_and(|x| f.shows(x)) => {
                f.sel = i;
                f.scroll = 0;
            }
            Self::Orders(o) if i < o.items.len() => {
                o.sel = i;
                o.confirm_delete = None;
            }
            Self::Memory(m) => {
                let n = if m.on_skills() {
                    m.skills.len()
                } else {
                    m.current().len()
                };
                if i >= n {
                    return false;
                }
                m.sel = i;
                m.confirm_delete = None;
            }
            Self::Spend(s) if i < s.lines().len() => s.sel = i,
            Self::Needs(n) if i < n.rows().len() => {
                n.sel = i;
                n.scroll = 0;
            }
            Self::Models(m) if i < m.filtered().len() => m.sel = i,
            Self::Everything(e) if i < e.matches().len() => e.sel = i,
            Self::Settings(p) if p.edit.is_none() && p.confirm.is_none() => {
                // On Appearance, the picker's rows; else the section's.
                let rows = p.rows().len();
                match p
                    .appearance
                    .as_mut()
                    .filter(|_| p.section == crate::settings::Section::Appearance)
                {
                    Some(a) if i < a.rows() => a.sel = i,
                    None if i < rows => p.row = i,
                    _ => return false,
                }
            }
            _ => return false,
        }
        true
    }

    /// Show tab `i` (memory's layers, then skills), as a click on it does.
    pub fn pick_tab(&mut self, i: usize) -> bool {
        match self {
            Self::Memory(m) if i <= MemoryPanel::SKILLS_TAB => {
                if m.tab != i {
                    m.tab = i;
                    m.sel = 0;
                }
                m.confirm_delete = None;
                true
            }
            _ => false,
        }
    }

    /// Scroll the detail beside the list by `lines`, down or up, for the
    /// wheel. `false` where the detail doesn't scroll.
    pub fn scroll_detail(&mut self, down: bool, lines: usize) -> bool {
        // Help is one long page: the wheel scrolls it as its arrows do,
        // never past the end.
        if let Self::Help(h) = self {
            let max = h.max_top();
            let top = h.top.min(max);
            h.top = if down {
                (top + lines).min(max)
            } else {
                top.saturating_sub(lines)
            };
            return true;
        }
        let scroll = match self {
            Self::Findings(f) => &mut f.scroll,
            Self::Needs(n) => &mut n.scroll,
            Self::Privacy(p) => &mut p.scroll,
            Self::Receipts(r) => &mut r.scroll,
            _ => return false,
        };
        *scroll = if down {
            scroll.saturating_add(lines)
        } else {
            scroll.saturating_sub(lines)
        };
        true
    }
}

/// Paste into a one-line field as its keys would type it: line breaks and
/// tabs become spaces, other control characters are dropped, and it
/// stops at `max` characters.
pub fn paste_line(field: &mut String, s: &str, max: usize) {
    let mut n = field.chars().count();
    for c in s.chars() {
        if n >= max {
            break;
        }
        let c = match c {
            '\n' | '\t' => ' ',
            c if c.is_control() => continue,
            c => c,
        };
        field.push(c);
        n += 1;
    }
}

// ── /providers ──────────────────────────────────────────────────────────────

/// One connection as the panel shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ProviderRow {
    /// Name.
    pub name: String,
    /// `openrouter`, `openai`, `local`.
    pub kind: String,
    /// Base URL.
    pub base_url: String,
    /// Where its key comes from, or `None`.
    pub key: Option<String>,
    /// In use now.
    pub active: bool,
    /// Its model.
    pub model: Option<String>,
    /// Last verify result.
    pub status: Option<Result<String, String>>,
}

/// The `/providers` panel. The row after the last connection is "add".
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Providers {
    /// Connections.
    pub rows: Vec<ProviderRow>,
    /// Selected row.
    pub sel: usize,
}

impl Providers {
    /// The selected connection, unless "add" is selected.
    pub fn selected(&self) -> Option<&ProviderRow> {
        self.rows.get(self.sel)
    }

    /// Keep the selection and verify results across a refresh.
    pub fn refresh(&mut self, rows: Vec<ProviderRow>) {
        let keep = self.selected().map(|r| r.name.clone());
        let old = std::mem::take(&mut self.rows);
        self.rows = rows;
        for r in &mut self.rows {
            if let Some(o) = old.iter().find(|o| o.name == r.name) {
                r.status.clone_from(&o.status);
            }
        }
        if let Some(name) = keep {
            if let Some(i) = self.rows.iter().position(|r| r.name == name) {
                self.sel = i;
            }
        }
        self.sel = self.sel.min(self.rows.len());
    }

    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let last = self.rows.len();
        match k.code {
            KeyCode::Up => self.sel = self.sel.checked_sub(1).unwrap_or(last),
            KeyCode::Down | KeyCode::Tab => {
                self.sel = if self.sel >= last { 0 } else { self.sel + 1 }
            }
            KeyCode::Enter if self.sel == last => {
                return Action::Push(Overlay::Add(AddForm::new()));
            }
            KeyCode::Char('a') => return Action::Push(Overlay::Add(AddForm::new())),
            _ => {}
        }
        let Some(row) = self.selected() else {
            return Action::None;
        };
        let name = row.name.clone();
        let needs_key = row.key.is_none();
        match k.code {
            KeyCode::Enter if needs_key => Action::Push(Overlay::Key(KeyEntry::new(&name, true))),
            KeyCode::Enter => Action::Use(name),
            KeyCode::Char('s' | 'k') => Action::Push(Overlay::Key(KeyEntry::new(&name, false))),
            KeyCode::Char('m') => Action::OpenModels(name),
            KeyCode::Char('v') if !needs_key => Action::Verify(name),
            KeyCode::Char('x') if !needs_key => Action::ForgetKey(name),
            _ => Action::None,
        }
    }

    /// Record a verify result.
    pub fn set_status(&mut self, connection: &str, status: Result<String, String>) {
        if let Some(r) = self.rows.iter_mut().find(|r| r.name == connection) {
            r.status = Some(status);
        }
    }
}

// ── filtering a list ────────────────────────────────────────────────────────

/// The longest filter, in characters, typed or pasted.
const FILTER_MAX: usize = 80;

/// A list's filter: one of a few kinds, and words typed after `s`. The
/// window has the same filters as buttons and a search box.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListFilter {
    /// Which kind is shown, an index into the panel's `FILTERS`.
    pub kind: usize,
    /// Words that must all appear (any case).
    pub query: String,
    /// The words are being typed.
    pub typing: bool,
}

impl ListFilter {
    /// Every word of the query is in `hay`.
    pub fn matches(&self, hay: &str) -> bool {
        let hay = hay.to_lowercase();
        self.query
            .split_whitespace()
            .all(|w| hay.contains(&w.to_lowercase()))
    }

    /// A key while typing: `true` if it changed what's shown.
    fn type_key(&mut self, k: KeyEvent) -> bool {
        match k.code {
            KeyCode::Esc => {
                self.typing = false;
                self.query.clear();
                true
            }
            KeyCode::Enter | KeyCode::Up | KeyCode::Down => {
                self.typing = false;
                false
            }
            KeyCode::Backspace => self.query.pop().is_some(),
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                if self.query.chars().count() < FILTER_MAX {
                    self.query.push(c);
                }
                true
            }
            _ => false,
        }
    }
}

/// Move `sel` (an index into the whole list) by `by` rows among `shown`,
/// the indices the filter lets through.
fn step_in(shown: &[usize], sel: usize, by: isize) -> usize {
    let Some(last) = shown.len().checked_sub(1) else {
        return sel;
    };
    let at = shown
        .iter()
        .position(|&i| i == sel)
        .map_or(0, |p| p.saturating_add_signed(by).min(last));
    shown[at]
}

/// Keep `sel` on a row the filter shows: the first one if it's hidden.
fn settle(shown: &[usize], sel: usize) -> usize {
    if shown.contains(&sel) {
        sel
    } else {
        shown.first().copied().unwrap_or(0)
    }
}

// ── /receipts ───────────────────────────────────────────────────────────────

/// Everything Reeve did (F4): the receipts, newest first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReceiptsPanel {
    /// Receipts, newest first.
    pub items: Vec<reeve_core::receipts::Receipt>,
    /// Receipts that have been undone (by seq).
    pub undone: std::collections::HashSet<u64>,
    /// Selected row.
    pub sel: usize,
    /// The last verify or undo result.
    pub note: Option<Result<String, String>>,
    /// What's shown: [`RECEIPT_FILTERS`] and words.
    pub list: ListFilter,
    /// The target last copied, shown in full under the receipt so it can
    /// be selected by hand where the terminal blocks OSC 52.
    pub copied: Option<String>,
    /// Detail scroll (the wheel over the detail pane), back to the top
    /// whenever the pick moves.
    pub scroll: usize,
}

/// What the terminal says under a receipt whose target it copied. Some
/// terminals block OSC 52 (the clipboard escape), so the text is there to
/// select as well.
pub const COPIED_NOTE: &str = "copied the target; if it didn't reach the clipboard (some terminals block OSC 52), select it here:";

/// The activity screen's filters, as both front ends name them.
pub const RECEIPT_FILTERS: &[&str] = &["all", "changes", "undoable", "failed"];

impl ReceiptsPanel {
    /// The panel over `items` (newest first).
    pub fn new(items: Vec<reeve_core::receipts::Receipt>) -> Self {
        let mut p = Self::default();
        p.load(items);
        p
    }

    /// Show `items`, and work out which of them have been undone.
    pub fn load(&mut self, items: Vec<reeve_core::receipts::Receipt>) {
        self.undone = reeve_core::receipts::undone(&items);
        self.items = items;
        // An undo can hide its receipt under "undoable": move to one shown.
        self.sel = settle(
            &self.shown(),
            self.sel.min(self.items.len().saturating_sub(1)),
        );
    }

    /// The selected receipt, if the filter shows it.
    pub fn selected(&self) -> Option<&reeve_core::receipts::Receipt> {
        self.items.get(self.sel).filter(|r| self.shows(r))
    }

    /// Reeve can undo it, and hasn't.
    pub fn undoable(&self, r: &reeve_core::receipts::Receipt) -> bool {
        r.undo.is_some() && !self.undone.contains(&r.seq)
    }

    /// The filter lets `r` through.
    pub fn shows(&self, r: &reeve_core::receipts::Receipt) -> bool {
        use reeve_core::receipts::Status;
        let kind = match RECEIPT_FILTERS.get(self.list.kind).copied() {
            Some("changes") => r.tier != reeve_core::policy::Tier::T0,
            Some("undoable") => self.undoable(r),
            Some("failed") => r.outcome.status != Status::Ok,
            _ => true,
        };
        kind && self.list.matches(&format!(
            "{} {} {} {}",
            r.seq,
            r.tool,
            r.target(),
            r.outcome.summary
        ))
    }

    /// Indices of the receipts the filter shows.
    pub fn shown(&self) -> Vec<usize> {
        (0..self.items.len())
            .filter(|&i| self.shows(&self.items[i]))
            .collect()
    }

    /// Show everything again (to land on one receipt by number).
    pub fn show_all(&mut self) {
        self.list = ListFilter::default();
    }

    /// Show filter `kind` (an index into [`RECEIPT_FILTERS`]), with the
    /// pick moved to a receipt it shows.
    pub fn show_kind(&mut self, kind: usize) {
        if kind < RECEIPT_FILTERS.len() {
            self.list.kind = kind;
            self.sel = settle(&self.shown(), self.sel);
        }
    }

    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let before = self.sel;
        let act = self.key(k);
        if self.sel != before {
            self.scroll = 0;
        }
        act
    }

    fn key(&mut self, k: KeyEvent) -> Action {
        if self.list.typing {
            if self.list.type_key(k) {
                self.sel = settle(&self.shown(), self.sel);
            }
            return Action::None;
        }
        let shown = self.shown();
        match k.code {
            KeyCode::Up => self.sel = step_in(&shown, self.sel, -1),
            KeyCode::Down => self.sel = step_in(&shown, self.sel, 1),
            KeyCode::PageUp => self.sel = step_in(&shown, self.sel, -10),
            KeyCode::PageDown => self.sel = step_in(&shown, self.sel, 10),
            KeyCode::Home => self.sel = step_in(&shown, self.sel, isize::MIN / 2),
            KeyCode::End => self.sel = step_in(&shown, self.sel, isize::MAX / 2),
            KeyCode::Char('f') => {
                self.list.kind = (self.list.kind + 1) % RECEIPT_FILTERS.len();
                self.sel = settle(&self.shown(), self.sel);
            }
            KeyCode::Char('s') => self.list.typing = true,
            KeyCode::Char('u') => {
                if let Some(r) = self.selected() {
                    if r.undo.is_some() && !self.undone.contains(&r.seq) {
                        return Action::Undo(r.seq);
                    }
                    self.note = Some(Err(if self.undone.contains(&r.seq) {
                        format!("#{} was already undone", r.seq)
                    } else {
                        format!("#{} has nothing to undo", r.seq)
                    }));
                }
            }
            KeyCode::Char('v') => return Action::VerifyReceipts,
            KeyCode::Char('c') => {
                if let Some(target) = self.selected().map(reeve_core::receipts::Receipt::target) {
                    if target.is_empty() {
                        self.note = Some(Err(format!(
                            "#{} has no target to copy",
                            self.items[self.sel].seq
                        )));
                        return Action::None;
                    }
                    self.copied = Some(target.clone());
                    return Action::Copy(target);
                }
            }
            _ => {}
        }
        Action::None
    }
}

// ── /findings ───────────────────────────────────────────────────────────────

/// The findings inbox.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FindingsPanel {
    /// Findings, live first.
    pub items: Vec<reeve_core::findings::Finding>,
    /// Selected row.
    pub sel: usize,
    /// Detail scroll.
    pub scroll: usize,
    /// What's shown: [`FINDING_FILTERS`] and words.
    pub list: ListFilter,
}

/// The findings screen's filters, as both front ends name them. `all` is
/// first: the terminal opens on everything, live ones first.
pub const FINDING_FILTERS: &[&str] = &["all", "live", "acknowledged", "dismissed", "resolved"];

impl FindingsPanel {
    /// The selected finding, if the filter shows it.
    pub fn selected(&self) -> Option<&reeve_core::findings::Finding> {
        self.items.get(self.sel).filter(|f| self.shows(f))
    }

    /// The filter lets `f` through.
    pub fn shows(&self, f: &reeve_core::findings::Finding) -> bool {
        use reeve_core::findings::FindingStatus as S;
        let kind = match FINDING_FILTERS.get(self.list.kind).copied() {
            Some("live") => f.is_live(),
            Some("acknowledged") => f.status == S::Acknowledged,
            Some("dismissed") => f.status == S::Dismissed,
            Some("resolved") => f.status == S::Resolved,
            _ => true,
        };
        kind && self.list.matches(&format!("{} {}", f.title, f.detail))
    }

    /// Indices of the findings the filter shows.
    pub fn shown(&self) -> Vec<usize> {
        (0..self.items.len())
            .filter(|&i| self.shows(&self.items[i]))
            .collect()
    }

    /// Show everything again (to land on one finding by id).
    pub fn show_all(&mut self) {
        self.list = ListFilter::default();
    }

    /// Show filter `kind` (an index into [`FINDING_FILTERS`]), with the
    /// pick moved to a finding it shows.
    pub fn show_kind(&mut self, kind: usize) {
        if kind < FINDING_FILTERS.len() {
            self.list.kind = kind;
            self.sel = settle(&self.shown(), self.sel);
        }
    }

    /// New list, same selection.
    pub fn refresh(&mut self, items: Vec<reeve_core::findings::Finding>) {
        let keep = self.selected().map(|f| f.id.clone());
        self.items = items;
        if let Some(id) = keep {
            if let Some(i) = self.items.iter().position(|f| f.id == id) {
                self.sel = i;
            }
        }
        self.sel = self.sel.min(self.items.len().saturating_sub(1));
        // Dismissing under "live" hides the finding: move to one shown.
        self.sel = settle(&self.shown(), self.sel);
    }

    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        use reeve_core::findings::FindingStatus as S;
        if self.list.typing {
            if self.list.type_key(k) {
                self.sel = settle(&self.shown(), self.sel);
                self.scroll = 0;
            }
            return Action::None;
        }
        // Up and down follow the screen's order: live ones, then the rest.
        let mut shown = self.shown();
        shown.sort_by_key(|&i| !self.items[i].is_live());
        match k.code {
            KeyCode::Up => {
                self.sel = step_in(&shown, self.sel, -1);
                self.scroll = 0;
            }
            KeyCode::Down => {
                self.sel = step_in(&shown, self.sel, 1);
                self.scroll = 0;
            }
            KeyCode::PageDown => self.scroll += 5,
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(5),
            KeyCode::Char('f') => {
                self.list.kind = (self.list.kind + 1) % FINDING_FILTERS.len();
                self.sel = settle(&self.shown(), self.sel);
                self.scroll = 0;
                return Action::None;
            }
            KeyCode::Char('s') => {
                self.list.typing = true;
                return Action::None;
            }
            _ => {}
        }
        let Some(f) = self.selected() else {
            return Action::None;
        };
        let id = f.id.clone();
        match k.code {
            KeyCode::Char('d') | KeyCode::Enter => Action::Diagnose(id),
            KeyCode::Char('p') if f.proposal.is_some() => Action::UseProposal(id),
            KeyCode::Char('a') => Action::FindingStatus(id, S::Acknowledged),
            KeyCode::Char('x') => Action::FindingStatus(id, S::Dismissed),
            KeyCode::Char('o') => Action::FindingStatus(id, S::Open),
            _ => Action::None,
        }
    }
}

// ── /orders ─────────────────────────────────────────────────────────────────

/// The standing orders panel.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OrdersPanel {
    /// Orders that parse.
    pub items: Vec<reeve_core::orders::Order>,
    /// Files that don't: (id, why).
    pub bad: Vec<(String, String)>,
    /// Run history.
    pub states: std::collections::BTreeMap<String, reeve_core::orders::OrderState>,
    /// Selected row.
    pub sel: usize,
    /// Last action's result.
    pub note: Option<Result<String, String>>,
    /// Extra lines to show (sudoers rules).
    pub extra: Vec<String>,
    /// Delete asked once.
    pub confirm_delete: Option<String>,
    /// The receipt of the last change made here, for `u`.
    pub last: Option<u64>,
}

impl OrdersPanel {
    /// Load from disk.
    pub fn load(orders: &reeve_core::orders::Orders) -> Self {
        let mut p = Self::default();
        p.reload(orders);
        p
    }

    /// Re-read, keeping the selection.
    pub fn reload(&mut self, orders: &reeve_core::orders::Orders) {
        let keep = self.selected().map(|o| o.id.clone());
        let (items, bad) = orders.load();
        self.items = items;
        self.bad = bad;
        self.states = orders.states();
        if let Some(id) = keep {
            if let Some(i) = self.items.iter().position(|o| o.id == id) {
                self.sel = i;
            }
        }
        self.sel = self.sel.min(self.items.len().saturating_sub(1));
    }

    /// The selected order.
    pub fn selected(&self) -> Option<&reeve_core::orders::Order> {
        self.items.get(self.sel)
    }

    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let n = self.items.len();
        if !matches!(k.code, KeyCode::Char('D')) {
            self.confirm_delete = None;
        }
        match k.code {
            KeyCode::Up => self.sel = self.sel.saturating_sub(1),
            KeyCode::Down => self.sel = (self.sel + 1).min(n.saturating_sub(1)),
            KeyCode::Char('n') => return Action::OrderForm(None),
            KeyCode::Char('u') => {
                return match self.last {
                    Some(seq) => {
                        self.note = Some(Ok(format!("undoing #{seq}…")));
                        Action::Undo(seq)
                    }
                    None => {
                        self.note = Some(Err(
                            "nothing to undo here; F4 activity has every change".into()
                        ));
                        Action::None
                    }
                };
            }
            _ => {}
        }
        if !matches!(k.code, KeyCode::Char('s')) {
            self.extra.clear();
        }
        let Some(o) = self.selected() else {
            return Action::None;
        };
        let id = o.id.clone();
        match k.code {
            KeyCode::Char(' ') => Action::OrderToggle(id, !o.enabled),
            KeyCode::Char('r') => Action::OrderRun(id),
            KeyCode::Char('e') | KeyCode::Enter => Action::OrderForm(Some(id)),
            KeyCode::Char('E') => Action::OrderEdit(id),
            KeyCode::Char('s') => Action::OrderSudoers(id),
            KeyCode::Char('D') => {
                if self.confirm_delete.as_deref() == Some(id.as_str()) {
                    self.confirm_delete = None;
                    Action::OrderDelete(id)
                } else {
                    self.note = Some(Err(format!(
                        "press D again to delete {id} (u puts it back; space only turns it off)"
                    )));
                    self.confirm_delete = Some(id);
                    Action::None
                }
            }
            _ => Action::None,
        }
    }
}

// ── /observer ───────────────────────────────────────────────────────────────

/// Drafter fields, in order.
pub const DRAFTER_FIELDS: &[&str] = &[
    "drafter",
    "connection",
    "model",
    "daily budget",
    "per draft",
    "drafts/day",
    "severity",
];

/// The observer panel: service state and the drafter's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct ObserverPanel {
    /// `active`, `inactive`, `not installed`…
    pub service: String,
    /// The last heartbeat, if any.
    pub status: Option<reeve_core::findings::ObserverStatus>,
    /// Drafter settings being edited.
    pub drafter: reeve_core::config::DrafterConfig,
    /// Connections to choose from.
    pub connections: Vec<String>,
    /// The main model (the drafter's default).
    pub main_model: String,
    /// Selected field.
    pub field: usize,
    /// Last result.
    pub note: Option<Result<String, String>>,
}

impl ObserverPanel {
    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let d = &mut self.drafter;
        let step = |v: &mut f64, by: f64, up: bool| {
            *v = if up { *v + by } else { (*v - by).max(0.0) };
            *v = (*v * 100.0).round() / 100.0;
        };
        let changed = match k.code {
            KeyCode::Up => {
                self.field = self.field.saturating_sub(1);
                false
            }
            KeyCode::Down | KeyCode::Tab => {
                self.field = (self.field + 1).min(DRAFTER_FIELDS.len() - 1);
                false
            }
            KeyCode::Char('i') => return Action::InstallDaemon,
            KeyCode::Char('u') => return Action::UninstallDaemon,
            KeyCode::Enter | KeyCode::Char(' ') if self.field == 0 => {
                d.enabled = !d.enabled;
                true
            }
            KeyCode::Enter | KeyCode::Char('m') if self.field == 2 => {
                let conn = d.connection.clone().unwrap_or_default();
                return Action::DrafterModel(conn);
            }
            KeyCode::Left | KeyCode::Right => {
                let up = k.code == KeyCode::Right;
                match self.field {
                    0 => d.enabled = !d.enabled,
                    1 if !self.connections.is_empty() => {
                        let cur = d
                            .connection
                            .as_ref()
                            .and_then(|c| self.connections.iter().position(|x| x == c));
                        let n = self.connections.len();
                        let next = match (cur, up) {
                            (None, true) => 0,
                            (None, false) => n - 1,
                            (Some(i), true) => (i + 1) % n,
                            (Some(i), false) => (i + n - 1) % n,
                        };
                        d.connection = Some(self.connections[next].clone());
                        d.model = None;
                    }
                    3 => step(&mut d.daily_usd, 0.05, up),
                    4 => step(&mut d.per_draft_usd, 0.01, up),
                    5 => {
                        d.max_drafts_per_day = if up {
                            d.max_drafts_per_day + 1
                        } else {
                            d.max_drafts_per_day.saturating_sub(1)
                        }
                    }
                    6 => {
                        let order = ["info", "warning", "critical"];
                        let i = order.iter().position(|x| *x == d.min_severity).unwrap_or(1);
                        d.min_severity = order[if up {
                            (i + 1).min(2)
                        } else {
                            i.saturating_sub(1)
                        }]
                        .into();
                    }
                    _ => return Action::None,
                }
                true
            }
            _ => false,
        };
        if changed {
            Action::SaveDrafter(self.drafter.clone())
        } else {
            Action::None
        }
    }
}

// ── /memory ─────────────────────────────────────────────────────────────────

/// The memory browser: one tab per layer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MemoryPanel {
    /// Index into [`reeve_core::memory::Layer::ALL`].
    pub tab: usize,
    /// Notes of every layer, by tab.
    pub notes: Vec<Vec<reeve_core::memory::Note>>,
    /// Selected row in the current tab.
    pub sel: usize,
    /// Last action's result.
    pub note: Option<Result<String, String>>,
    /// Delete asked once; asking again deletes.
    pub confirm_delete: Option<String>,
    /// The owner's skills: the tab after the layers.
    pub skills: Vec<reeve_core::skills::Skill>,
    /// Skill files that don't parse, and why.
    pub skill_errors: Vec<(String, String)>,
}

impl MemoryPanel {
    /// The skills tab: after the four layers.
    pub const SKILLS_TAB: usize = reeve_core::memory::Layer::ALL.len();

    /// Load every layer, and the skills.
    pub fn load(mem: &reeve_core::memory::Memory, skills: &reeve_core::skills::Skills) -> Self {
        let mut p = Self::default();
        p.reload(mem, skills);
        p
    }

    /// On the skills tab.
    pub fn on_skills(&self) -> bool {
        self.tab == Self::SKILLS_TAB
    }

    /// The selected skill, on the skills tab.
    pub fn selected_skill(&self) -> Option<&reeve_core::skills::Skill> {
        self.on_skills()
            .then(|| self.skills.get(self.sel))
            .flatten()
    }

    /// Show this skill, on the skills tab.
    pub fn select_skill(&mut self, id: &str) {
        self.tab = Self::SKILLS_TAB;
        self.sel = self.skills.iter().position(|s| s.id == id).unwrap_or(0);
    }

    /// Show the note with this id, on its layer's tab.
    pub fn select(&mut self, id: &str) {
        for (tab, notes) in self.notes.iter().enumerate() {
            if let Some(i) = notes.iter().position(|n| n.id == id) {
                self.tab = tab;
                self.sel = i;
                return;
            }
        }
    }

    /// Show the note `id` of `layer`, on that layer's tab. Another layer's
    /// note with the same id is never picked. Leaves the selection alone
    /// and says `false` when there's no such note.
    pub fn select_note(&mut self, layer: reeve_core::memory::Layer, id: &str) -> bool {
        let Some(tab) = reeve_core::memory::Layer::ALL
            .iter()
            .position(|l| *l == layer)
        else {
            return false;
        };
        let Some(i) = self
            .notes
            .get(tab)
            .and_then(|notes| notes.iter().position(|n| n.layer == layer && n.id == id))
        else {
            return false;
        };
        self.tab = tab;
        self.sel = i;
        true
    }

    /// Reload every layer and the skills, keeping the selection.
    pub fn reload(
        &mut self,
        mem: &reeve_core::memory::Memory,
        skills: &reeve_core::skills::Skills,
    ) {
        let keep = self.selected().map(|n| n.id.clone());
        let keep_skill = self.selected_skill().map(|s| s.id.clone());
        self.notes = reeve_core::memory::Layer::ALL
            .iter()
            .map(|l| mem.list(*l))
            .collect();
        (self.skills, self.skill_errors) = skills.load();
        if self.on_skills() {
            if let Some(i) = keep_skill.and_then(|id| self.skills.iter().position(|s| s.id == id)) {
                self.sel = i;
            }
            self.sel = self.sel.min(self.skills.len().saturating_sub(1));
            return;
        }
        if let Some(id) = keep {
            if let Some(i) = self.current().iter().position(|n| n.id == id) {
                self.sel = i;
            }
        }
        self.sel = self.sel.min(self.current().len().saturating_sub(1));
    }

    /// Notes on the current tab.
    pub fn current(&self) -> &[reeve_core::memory::Note] {
        self.notes.get(self.tab).map_or(&[], Vec::as_slice)
    }

    /// The selected note.
    pub fn selected(&self) -> Option<&reeve_core::memory::Note> {
        self.current().get(self.sel)
    }

    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let n = if self.on_skills() {
            self.skills.len()
        } else {
            self.current().len()
        };
        // The four layers, then skills.
        let tabs = Self::SKILLS_TAB + 1;
        if !matches!(k.code, KeyCode::Char('D')) {
            self.confirm_delete = None;
        }
        if self.on_skills() {
            match k.code {
                KeyCode::Char('n') => return Action::SkillNew,
                KeyCode::Char('s' | 'r' | 'a' | 'x') => return Action::None,
                _ => {}
            }
            if let Some(id) = self.selected_skill().map(|s| s.id.clone()) {
                match k.code {
                    KeyCode::Enter => return Action::Ask(skill_request(&id, "")),
                    KeyCode::Char('e') => return Action::SkillEdit(id),
                    KeyCode::Char('D') => {
                        if self.confirm_delete.as_deref() == Some(id.as_str()) {
                            self.confirm_delete = None;
                            return Action::SkillDelete(id);
                        }
                        self.note = Some(Err(format!(
                            "press D again to delete the skill {id} (F4 activity can undo it)"
                        )));
                        self.confirm_delete = Some(id);
                        return Action::None;
                    }
                    _ => {}
                }
            }
        }
        match k.code {
            KeyCode::Left => {
                self.tab = (self.tab + tabs - 1) % tabs;
                self.sel = 0;
            }
            KeyCode::Right => {
                self.tab = (self.tab + 1) % tabs;
                self.sel = 0;
            }
            KeyCode::Up => self.sel = self.sel.saturating_sub(1),
            KeyCode::Down => self.sel = (self.sel + 1).min(n.saturating_sub(1)),
            KeyCode::Char('s') => return Action::Survey,
            KeyCode::Char('r') => return Action::Reflect,
            _ => {}
        }
        let Some(note) = self.selected() else {
            return Action::None;
        };
        let (layer, id) = (note.layer, note.id.clone());
        match k.code {
            KeyCode::Char('a') | KeyCode::Enter => Action::MemoryAccept(layer, id),
            KeyCode::Char('x') => Action::MemoryRetire(layer, id),
            KeyCode::Char('e') => Action::MemoryEdit(layer, id),
            KeyCode::Char('D') => {
                if self.confirm_delete.as_deref() == Some(id.as_str()) {
                    self.confirm_delete = None;
                    Action::MemoryDelete(layer, id)
                } else {
                    self.note = Some(Err(format!(
                        "press D again to delete {id} for good (x retires it instead)"
                    )));
                    self.confirm_delete = Some(id);
                    Action::None
                }
            }
            _ => Action::None,
        }
    }
}

// ── sudo password ───────────────────────────────────────────────────────────

/// sudo's password, masked. Never drawn, logged, or sent to the model.
#[derive(Clone, PartialEq)]
pub struct PasswordEntry {
    /// What sudo said (`[sudo] password for …:`).
    pub prompt: String,
    /// The root action it's for.
    pub action: String,
    /// Typed so far.
    pub secret: String,
    /// Keep it in memory for a few minutes.
    pub remember: bool,
    /// How many minutes Reeve would keep it (0: it never does).
    pub minutes: u64,
}

impl std::fmt::Debug for PasswordEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PasswordEntry")
            .field("prompt", &self.prompt)
            .field(
                "secret",
                &format_args!("<{} chars>", self.secret.chars().count()),
            )
            .finish()
    }
}

impl PasswordEntry {
    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Enter => {
                Action::Password(Some((std::mem::take(&mut self.secret), self.remember)))
            }
            KeyCode::Tab => {
                if self.minutes > 0 {
                    self.remember = !self.remember;
                }
                Action::None
            }
            KeyCode::Char('u') if ctrl => {
                self.secret.clear();
                Action::None
            }
            KeyCode::Backspace => {
                self.secret.pop();
                Action::None
            }
            KeyCode::Char(c) if !ctrl => {
                self.secret.push(c);
                Action::None
            }
            _ => Action::None,
        }
    }
}

// ── key entry ───────────────────────────────────────────────────────────────

/// Masked key entry. The secret is never drawn; only its length is.
#[derive(Clone, PartialEq)]
pub struct KeyEntry {
    /// Connection.
    pub connection: String,
    /// Typed so far.
    pub secret: String,
    /// Switch to the connection once saved.
    pub then_use: bool,
}

impl std::fmt::Debug for KeyEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyEntry")
            .field("connection", &self.connection)
            .field(
                "secret",
                &format_args!("<{} chars>", self.secret.chars().count()),
            )
            .finish()
    }
}

impl KeyEntry {
    /// Empty entry for `connection`.
    pub fn new(connection: &str, then_use: bool) -> Self {
        Self {
            connection: connection.into(),
            secret: String::new(),
            then_use,
        }
    }

    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Enter if !self.secret.trim().is_empty() => Action::SaveKey {
                connection: self.connection.clone(),
                secret: std::mem::take(&mut self.secret),
                then_use: self.then_use,
            },
            KeyCode::Char('u') if ctrl => {
                self.secret.clear();
                Action::None
            }
            KeyCode::Backspace => {
                self.secret.pop();
                Action::None
            }
            KeyCode::Char(c) if !ctrl => {
                self.secret.push(c);
                Action::None
            }
            _ => Action::None,
        }
    }
}

// ── model picker ────────────────────────────────────────────────────────────

/// `/model`: a searchable list with live prices.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelPicker {
    /// Connection whose models these are.
    pub connection: String,
    /// All models.
    pub models: Vec<ModelInfo>,
    /// Search text; every word must match.
    pub query: String,
    /// Selected index into the filtered list.
    pub sel: usize,
    /// Still fetching.
    pub loading: bool,
    /// The fetch failed.
    pub error: Option<String>,
    /// The model in use on this connection.
    pub current: Option<String>,
    /// Choosing for the drafter, not the main agent.
    pub for_drafter: bool,
    /// Also list models Reeve can't drive (no tools, images, embeddings…).
    pub show_all: bool,
}

impl ModelPicker {
    /// A picker waiting for its list.
    pub fn loading(
        connection: &str,
        current: Option<String>,
        cached: Option<Vec<ModelInfo>>,
    ) -> Self {
        let mut p = Self {
            connection: connection.into(),
            loading: true,
            current,
            ..Self::default()
        };
        if let Some(models) = cached {
            p.set_models(models);
            p.loading = true;
        }
        p
    }

    /// The list arrived; select the current model.
    pub fn set_models(&mut self, mut models: Vec<ModelInfo>) {
        models.sort_by(|a, b| a.id.cmp(&b.id));
        self.models = models;
        self.loading = false;
        self.error = None;
        if self.query.is_empty() {
            if let Some(cur) = self.current.clone() {
                if let Some(i) = self.filtered().iter().position(|m| m.id == cur) {
                    self.sel = i;
                }
            }
        }
    }

    /// Models hidden because Reeve can't drive them.
    pub fn hidden(&self) -> usize {
        if self.show_all {
            return 0;
        }
        self.models.iter().filter(|m| !self.shown(m)).count()
    }

    /// Usable, the one in use, or everything with `show_all`.
    pub fn shown(&self, m: &ModelInfo) -> bool {
        self.show_all || m.unusable().is_none() || self.current.as_deref() == Some(m.id.as_str())
    }

    /// Models matching the query.
    pub fn filtered(&self) -> Vec<&ModelInfo> {
        let words: Vec<String> = self
            .query
            .split_whitespace()
            .map(str::to_ascii_lowercase)
            .collect();
        self.models
            .iter()
            .filter(|m| self.shown(m))
            .filter(|m| {
                let hay = format!(
                    "{} {}",
                    m.id.to_ascii_lowercase(),
                    m.name.as_deref().unwrap_or("").to_ascii_lowercase()
                );
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect()
    }

    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let n = self.filtered().len();
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Up => self.sel = self.sel.saturating_sub(1),
            KeyCode::Down => self.sel = (self.sel + 1).min(n.saturating_sub(1)),
            KeyCode::PageUp => self.sel = self.sel.saturating_sub(10),
            KeyCode::PageDown => self.sel = (self.sel + 10).min(n.saturating_sub(1)),
            KeyCode::Home => self.sel = 0,
            KeyCode::End => self.sel = n.saturating_sub(1),
            KeyCode::Tab => {
                self.show_all = !self.show_all;
                self.sel = 0;
            }
            KeyCode::Enter => {
                let chosen = self
                    .filtered()
                    .get(self.sel)
                    .map(|m| m.id.clone())
                    // A server with no model list: take the typed id as is.
                    .or_else(|| {
                        let q = self.query.trim();
                        (!q.is_empty() && !q.contains(char::is_whitespace)).then(|| q.to_string())
                    });
                if let Some(model) = chosen {
                    if self.for_drafter {
                        return Action::ChooseDrafterModel {
                            connection: self.connection.clone(),
                            model,
                        };
                    }
                    return Action::ChooseModel {
                        connection: self.connection.clone(),
                        model,
                    };
                }
            }
            KeyCode::Backspace => {
                self.query.pop();
                self.sel = 0;
            }
            KeyCode::Char('u') if ctrl => {
                self.query.clear();
                self.sel = 0;
            }
            KeyCode::Char(c) if !ctrl => {
                self.query.push(c);
                self.sel = 0;
            }
            _ => {}
        }
        Action::None
    }
}

// ── add a connection ────────────────────────────────────────────────────────

/// Kinds offered in the form, with a label each.
pub const KINDS: &[(&str, &str)] = &[
    ("openai", "OpenAI-compatible"),
    ("openrouter", "OpenRouter"),
    ("anthropic", "Anthropic"),
    ("local", "local server (no key, $0)"),
];

/// Form fields, in order.
pub const FIELDS: &[&str] = &["name", "kind", "base url", "model"];

/// New connection form.
#[derive(Debug, Clone, PartialEq)]
pub struct AddForm {
    /// Name.
    pub name: String,
    /// Index into [`KINDS`].
    pub kind: usize,
    /// Base URL.
    pub base_url: String,
    /// Default model (optional).
    pub model: String,
    /// Focused field, index into [`FIELDS`].
    pub focus: usize,
    /// Why the last save was refused.
    pub error: Option<String>,
}

impl AddForm {
    /// Blank form (OpenAI-compatible, OpenAI's URL).
    pub fn new() -> Self {
        Self {
            name: String::new(),
            kind: 0,
            base_url: template_url(KINDS[0].0),
            model: String::new(),
            focus: 0,
            error: None,
        }
    }

    pub fn text_field(&mut self) -> Option<&mut String> {
        match self.focus {
            0 => Some(&mut self.name),
            2 => Some(&mut self.base_url),
            3 => Some(&mut self.model),
            _ => None,
        }
    }

    pub fn cycle_kind(&mut self, step: isize) {
        let old = template_url(KINDS[self.kind].0);
        let n = KINDS.len() as isize;
        self.kind = ((self.kind as isize + step).rem_euclid(n)) as usize;
        // Follow the template until the URL has been edited.
        if self.base_url == old || self.base_url.is_empty() {
            self.base_url = template_url(KINDS[self.kind].0);
        }
    }

    pub fn submit(&mut self) -> Action {
        let name = self.name.trim().to_string();
        if !valid_connection_name(&name) {
            self.error = Some("name: letters, digits, - and _ only".into());
            self.focus = 0;
            return Action::None;
        }
        let url = self.base_url.trim().trim_end_matches('/').to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            self.error = Some("base url must start with http:// or https://".into());
            self.focus = 2;
            return Action::None;
        }
        let Ok(mut conn) = connection_template(KINDS[self.kind].0) else {
            return Action::None;
        };
        conn.base_url = url;
        let model = self.model.trim();
        conn.default_model = (!model.is_empty()).then(|| model.to_string());
        if !matches!(KINDS[self.kind].0, "openrouter" | "anthropic") {
            // An "OpenAI-compatible" endpoint could be anyone's; only
            // OpenRouter's and Anthropic's variable names are safe guesses.
            conn.env_key = None;
        }
        Action::AddConnection { name, conn }
    }

    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Tab | KeyCode::Down => self.focus = (self.focus + 1) % FIELDS.len(),
            KeyCode::BackTab | KeyCode::Up => {
                self.focus = (self.focus + FIELDS.len() - 1) % FIELDS.len();
            }
            KeyCode::Enter => return self.submit(),
            KeyCode::Left if self.focus == 1 => self.cycle_kind(-1),
            KeyCode::Right | KeyCode::Char(' ') if self.focus == 1 => self.cycle_kind(1),
            KeyCode::Backspace => {
                if let Some(f) = self.text_field() {
                    f.pop();
                }
            }
            KeyCode::Char('u') if ctrl => {
                if let Some(f) = self.text_field() {
                    f.clear();
                }
            }
            KeyCode::Char(c) if !ctrl => {
                if let Some(f) = self.text_field() {
                    f.push(c);
                }
            }
            _ => {}
        }
        Action::None
    }
}

impl Default for AddForm {
    fn default() -> Self {
        Self::new()
    }
}

pub fn template_url(kind: &str) -> String {
    connection_template(kind)
        .map(|c| c.base_url)
        .unwrap_or_default()
}

// ── /help ───────────────────────────────────────────────────────────────────

/// `/help`: every key and command ([`crate::help`]), scrolled a line (a
/// heading or a row) at a time. Only esc and `?` close it.
#[derive(Debug, Clone, PartialEq)]
pub struct HelpPanel {
    /// The line at the top.
    pub top: usize,
    /// How many lines there are.
    pub len: usize,
    /// Where each section's heading is: (id, line).
    pub heads: Vec<(&'static str, usize)>,
    /// The furthest `top` the front end can show the end from; set as it
    /// draws, so scrolling stops at the end rather than past it.
    pub last_top: std::cell::Cell<Option<usize>>,
}

impl HelpPanel {
    /// Help, open at the section for `screen` (the screen it was opened
    /// on), or at the top.
    pub fn new(screen: Option<crate::view::Screen>) -> Self {
        use crate::help::{Side, blocks, items, opens_at, screen_id};
        let (lines, heads) = items(Side::Tui);
        let top = screen
            .map(|s| {
                let b = blocks(Side::Tui);
                let at = b[opens_at(&b, screen_id(s))].id;
                heads
                    .iter()
                    .find(|(id, _)| *id == at)
                    .map_or(0, |(_, line)| *line)
            })
            .unwrap_or(0);
        Self {
            top,
            len: lines.len(),
            heads,
            last_top: std::cell::Cell::new(None),
        }
    }

    /// The furthest down `top` goes.
    pub fn max_top(&self) -> usize {
        self.last_top
            .get()
            .unwrap_or(self.len.saturating_sub(1))
            .min(self.len.saturating_sub(1))
    }

    /// The section the top line is in.
    pub fn section(&self) -> &'static str {
        self.heads
            .iter()
            .rev()
            .find(|(_, line)| *line <= self.top)
            .map_or("", |(id, _)| id)
    }

    fn on_key(&mut self, k: KeyEvent) -> Action {
        let max = self.max_top();
        let top = self.top.min(max);
        self.top = match k.code {
            KeyCode::Char('?') => return Action::Close,
            KeyCode::Up | KeyCode::Char('k') => top.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => (top + 1).min(max),
            KeyCode::PageUp => top.saturating_sub(10),
            KeyCode::PageDown => (top + 10).min(max),
            KeyCode::Home | KeyCode::Char('g') => 0,
            KeyCode::End | KeyCode::Char('G') => max,
            KeyCode::Tab => self
                .heads
                .iter()
                .map(|(_, l)| *l)
                .find(|l| *l > top)
                .unwrap_or(top)
                .min(max),
            KeyCode::BackTab => self
                .heads
                .iter()
                .rev()
                .map(|(_, l)| *l)
                .find(|l| *l < top)
                .unwrap_or(0),
            _ => top,
        };
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_and_receipts_filter_as_the_window_does() {
        use reeve_core::findings::{Finding, FindingStatus as S};
        use reeve_core::policy::Tier;
        use reeve_core::receipts::{Receipt, Status};
        let key = |c| KeyEvent::from(c);
        let finding = |id: &str, title: &str, status| {
            let mut f: Finding = serde_json::from_value(serde_json::json!({
                "id": id, "severity": "warning", "title": title,
                "detail": "", "count": 1, "status": "open", "first_seen": "2026-12-01T00:00:00Z",
                "last_seen": "2026-12-01T00:00:00Z"
            }))
            .unwrap();
            f.status = status;
            f
        };
        let mut p = FindingsPanel {
            items: vec![
                finding("a", "Disk nearly full", S::Open),
                finding("b", "Bluetooth keeps failing", S::Acknowledged),
                finding("c", "Old kernel", S::Dismissed),
            ],
            ..Default::default()
        };
        assert_eq!(p.shown(), vec![0, 1, 2], "everything to start with");
        p.on_key(key(KeyCode::Char('f')));
        assert_eq!(FINDING_FILTERS[p.list.kind], "live");
        assert_eq!(p.shown(), vec![0, 1]);
        p.on_key(key(KeyCode::Char('f')));
        p.on_key(key(KeyCode::Char('f')));
        assert_eq!(FINDING_FILTERS[p.list.kind], "dismissed");
        assert_eq!(
            p.selected().map(|f| f.id.as_str()),
            Some("c"),
            "lands on one shown"
        );
        // Words: `s`, then text; the panel's own keys are text meanwhile.
        p.list.kind = 0;
        p.on_key(key(KeyCode::Char('s')));
        for c in "BLUE".chars() {
            assert_eq!(p.on_key(key(KeyCode::Char(c))), Action::None);
        }
        assert_eq!(p.shown(), vec![1]);
        assert_eq!(p.selected().map(|f| f.id.as_str()), Some("b"));
        let mut o = Overlay::Findings(p.clone());
        assert!(o.typing());
        assert_eq!(
            o.on_key(key(KeyCode::Esc)),
            Action::None,
            "esc ends the typing, not the panel"
        );
        assert!(!o.typing());
        let Overlay::Findings(q) = o else {
            unreachable!()
        };
        assert_eq!(q.shown(), vec![0, 1, 2], "and drops the words");
        // Nothing shown: nothing selected, so no key acts on a hidden one.
        p.list.query = "zzz".into();
        assert!(p.selected().is_none());

        let receipt = |seq: u64, tier, status, undo: bool| {
            let mut r = Receipt::draft("s", "fs_write", serde_json::json!({}), tier);
            r.seq = seq;
            r.outcome.status = status;
            r.undo = undo.then(|| reeve_core::undo::Undo::Pacman { changes: vec![] });
            r
        };
        let mut r = ReceiptsPanel::new(vec![
            receipt(3, Tier::T1, Status::Ok, true),
            receipt(2, Tier::T0, Status::Ok, false),
            receipt(1, Tier::T2, Status::Error, false),
        ]);
        let names: Vec<_> = (0..RECEIPT_FILTERS.len())
            .map(|k| {
                r.list.kind = k;
                r.shown()
            })
            .collect();
        assert_eq!(names, vec![vec![0, 1, 2], vec![0, 2], vec![0], vec![2]]);
        r.list.kind = 1;
        r.sel = 0;
        r.on_key(key(KeyCode::Down));
        assert_eq!(r.sel, 2, "down skips the hidden T0 read");

        // Acting on the selected row can hide it (dismissed under "live"):
        // the selection moves to one still shown, so keys keep working.
        let mut p = FindingsPanel {
            items: vec![
                finding("a", "Disk nearly full", S::Open),
                finding("b", "Bluetooth keeps failing", S::Open),
            ],
            ..Default::default()
        };
        p.list.kind = 1;
        let mut after = p.items.clone();
        after[0].status = S::Dismissed;
        p.refresh(after);
        assert_eq!(p.selected().map(|f| f.id.as_str()), Some("b"));
        // The same for receipts: under "changes", the selected one turns
        // out to be a read (T0) on reload, and the selection moves to the
        // other change still shown.
        r.list.kind = 1;
        r.sel = 0;
        assert_eq!(r.selected().map(|x| x.seq), Some(3));
        let mut items = r.items.clone();
        items[0].tier = Tier::T0;
        r.load(items);
        assert_eq!(r.selected().map(|x| x.seq), Some(1));
    }

    #[test]
    fn a_failed_undo_leaves_its_target_undoable() {
        use reeve_core::policy::Tier;
        use reeve_core::receipts::{Receipt, Status};
        use reeve_core::undo::Undo;
        let receipt = |seq: u64, undoes: Option<u64>, status: Status, undo: bool| {
            let mut r = Receipt::draft("s", "pkg_install", serde_json::json!({}), Tier::T2);
            r.seq = seq;
            r.undoes = undoes;
            r.outcome.status = status;
            r.undo = undo.then(|| Undo::Pacman { changes: vec![] });
            r
        };
        let u = |p: &mut ReceiptsPanel, seq: u64| {
            p.sel = p.items.iter().position(|r| r.seq == seq).unwrap();
            p.note = None;
            p.on_key(KeyEvent::from(KeyCode::Char('u')))
        };
        // #1 changed packages. #2 tried to undo it, stopped partway, and
        // carries the inverse of the part that ran.
        let one = receipt(1, None, Status::Ok, true);
        let two = receipt(2, Some(1), Status::Error, true);
        let mut p = ReceiptsPanel::new(vec![two.clone(), one.clone()]);
        assert!(p.undone.is_empty());
        assert_eq!(u(&mut p, 2), Action::Undo(2), "the partial can be undone");
        assert_eq!(u(&mut p, 1), Action::Undo(1), "and #1 tried again");

        // #3 took the partial back: #2 is undone, #1 still isn't.
        let three = receipt(3, Some(2), Status::Ok, true);
        p.load(vec![three.clone(), two.clone(), one.clone()]);
        assert_eq!(u(&mut p, 2), Action::None);
        assert_eq!(p.note, Some(Err("#2 was already undone".into())));
        assert_eq!(u(&mut p, 1), Action::Undo(1));

        // #4 undid #1 for good.
        p.load(vec![receipt(4, Some(1), Status::Ok, true), three, two, one]);
        assert_eq!(u(&mut p, 1), Action::None);
        assert_eq!(p.note, Some(Err("#1 was already undone".into())));
    }

    #[test]
    fn the_picker_hides_models_reeve_cant_drive() {
        let mut usable = ModelInfo::named("deepseek/deepseek-v4-pro");
        usable.tools = Some(true);
        let mut image = ModelInfo::named("openai/gpt-5-image");
        image.tools = Some(false);
        let mut p = ModelPicker::loading("openrouter", None, None);
        p.set_models(vec![
            usable,
            image,
            ModelInfo::named("text-embedding-3-small"),
        ]);
        let ids = |p: &ModelPicker| {
            p.filtered()
                .iter()
                .map(|m| m.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&p), ["deepseek/deepseek-v4-pro"]);
        assert_eq!(p.hidden(), 2);
        p.on_key(KeyEvent::from(KeyCode::Tab));
        assert_eq!(p.filtered().len(), 3);
        // The model in use always shows, usable or not.
        let mut q = ModelPicker::loading("openrouter", Some("openai/gpt-5-image".into()), None);
        q.set_models(p.models.clone());
        assert!(ids(&q).contains(&"openai/gpt-5-image".to_string()));
        assert_eq!(q.filtered()[q.sel].id, "openai/gpt-5-image");
    }

    #[test]
    fn a_click_picks_only_rows_the_list_shows() {
        use reeve_core::policy::Tier;
        use reeve_core::receipts::Receipt;
        let mut f = FindingsPanel {
            items: vec![finding("a", false), finding("b", true)],
            scroll: 7,
            ..Default::default()
        };
        f.items[0].status = reeve_core::findings::FindingStatus::Dismissed;
        f.list.kind = 1; // live: "a" is hidden
        let mut o = Overlay::Findings(f);
        assert!(!o.select(0), "a hidden finding isn't a row");
        assert!(o.select(1));
        let Overlay::Findings(f) = &o else {
            unreachable!()
        };
        assert_eq!((f.sel, f.scroll), (1, 0), "the detail starts at its top");
        assert!(!o.select(2));

        let mut o = Overlay::Providers(Providers {
            rows: vec![row("a", None)],
            sel: 0,
        });
        assert!(o.select(1), "the add row");
        assert!(!o.select(2));
        let mut o = Overlay::Receipts(ReceiptsPanel::new(vec![Receipt::draft(
            "s",
            "file_write",
            serde_json::json!({"path": "/etc/x"}),
            Tier::T2,
        )]));
        assert!(o.select(0));
        assert!(!o.select(1));
        assert!(!Overlay::Help(HelpPanel::new(None)).select(0));
    }

    #[test]
    fn a_click_on_a_tab_shows_it_and_forgets_a_pending_delete() {
        let mut m = MemoryPanel {
            sel: 3,
            confirm_delete: Some("x".into()),
            ..Default::default()
        };
        m.notes = vec![Vec::new(); MemoryPanel::SKILLS_TAB];
        let mut o = Overlay::Memory(m);
        assert!(o.pick_tab(MemoryPanel::SKILLS_TAB));
        let Overlay::Memory(m) = &o else {
            unreachable!()
        };
        assert!(m.on_skills());
        assert_eq!((m.sel, m.confirm_delete.as_deref()), (0, None));
        assert!(!o.pick_tab(MemoryPanel::SKILLS_TAB + 1));
        assert!(!Overlay::Help(HelpPanel::new(None)).pick_tab(0));
    }

    #[test]
    fn the_wheel_scrolls_details_that_scroll() {
        let mut o = Overlay::Findings(FindingsPanel {
            items: vec![finding("a", true)],
            ..Default::default()
        });
        assert!(o.scroll_detail(true, 3));
        assert!(o.scroll_detail(true, 3));
        assert!(o.scroll_detail(false, 3));
        let Overlay::Findings(f) = &o else {
            unreachable!()
        };
        assert_eq!(f.scroll, 3);
        assert!(o.scroll_detail(false, 30));
        let Overlay::Findings(f) = &o else {
            unreachable!()
        };
        assert_eq!(f.scroll, 0, "never above the top");
        let mut help = Overlay::Help(HelpPanel::new(None));
        assert!(help.scroll_detail(true, 3), "help scrolls with the wheel");
        let Overlay::Help(h) = &help else {
            unreachable!()
        };
        assert_eq!(h.top, 3);
        help.scroll_detail(false, 30);
        let Overlay::Help(h) = &help else {
            unreachable!()
        };
        assert_eq!(h.top, 0, "never above the top");
        assert!(!Overlay::Key(KeyEntry::new("openrouter", false)).scroll_detail(true, 3));
    }

    #[test]
    fn the_receipts_detail_scrolls_and_goes_back_up_when_the_pick_moves() {
        use reeve_core::policy::Tier;
        use reeve_core::receipts::Receipt;
        let r = |seq| {
            let mut r = Receipt::draft("s", "survey", serde_json::json!({}), Tier::T0);
            r.seq = seq;
            r
        };
        let mut o = Overlay::Receipts(ReceiptsPanel::new(vec![r(2), r(1)]));
        assert!(o.scroll_detail(true, 3));
        assert!(o.scroll_detail(true, 3));
        let Overlay::Receipts(p) = &o else {
            unreachable!()
        };
        assert_eq!(p.scroll, 6);
        // A key that doesn't move the pick keeps the place.
        o.on_key(key(KeyCode::Char('v')));
        let Overlay::Receipts(p) = &o else {
            unreachable!()
        };
        assert_eq!(p.scroll, 6);
        o.on_key(key(KeyCode::Down));
        let Overlay::Receipts(p) = &o else {
            unreachable!()
        };
        assert_eq!((p.sel, p.scroll), (1, 0));
        o.scroll_detail(true, 3);
        assert!(o.select(0));
        let Overlay::Receipts(p) = &o else {
            unreachable!()
        };
        assert_eq!((p.sel, p.scroll), (0, 0));
    }

    #[test]
    fn the_wheel_presses_arrows_only_where_they_move_a_pick() {
        assert!(Overlay::Receipts(ReceiptsPanel::default()).wheel_moves_pick());
        assert!(Overlay::Findings(FindingsPanel::default()).wheel_moves_pick());
        let mut typing = FindingsPanel::default();
        typing.list.typing = true;
        assert!(!Overlay::Findings(typing).wheel_moves_pick());
        assert!(
            !Overlay::Help(HelpPanel::new(None)).wheel_moves_pick(),
            "help scrolls as a page, with no pick"
        );
        assert!(!Overlay::Key(KeyEntry::new("openrouter", false)).wheel_moves_pick());
        assert!(!Overlay::Add(AddForm::new()).wheel_moves_pick());
    }

    #[test]
    fn c_copies_the_receipts_target() {
        use reeve_core::policy::Tier;
        use reeve_core::receipts::Receipt;
        let mut with = Receipt::draft(
            "s",
            "file_write",
            serde_json::json!({"path": "/etc/ssh/sshd_config"}),
            Tier::T2,
        );
        with.seq = 2;
        let mut without = Receipt::draft("s", "survey", serde_json::json!({}), Tier::T0);
        without.seq = 1;
        let mut p = ReceiptsPanel::new(vec![with, without]);
        assert_eq!(
            p.on_key(key(KeyCode::Char('c'))),
            Action::Copy("/etc/ssh/sshd_config".into())
        );
        assert_eq!(p.copied.as_deref(), Some("/etc/ssh/sshd_config"));
        p.sel = 1;
        assert_eq!(p.on_key(key(KeyCode::Char('c'))), Action::None);
        assert_eq!(p.note, Some(Err("#1 has no target to copy".into())));
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn typed(o: &mut Overlay, s: &str) {
        for c in s.chars() {
            o.on_key(key(KeyCode::Char(c)));
        }
    }

    fn row(name: &str, key: Option<&str>) -> ProviderRow {
        ProviderRow {
            name: name.into(),
            kind: "openrouter".into(),
            base_url: "https://x".into(),
            key: key.map(Into::into),
            active: false,
            model: None,
            status: None,
        }
    }

    fn finding(id: &str, fix: bool) -> reeve_core::findings::Finding {
        let now = chrono::Utc::now();
        reeve_core::findings::Finding {
            id: id.into(),
            severity: reeve_core::findings::Severity::Warning,
            title: format!("{id} keeps crashing"),
            detail: String::new(),
            evidence: vec![],
            first_seen: now,
            last_seen: now,
            count: 3,
            status: reeve_core::findings::FindingStatus::Open,
            resolved_at: None,
            notified_at: None,
            notified_severity: None,
            proposal: fix.then(|| reeve_core::findings::Proposal {
                text: "restart it".into(),
                drafted_at: now,
                model: "m".into(),
                usd: Some(0.01),
            }),
            draft_note: None,
        }
    }

    /// Every key a panel answers is in help, under that panel's section
    /// (or the keys that work everywhere, or on any area). Each panel is
    /// given something to act on, so keys that need a selection count.
    #[test]
    fn every_key_a_panel_answers_is_in_help() {
        use crate::help::sweep::{bare, candidates, covered};
        use reeve_core::memory::{Layer, Note};
        let mut missing = Vec::new();
        let mut check = |name: &str, sections: &[&str], o: Overlay, text: bool| {
            let mut sections = sections.to_vec();
            sections.push("everywhere");
            let press = |k: KeyEvent| {
                let mut c = o.clone();
                let a = c.on_key(k);
                (a, c)
            };
            // What a key nothing answers does (a form forgets its last
            // note on any key).
            let idle = press(KeyEvent::from(KeyCode::Null));
            for k in candidates() {
                // Typing into a text box: characters (alt held or not),
                // backspace and delete are text, not commands.
                if text
                    && (matches!(k.code, KeyCode::Backspace | KeyCode::Delete)
                        || (matches!(k.code, KeyCode::Char(_))
                            && !k.modifiers.contains(KeyModifiers::CONTROL)))
                {
                    continue;
                }
                let got = press(k);
                if (got.0 == Action::None && got.1 == o) || got == idle {
                    continue;
                }
                if covered(&sections, k) {
                    continue;
                }
                // A modifier the panel ignores: the bare key's row covers it.
                if !k.modifiers.is_empty() && covered(&sections, bare(k)) && press(bare(k)) == got {
                    continue;
                }
                missing.push(format!("{name}: {k:?} does {:?}", got.0));
            }
        };
        let row = |key: Option<&str>| ProviderRow {
            name: "openai".into(),
            kind: "openai".into(),
            base_url: String::new(),
            key: key.map(Into::into),
            active: false,
            model: None,
            status: None,
        };
        for key in [None, Some("sk-…")] {
            check(
                "providers",
                &["providers"],
                Overlay::Providers(Providers {
                    rows: vec![row(key)],
                    sel: 0,
                }),
                false,
            );
        }
        let mut models = ModelPicker {
            connection: "c".into(),
            models: vec![ModelInfo {
                id: "a/one".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        check("models", &["models"], Overlay::Models(models.clone()), true);
        models.query = "one".into();
        check("models", &["models"], Overlay::Models(models), true);
        for focus in 0..FIELDS.len() {
            let mut a = AddForm::new();
            a.focus = focus;
            check("add", &["add"], Overlay::Add(a), true);
        }
        check(
            "key",
            &["key"],
            Overlay::Key(KeyEntry::new("c", false)),
            true,
        );
        check(
            "password",
            &["key"],
            Overlay::Password(PasswordEntry {
                prompt: String::new(),
                action: String::new(),
                secret: "x".into(),
                remember: false,
                minutes: 5,
            }),
            true,
        );
        for field in 0..DRAFTER_FIELDS.len() {
            check(
                "observer",
                &["observer"],
                Overlay::Observer(ObserverPanel {
                    service: String::new(),
                    status: None,
                    drafter: Default::default(),
                    connections: vec!["a".into(), "b".into()],
                    main_model: String::new(),
                    field,
                    note: None,
                }),
                false,
            );
        }
        check(
            "privacy",
            &["privacy"],
            Overlay::Privacy(PrivacyPanel {
                cfg: Default::default(),
                state: None,
                local: false,
                openrouter: true,
                scroll: 1,
                note: None,
            }),
            false,
        );
        check(
            "search",
            &["search"],
            Overlay::Everything(EverythingPanel {
                query: "disk".into(),
                items: vec![Hit {
                    group: "findings",
                    title: "Disk".into(),
                    detail: String::new(),
                    place: String::new(),
                    action: Action::Close,
                }],
                sel: 0,
            }),
            true,
        );
        let form = crate::orderform::OrderForm::new();
        for focus in 0..form.fields().len() {
            let mut f = form.clone();
            f.focus = focus;
            check(
                "order form",
                &["order-form"],
                Overlay::OrderForm(Box::new(f)),
                true,
            );
        }
        let mut help = HelpPanel::new(None);
        help.top = 5;
        check("help", &["help"], Overlay::Help(help), false);

        // The areas, each with something selected.
        let tile = |id: &'static str| [id, "area"];
        for fix in [false, true] {
            check(
                "needs",
                &tile("needs"),
                Overlay::Needs(NeedsPanel {
                    fixes: vec![finding("a", fix)],
                    ..Default::default()
                }),
                false,
            );
        }
        check(
            "needs",
            &tile("needs"),
            Overlay::Needs(NeedsPanel {
                reboot: Some("6.18".into()),
                ..Default::default()
            }),
            false,
        );
        check(
            "findings",
            &tile("findings"),
            Overlay::Findings(FindingsPanel {
                items: vec![finding("a", true)],
                ..Default::default()
            }),
            false,
        );
        let mut r = reeve_core::receipts::Receipt::draft(
            "s",
            "pkg_install",
            serde_json::json!({}),
            reeve_core::policy::Tier::T2,
        );
        r.seq = 1;
        r.undo = Some(reeve_core::undo::Undo::Pacman { changes: vec![] });
        check(
            "activity",
            &tile("activity"),
            Overlay::Receipts(ReceiptsPanel::new(vec![r.clone(), r])),
            false,
        );
        for days in [1, 7, 30] {
            for changed in [false, true] {
                check(
                    if changed { "changed" } else { "health" },
                    &tile(if changed { "changed" } else { "health" }),
                    Overlay::System(SystemPanel {
                        changed,
                        days,
                        report: None,
                        loading: false,
                    }),
                    false,
                );
            }
        }
        check(
            "spend",
            &tile("spend"),
            Overlay::Spend(SpendPanel {
                range: SpendRange::Week,
                records: Vec::new(),
                month: Vec::new(),
                sel: 0,
                current: String::new(),
                caps: (0.0, 0.0, 0.0, 1.0),
                drafter_cap: None,
                note: None,
            }),
            false,
        );
        let dir = tempfile::tempdir().unwrap();
        let orders = reeve_core::orders::Orders::new(dir.path());
        orders.seed_examples_once().unwrap();
        let mut o = OrdersPanel::load(&orders);
        o.last = Some(3);
        check("orders", &tile("orders"), Overlay::Orders(o), false);
        let note = Note::new(Layer::Facts, "The disk is a 2 TB NVMe", "x", "user");
        let skill = reeve_core::skills::Skill {
            id: "tidy".into(),
            name: "Tidy".into(),
            description: "tidy up".into(),
            body: String::new(),
        };
        for tab in [0, MemoryPanel::SKILLS_TAB] {
            check(
                "memory",
                &tile("memory"),
                Overlay::Memory(MemoryPanel {
                    tab,
                    notes: vec![vec![note.clone()], vec![], vec![], vec![]],
                    skills: vec![skill.clone()],
                    ..Default::default()
                }),
                false,
            );
        }
        assert!(missing.is_empty(), "not in help:\n{}", missing.join("\n"));
    }

    #[test]
    fn needs_you_is_one_queue_approval_first() {
        let mut p = NeedsPanel {
            asking: true,
            fixes: vec![finding("mailsync", true), finding("kwin", true)],
            reboot: Some("7.2.7".into()),
            sel: 0,
            scroll: 0,
        };
        assert_eq!(
            p.rows(),
            vec![Need::Approval, Need::Fix(0), Need::Fix(1), Need::Reboot]
        );
        assert!(p.on_approval());
        let mut o = Overlay::Needs(p.clone());
        assert_eq!(o.on_key(key(KeyCode::Down)), Action::None);
        assert_eq!(
            o.on_key(key(KeyCode::Enter)),
            Action::UseProposal("mailsync".into())
        );
        assert_eq!(o.tile(), Some(crate::view::Tile::Needs));
        // Without an approval, the fixes lead; the reboot is last.
        p.asking = false;
        p.sel = 2;
        let mut o = Overlay::Needs(p);
        assert!(matches!(o.on_key(key(KeyCode::Enter)), Action::Ask(q) if q.contains("7.2.7")));
    }

    #[test]
    fn each_tile_panel_says_which_tile_it_is() {
        use crate::view::Tile;
        let sys = |changed| {
            Overlay::System(SystemPanel {
                changed,
                days: 1,
                report: None,
                loading: true,
            })
        };
        assert_eq!(sys(false).tile(), Some(Tile::Health));
        assert_eq!(sys(true).tile(), Some(Tile::Changed));
        assert_eq!(
            Overlay::Receipts(ReceiptsPanel::default()).tile(),
            Some(Tile::Activity)
        );
        assert_eq!(Overlay::Help(HelpPanel::new(None)).tile(), None);
    }

    #[test]
    fn palette_matches_prefixes_only_for_a_bare_word() {
        assert_eq!(palette("/p", &[])[0].name, "/providers");
        assert_eq!(palette("/", &[]).len(), COMMANDS.len());
        assert!(palette("/providers now", &[]).is_empty());
        assert!(palette("hello", &[]).is_empty());
        // Skills follow the commands; one named like a command doesn't shadow it.
        let skills = vec![
            ("tidy-downloads".to_string(), "Sort Downloads".to_string()),
            ("update".to_string(), "mine".to_string()),
        ];
        let hits = palette("/ti", &skills);
        assert_eq!(
            (hits.len(), hits[0].name.as_str(), hits[0].skill),
            (1, "/tidy-downloads", true)
        );
        assert_eq!(palette("/", &skills).len(), COMMANDS.len() + 1);
        assert!(palette("/update", &skills).iter().all(|h| !h.skill));
        assert_eq!(
            skill_request("tidy-downloads", ""),
            "Use the skill tidy-downloads."
        );
        assert_eq!(
            skill_request("why-slow", " since the update "),
            "Use the skill why-slow: since the update"
        );
    }

    #[test]
    fn enter_on_a_keyless_provider_asks_for_the_key_first() {
        let mut o = Overlay::Providers(Providers {
            rows: vec![
                row("openrouter", None),
                row("openai", Some("$OPENAI_API_KEY")),
            ],
            sel: 0,
        });
        let a = o.on_key(key(KeyCode::Enter));
        assert!(matches!(
            a,
            Action::Push(Overlay::Key(KeyEntry { then_use: true, .. }))
        ));
        o.on_key(key(KeyCode::Down));
        assert_eq!(o.on_key(key(KeyCode::Enter)), Action::Use("openai".into()));
        // Past the last row is "add a connection".
        o.on_key(key(KeyCode::Down));
        assert!(matches!(
            o.on_key(key(KeyCode::Enter)),
            Action::Push(Overlay::Add(_))
        ));
    }

    #[test]
    fn a_key_is_never_shown_in_debug_output() {
        let mut o = Overlay::Key(KeyEntry::new("openrouter", false));
        typed(&mut o, "sk-or-secret");
        o.on_paste("-more\n");
        let dbg = format!("{o:?}");
        assert!(!dbg.contains("sk-or"), "{dbg}");
        match o.on_key(key(KeyCode::Enter)) {
            Action::SaveKey { secret, .. } => assert_eq!(secret, "sk-or-secret-more"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_limit_pasted_into_the_order_form_stays_over_a_new_schedule() {
        use crate::orderform::{Field, OrderForm};
        let mut f = OrderForm::new();
        f.per_day = crate::orderform::Text::default();
        f.focus_on(Field::PerDay);
        let mut o = Overlay::OrderForm(Box::new(f));
        // The terminal's paste event, as the TUI hands it in.
        o.on_paste("5");
        let Overlay::OrderForm(f) = &mut o else {
            unreachable!()
        };
        f.focus_on(Field::Repeat);
        o.on_key(key(KeyCode::Right));
        let Overlay::OrderForm(f) = &o else {
            unreachable!()
        };
        assert_eq!((f.repeat, f.per_day.s.as_str()), (1, "5"));
    }

    #[test]
    fn model_search_needs_every_word() {
        let mut p = ModelPicker::loading("openrouter", Some("b/two".into()), None);
        p.set_models(vec![
            ModelInfo::named("a/one-fast"),
            ModelInfo::named("b/two"),
            ModelInfo::named("a/one"),
        ]);
        assert_eq!(
            p.filtered()[p.sel].id,
            "b/two",
            "starts on the current model"
        );
        let mut o = Overlay::Models(p);
        typed(&mut o, "one fast");
        let Overlay::Models(p) = &o else {
            unreachable!()
        };
        assert_eq!(p.filtered().len(), 1);
        assert!(
            matches!(o.on_key(key(KeyCode::Enter)), Action::ChooseModel { model, .. } if model == "a/one-fast")
        );
    }

    #[test]
    fn an_unknown_model_id_can_be_typed() {
        let mut o = Overlay::Models(ModelPicker::loading("box", None, None));
        typed(&mut o, "qwen3:32b");
        assert!(
            matches!(o.on_key(key(KeyCode::Enter)), Action::ChooseModel { model, .. } if model == "qwen3:32b")
        );
    }

    #[test]
    fn the_add_form_validates_and_follows_the_kind_template() {
        let mut o = Overlay::Add(AddForm::new());
        typed(&mut o, "bad name");
        assert_eq!(o.on_key(key(KeyCode::Enter)), Action::None);
        let Overlay::Add(f) = &mut o else {
            unreachable!()
        };
        assert!(f.error.is_some());
        f.name = "box".into();
        f.focus = 1;
        o.on_key(key(KeyCode::Right));
        o.on_key(key(KeyCode::Right));
        let Overlay::Add(f) = &o else { unreachable!() };
        assert_eq!(KINDS[f.kind].0, "anthropic");
        assert!(f.base_url.starts_with("https://api.anthropic.com"));
        o.on_key(key(KeyCode::Right));
        let Overlay::Add(f) = &o else { unreachable!() };
        assert_eq!(KINDS[f.kind].0, "local");
        assert!(f.base_url.starts_with("http://localhost"));
        match o.on_key(key(KeyCode::Enter)) {
            Action::AddConnection { name, conn } => {
                assert_eq!(name, "box");
                assert!(conn.is_local());
            }
            other => panic!("{other:?}"),
        }
    }
}

// ── /privacy ────────────────────────────────────────────────────────────────

/// The `/privacy` panel: masking levels, OpenRouter routing, and what's
/// been masked this session.
#[derive(Debug, Clone, PartialEq)]
pub struct PrivacyPanel {
    /// Settings being edited.
    pub cfg: reeve_core::config::PrivacyConfig,
    /// This session's masking.
    pub state: Option<reeve_core::agent::PrivacyState>,
    /// The connection is local (never masked).
    pub local: bool,
    /// The connection is OpenRouter (routing applies).
    pub openrouter: bool,
    /// First row of the masked list shown.
    pub scroll: usize,
    /// Last result.
    pub note: Option<Result<String, String>>,
}

impl PrivacyPanel {
    fn on_key(&mut self, k: KeyEvent) -> Action {
        use reeve_core::privacy::Level;
        let c = &mut self.cfg;
        match k.code {
            KeyCode::Char('l') => c.level = Level::parse(&c.level).next().as_str().into(),
            KeyCode::Char('b') => {
                c.background = Level::parse(&c.background).next().as_str().into();
            }
            KeyCode::Char('t') => c.no_training = !c.no_training,
            KeyCode::Char('z') => c.zdr = !c.zdr,
            KeyCode::Down | KeyCode::Char('j') => {
                self.scroll += 1;
                return Action::None;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.scroll = self.scroll.saturating_sub(1);
                return Action::None;
            }
            _ => return Action::None,
        }
        Action::SavePrivacy(self.cfg.clone())
    }
}

// ── spend ───────────────────────────────────────────────────────────────────

/// How far back the statement looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpendRange {
    /// Since local midnight.
    #[default]
    Day,
    /// The last 7 days.
    Week,
    /// This calendar month.
    Month,
}

impl SpendRange {
    /// The start of the range.
    pub fn since(self) -> chrono::DateTime<chrono::Utc> {
        use chrono::{Datelike, TimeZone};
        let now = crate::view::now();
        // Midnight in the zone the screen's clocks use: one offset per run.
        let midnight = |d: chrono::NaiveDate| {
            crate::view::offset()
                .from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap_or_default())
                .earliest()
                .map_or_else(chrono::Utc::now, |t| t.with_timezone(&chrono::Utc))
        };
        match self {
            Self::Day => midnight(now.date_naive()),
            Self::Week => midnight(now.date_naive() - chrono::Duration::days(6)),
            Self::Month => midnight(now.date_naive().with_day(1).unwrap_or(now.date_naive())),
        }
    }

    /// For the tab bar.
    pub fn label(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    fn step(self, up: bool) -> Self {
        match (self, up) {
            (Self::Day, true) => Self::Week,
            (Self::Week, true) | (Self::Month, true) => Self::Month,
            (Self::Month, false) => Self::Week,
            (Self::Week, false) | (Self::Day, false) => Self::Day,
        }
    }
}

/// The spend tab: a statement of what each session and draft cost.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpendPanel {
    /// Range shown.
    pub range: SpendRange,
    /// Records in the range, oldest first.
    pub records: Vec<reeve_core::ledger::SpendRecord>,
    /// Records this month (for the month total and by-model).
    pub month: Vec<reeve_core::ledger::SpendRecord>,
    /// Selected statement line.
    pub sel: usize,
    /// The session in the ledger now.
    pub current: String,
    /// Daily, session, monthly caps and the warning level.
    pub caps: (f64, f64, f64, f64),
    /// The drafter's daily budget, when it's on.
    pub drafter_cap: Option<f64>,
    /// Last action's result.
    pub note: Option<Result<String, String>>,
}

impl SpendPanel {
    /// The statement lines for the range.
    pub fn lines(&self) -> Vec<reeve_core::ledger::StatementLine> {
        reeve_core::ledger::statement(&self.records)
    }

    fn on_key(&mut self, k: KeyEvent) -> Action {
        let n = self.lines().len();
        match k.code {
            KeyCode::Left => return self.set_range(self.range.step(false)),
            KeyCode::Right => return self.set_range(self.range.step(true)),
            KeyCode::Up => self.sel = self.sel.saturating_sub(1),
            KeyCode::Down => self.sel = (self.sel + 1).min(n.saturating_sub(1)),
            KeyCode::Char('e') => return Action::ExportSpend,
            KeyCode::Enter => {
                let lines = self.lines();
                if let Some(l) = lines.get(self.sel) {
                    if l.session == self.current {
                        return Action::Chat;
                    }
                    self.note = Some(Ok(format!(
                        "an earlier session: its report is in ~/.reeve/sessions/{}/report.md",
                        l.session
                    )));
                }
            }
            _ => {}
        }
        Action::None
    }

    fn set_range(&mut self, r: SpendRange) -> Action {
        if r != self.range {
            self.range = r;
            self.sel = usize::MAX;
            return Action::Open(crate::view::Tile::Spend);
        }
        Action::None
    }
}

// ── system ──────────────────────────────────────────────────────────────────

/// Health (F2) and what changed (F6): both drawn from one report.
#[derive(Debug, Clone, Default)]
pub struct SystemPanel {
    /// Showing what changed, not health.
    pub changed: bool,
    /// Window, in days.
    pub days: u32,
    /// The gathered page data (it takes a second or two).
    pub report: Option<Box<reeve_observer::report::Report>>,
    /// Being gathered.
    pub loading: bool,
}

impl PartialEq for SystemPanel {
    fn eq(&self, other: &Self) -> bool {
        self.days == other.days
            && self.changed == other.changed
            && self.loading == other.loading
            && self.report.is_some() == other.report.is_some()
    }
}

impl SystemPanel {
    fn on_key(&mut self, k: KeyEvent) -> Action {
        let steps = [1, 7, 30];
        let i = steps.iter().position(|d| *d == self.days).unwrap_or(0);
        match k.code {
            KeyCode::Left if i > 0 => Action::SystemReport(steps[i - 1]),
            KeyCode::Right if i + 1 < steps.len() => Action::SystemReport(steps[i + 1]),
            KeyCode::Char('r') => Action::OpenReport,
            _ => Action::None,
        }
    }
}

// ── needs you ───────────────────────────────────────────────────────────────

/// One row of F1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// The approval that's asking now (it lives in the view).
    Approval,
    /// A finding with a drafted fix, by index into `fixes`.
    Fix(usize),
    /// A kernel installed and waiting for a reboot.
    Reboot,
}

/// F1: what's waiting on you, in one queue. The approval asking now comes
/// first, then the drafted fixes, then suggestions.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NeedsPanel {
    /// An approval is asking.
    pub asking: bool,
    /// Live findings with a drafted fix.
    pub fixes: Vec<reeve_core::findings::Finding>,
    /// A kernel installed and waiting for a reboot.
    pub reboot: Option<String>,
    /// Selected row.
    pub sel: usize,
    /// Detail scroll.
    pub scroll: usize,
}

impl NeedsPanel {
    /// The rows, in order.
    pub fn rows(&self) -> Vec<Need> {
        let mut out = Vec::new();
        if self.asking {
            out.push(Need::Approval);
        }
        out.extend((0..self.fixes.len()).map(Need::Fix));
        if self.reboot.is_some() {
            out.push(Need::Reboot);
        }
        out
    }

    /// The selected row.
    pub fn selected(&self) -> Option<Need> {
        let rows = self.rows();
        rows.get(self.sel.min(rows.len().saturating_sub(1)))
            .copied()
    }

    /// The approval row is selected: its keys answer it.
    pub fn on_approval(&self) -> bool {
        self.selected() == Some(Need::Approval)
    }

    fn on_key(&mut self, k: KeyEvent) -> Action {
        let n = self.rows().len();
        match k.code {
            KeyCode::Up => {
                self.sel = self.sel.saturating_sub(1);
                self.scroll = 0;
            }
            KeyCode::Down => {
                self.sel = (self.sel + 1).min(n.saturating_sub(1));
                self.scroll = 0;
            }
            KeyCode::PageDown => self.scroll += 5,
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(5),
            _ => {}
        }
        use reeve_core::findings::FindingStatus as S;
        match (self.selected(), k.code) {
            (Some(Need::Fix(i)), code) => {
                let Some(f) = self.fixes.get(i) else {
                    return Action::None;
                };
                let id = f.id.clone();
                match code {
                    KeyCode::Enter => Action::UseProposal(id),
                    KeyCode::Char('d') => Action::Diagnose(id),
                    KeyCode::Char('a') => Action::FindingStatus(id, S::Acknowledged),
                    KeyCode::Char('x') => Action::FindingStatus(id, S::Dismissed),
                    _ => Action::None,
                }
            }
            (Some(Need::Reboot), KeyCode::Enter) => Action::Ask(format!(
                "Kernel {} is installed and waiting for a reboot. What would a reboot interrupt right now, and when is a good time?",
                self.reboot.clone().unwrap_or_default()
            )),
            _ => Action::None,
        }
    }
}

// ── ⌃K ──────────────────────────────────────────────────────────────────────

/// One thing ⌃K can find.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// `FIX`, `SEE`, `GO`, `KNOW`, `KEEP`, `DO`.
    pub group: &'static str,
    /// What it is.
    pub title: String,
    /// A little more, dim.
    pub detail: String,
    /// Where it lives, flush right.
    pub place: String,
    /// What ⏎ does.
    pub action: Action,
}

/// ⌃K: one search over chat, findings, fixes, orders, memory, receipts, and commands.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EverythingPanel {
    /// Typed so far.
    pub query: String,
    /// Everything there is to find.
    pub items: Vec<Hit>,
    /// Selected row of the matches.
    pub sel: usize,
}

impl EverythingPanel {
    /// Matches for the query, an "ask" first when something is typed.
    pub fn matches(&self) -> Vec<Hit> {
        let q = self.query.trim();
        let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
        let mut out = Vec::new();
        if !q.is_empty() {
            out.push(Hit {
                group: "ASK",
                title: q.to_string(),
                detail: String::new(),
                place: "to the chat".into(),
                action: Action::Ask(q.to_string()),
            });
        }
        out.extend(
            self.items
                .iter()
                .filter(|h| {
                    let hay = format!("{} {} {}", h.title, h.detail, h.place).to_lowercase();
                    words.iter().all(|w| hay.contains(w.as_str()))
                })
                .cloned(),
        );
        out
    }

    fn on_key(&mut self, k: KeyEvent) -> Action {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let hits = self.matches();
        match k.code {
            KeyCode::Up => self.sel = self.sel.saturating_sub(1),
            KeyCode::Down => self.sel = (self.sel + 1).min(hits.len().saturating_sub(1)),
            KeyCode::Enter => {
                if let Some(h) = hits.get(self.sel.min(hits.len().saturating_sub(1))) {
                    return h.action.clone();
                }
            }
            KeyCode::Tab if !self.query.trim().is_empty() => {
                return Action::Ask(self.query.trim().to_string());
            }
            KeyCode::Backspace => {
                self.query.pop();
                self.sel = 0;
            }
            KeyCode::Char('u') if ctrl => {
                self.query.clear();
                self.sel = 0;
            }
            KeyCode::Char('k') if ctrl => return Action::Close,
            KeyCode::Char(c) if !ctrl => {
                self.query.push(c);
                self.sel = 0;
            }
            _ => {}
        }
        Action::None
    }
}
