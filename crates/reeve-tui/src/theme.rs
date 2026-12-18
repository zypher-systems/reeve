//! Colors. The default is **Slate**: a cool near-black ground, filled tiles,
//! sky for Reeve and the keys, violet for the drafter, and green, amber and
//! red for what's verified, what needs you, and what failed. **Ink** (warm
//! charcoal, the ledger's) and **Brass** (deep navy, the original) remain.
//! **Light** is for light terminals, and **High contrast** keeps to the
//! terminal's own 16 colors with emphasis by weight, so it reads in mono
//! too. Everything degrades to 256, 16, or no color.
//!
//! The names are the shared list (`reeve_app::ui::THEMES`), and what a name
//! resolves to is decided there, for the window too ([`Theme::for_look`]
//! maps it here). On Omarchy, `auto` (the default) follows Omarchy's
//! current theme: its `colors.toml`, re-read while Reeve runs, so
//! `omarchy-theme-set` recolors Reeve too. Custom themes in
//! `~/.reeve/themes/<name>.toml` use the same keys, so any Omarchy theme's
//! `colors.toml` can be copied in as it is.

use ratatui::style::{Color, Modifier, Style};

/// How many colors the terminal can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    /// 24-bit.
    TrueColor,
    /// xterm 256.
    Ansi256,
    /// The terminal's own 16.
    Ansi16,
    /// None (`NO_COLOR`).
    Mono,
}

impl ColorMode {
    /// From the `[ui] colors` setting and the environment. `NO_COLOR` wins.
    pub fn detect(setting: &str, env: impl Fn(&str) -> Option<String>) -> Self {
        if env("NO_COLOR").is_some_and(|v| !v.is_empty()) {
            return Self::Mono;
        }
        match setting {
            "truecolor" | "24bit" => return Self::TrueColor,
            "256" => return Self::Ansi256,
            "16" => return Self::Ansi16,
            _ => {}
        }
        let colorterm = env("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        if colorterm.contains("truecolor") || colorterm.contains("24bit") {
            return Self::TrueColor;
        }
        let term = env("TERM").unwrap_or_default();
        if term.contains("256") || term.contains("kitty") || term.contains("alacritty") {
            Self::Ansi256
        } else if term.is_empty() || term == "dumb" {
            Self::Mono
        } else {
            Self::Ansi16
        }
    }
}

/// Every color the UI uses, by role.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// How colors are reduced.
    pub mode: ColorMode,
    /// Screen ground.
    pub bg: Color,
    /// Tile ground (lifted off the screen).
    pub panel: Color,
    /// Raised ground: the composer, a selected row, an approval.
    pub input: Color,
    /// Sunken ground: a detail card inside a tile.
    pub inset: Color,
    /// Resting borders.
    pub border: Color,
    /// The focused panel's border.
    pub border_hot: Color,
    /// Body text.
    pub fg: Color,
    /// Secondary text.
    pub dim: Color,
    /// Tertiary text, placeholders, empty bar cells.
    pub faint: Color,
    /// Reeve's own accent.
    pub brass: Color,
    /// Warm highlight.
    pub amber: Color,
    /// Third stop of the header gradient.
    pub copper: Color,
    /// Cool secondary.
    pub teal: Color,
    /// The drafter's color; the top of a chart's gradient.
    pub violet: Color,
    /// The user's speaker color.
    pub user: Color,
    /// Healthy / success.
    pub good: Color,
    /// Attention.
    pub warn: Color,
    /// Failure, T3, YOLO.
    pub bad: Color,
    /// Inline code.
    pub code: Color,
    /// Code block ground.
    pub code_bg: Color,
    /// Ground of an added diff row.
    pub add_bg: Color,
    /// Ground of a removed diff row.
    pub del_bg: Color,
    /// Emphasis by weight, not by color: pills and keys are bold, and
    /// secondary text is never dimmed (High contrast).
    pub bold: bool,
}

impl Theme {
    /// Brass, at full color.
    pub fn brass() -> Self {
        Self {
            mode: ColorMode::TrueColor,
            bg: rgb(0x0e1320),
            panel: rgb(0x121929),
            input: rgb(0x172033),
            inset: rgb(0x0b101b),
            border: rgb(0x263149),
            border_hot: rgb(0xc9a14e),
            fg: rgb(0xdce1ea),
            dim: rgb(0x8290a8),
            faint: rgb(0x46516a),
            brass: rgb(0xd6ab52),
            amber: rgb(0xf2b94b),
            copper: rgb(0xdd7a50),
            teal: rgb(0x4cc3b1),
            violet: rgb(0xb49be0),
            user: rgb(0x8db8ff),
            good: rgb(0x7fd18b),
            warn: rgb(0xf0a04b),
            bad: rgb(0xec5f6b),
            code: rgb(0xe8c78a),
            code_bg: rgb(0x1a2336),
            add_bg: rgb(0x14302b),
            del_bg: rgb(0x3a1c25),
            bold: false,
        }
    }

    /// Slate, at full color: the board's palette.
    pub fn slate() -> Self {
        Self {
            mode: ColorMode::TrueColor,
            bg: rgb(0x0b0e12),
            panel: rgb(0x131820),
            input: rgb(0x1a212b),
            inset: rgb(0x0f141a),
            border: rgb(0x222a35),
            border_hot: rgb(0x38bdf8),
            fg: rgb(0xe2e8f0),
            dim: rgb(0x8b98a9),
            faint: rgb(0x566273),
            brass: rgb(0x38bdf8),
            amber: rgb(0xfbbf24),
            copper: rgb(0xfb923c),
            teal: rgb(0x2dd4bf),
            violet: rgb(0xa78bfa),
            user: rgb(0xe2e8f0),
            good: rgb(0x4ade80),
            warn: rgb(0xfbbf24),
            bad: rgb(0xf87171),
            code: rgb(0x7dd3fc),
            code_bg: rgb(0x0f141a),
            add_bg: rgb(0x0f2a1a),
            del_bg: rgb(0x351a1a),
            bold: false,
        }
    }

    /// Ink, at full color: the ledger's palette.
    pub fn ink() -> Self {
        Self {
            mode: ColorMode::TrueColor,
            bg: rgb(0x151412),
            panel: rgb(0x1b1916),
            input: rgb(0x221f1a),
            inset: rgb(0x11100e),
            border: rgb(0x2d2a25),
            border_hot: rgb(0x4a3d22),
            fg: rgb(0xe9e4d8),
            dim: rgb(0x8b8578),
            faint: rgb(0x4f4a42),
            brass: rgb(0xd9a441),
            amber: rgb(0xe6b457),
            copper: rgb(0xd98a5c),
            teal: rgb(0x7fc4b8),
            violet: rgb(0xb7a2cf),
            user: rgb(0x8fa7c4),
            good: rgb(0xa3ba7c),
            warn: rgb(0xd9a441),
            bad: rgb(0xe5553b),
            code: rgb(0xe0c89a),
            code_bg: rgb(0x1d1b18),
            add_bg: rgb(0x1f2a1a),
            del_bg: rgb(0x2e1b17),
            bold: false,
        }
    }

    /// Light, at full color: dark slate text on a near-white ground, for
    /// light terminals.
    pub fn light() -> Self {
        Self {
            mode: ColorMode::TrueColor,
            bg: rgb(0xf8fafc),
            panel: rgb(0xffffff),
            input: rgb(0xeef2f7),
            inset: rgb(0xf1f5f9),
            border: rgb(0xcbd5e1),
            border_hot: rgb(0x0284c7),
            fg: rgb(0x0f172a),
            dim: rgb(0x475569),
            // The window's light --faint: AA (4.5:1) on every ground here.
            faint: rgb(0x556377),
            brass: rgb(0x0369a1),
            amber: rgb(0xad4f08),
            copper: rgb(0xc2410c),
            teal: rgb(0x0e6f67),
            violet: rgb(0x6d28d9),
            user: rgb(0x0f172a),
            good: rgb(0x166534),
            warn: rgb(0xa14a06),
            bad: rgb(0xb91c1c),
            code: rgb(0x075985),
            code_bg: rgb(0xf1f5f9),
            add_bg: rgb(0xdcfce7),
            del_bg: rgb(0xfee2e2),
            bold: false,
        }
    }

    /// High contrast: the terminal's own 16 colors at their strongest,
    /// nothing dimmed, and emphasis by weight, so it reads the same with
    /// no color at all.
    pub fn high_contrast() -> Self {
        Self {
            mode: ColorMode::Ansi16,
            bg: Color::Reset,
            panel: Color::Reset,
            input: Color::Reset,
            inset: Color::Reset,
            border: Color::Reset,
            border_hot: Color::LightYellow,
            fg: Color::Reset,
            dim: Color::Reset,
            faint: Color::Reset,
            brass: Color::LightYellow,
            amber: Color::LightYellow,
            copper: Color::LightRed,
            teal: Color::LightCyan,
            violet: Color::LightMagenta,
            user: Color::Reset,
            good: Color::LightGreen,
            warn: Color::LightYellow,
            bad: Color::LightRed,
            code: Color::LightCyan,
            code_bg: Color::Reset,
            add_bg: Color::Reset,
            del_bg: Color::Reset,
            bold: true,
        }
    }

    /// The terminal's own 16 colors.
    pub fn ansi16() -> Self {
        Self {
            mode: ColorMode::Ansi16,
            bg: Color::Reset,
            panel: Color::Reset,
            input: Color::Reset,
            inset: Color::Reset,
            border: Color::DarkGray,
            border_hot: Color::Yellow,
            fg: Color::Reset,
            dim: Color::Gray,
            faint: Color::DarkGray,
            brass: Color::Yellow,
            amber: Color::LightYellow,
            copper: Color::LightRed,
            teal: Color::Cyan,
            violet: Color::Magenta,
            user: Color::LightBlue,
            good: Color::Green,
            warn: Color::Yellow,
            bad: Color::Red,
            code: Color::Yellow,
            code_bg: Color::Reset,
            add_bg: Color::Reset,
            del_bg: Color::Reset,
            bold: false,
        }
    }

    /// A built-in theme by name, reduced for the terminal. Anything else
    /// (`auto` off Omarchy, a custom theme that isn't there) is Slate.
    pub fn named(name: &str, mode: ColorMode) -> Self {
        match name {
            "brass" => Self::brass(),
            "ink" => Self::ink(),
            "light" => Self::light(),
            "high-contrast" => Self::high_contrast(),
            _ => Self::slate(),
        }
        .degrade(mode)
    }

    /// What a theme name resolved to (`reeve_app::ui::resolve`), reduced
    /// for the terminal. `auto` with no Omarchy is Slate here: a terminal
    /// reports no reliable desktop scheme, so it can't follow one as the
    /// window does.
    pub fn for_look(look: &reeve_app::ui::Look, mode: ColorMode) -> Self {
        use reeve_app::ui::Look;
        match look {
            Look::Builtin(name) => Self::named(name, mode),
            Look::Palette(p) => Self::from_palette(&Palette(p.clone()))
                .map_or_else(|| Self::named("slate", mode), |t| t.degrade(mode)),
            Look::Auto => Self::named("slate", mode),
        }
    }

    /// From an Omarchy `colors.toml` palette. Needs at least `background` and
    /// `foreground`; anything else missing is mixed from those two.
    pub fn from_palette(p: &Palette) -> Option<Self> {
        let bg = p.get("background")?;
        let fg = p.get("foreground")?;
        let accent = p.get("accent").or(p.get("blue")).unwrap_or(fg);
        let either = |a: &str, b: &str, fallback: Color| p.get(a).or(p.get(b)).unwrap_or(fallback);
        let inset = either("dark_background", "darker_background", blend(bg, fg, 0.03));
        Some(Self {
            mode: ColorMode::TrueColor,
            bg,
            panel: p.get("lighter_background").unwrap_or(blend(bg, fg, 0.06)),
            input: p.get("selection").unwrap_or(blend(bg, fg, 0.12)),
            inset,
            border: p.get("muted").unwrap_or(blend(bg, fg, 0.2)),
            border_hot: accent,
            fg,
            dim: blend(fg, bg, 0.3),
            faint: p.get("dark_foreground").unwrap_or(blend(fg, bg, 0.55)),
            brass: accent,
            amber: p.get("yellow").unwrap_or(accent),
            copper: either("orange", "bright_yellow", accent),
            teal: p.get("cyan").unwrap_or(accent),
            violet: p.get("magenta").unwrap_or(accent),
            user: p.get("bright_foreground").unwrap_or(fg),
            good: p.get("green").unwrap_or(fg),
            warn: p.get("yellow").unwrap_or(fg),
            bad: p.get("red").unwrap_or(fg),
            code: either("bright_cyan", "cyan", accent),
            code_bg: inset,
            add_bg: blend(bg, p.get("green").unwrap_or(fg), 0.16),
            del_bg: blend(bg, p.get("red").unwrap_or(fg), 0.16),
            bold: false,
        })
    }

    /// Reduce to what the terminal can show. High contrast is the 16
    /// colors already: only no-color takes them away (the weight stays).
    pub fn degrade(self, mode: ColorMode) -> Self {
        if self.bold && mode != ColorMode::Mono {
            return self;
        }
        match mode {
            ColorMode::TrueColor => self,
            ColorMode::Ansi256 => Self {
                mode,
                ..self.map(quantize_256)
            },
            ColorMode::Ansi16 => Self::ansi16(),
            ColorMode::Mono => Self {
                mode,
                ..self.map(|_| Color::Reset)
            },
        }
    }

    fn map(self, f: impl Fn(Color) -> Color) -> Self {
        Self {
            mode: self.mode,
            bg: f(self.bg),
            panel: f(self.panel),
            input: f(self.input),
            inset: f(self.inset),
            border: f(self.border),
            border_hot: f(self.border_hot),
            fg: f(self.fg),
            dim: f(self.dim),
            faint: f(self.faint),
            brass: f(self.brass),
            amber: f(self.amber),
            copper: f(self.copper),
            teal: f(self.teal),
            violet: f(self.violet),
            user: f(self.user),
            good: f(self.good),
            warn: f(self.warn),
            bad: f(self.bad),
            code: f(self.code),
            code_bg: f(self.code_bg),
            add_bg: f(self.add_bg),
            del_bg: f(self.del_bg),
            bold: self.bold,
        }
    }

    /// Blend two theme colors at `t` (0–1). Below truecolor, the nearer end.
    pub fn mix(&self, a: Color, b: Color, t: f32) -> Color {
        match (self.mode, a, b) {
            (ColorMode::TrueColor, Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
                let t = t.clamp(0.0, 1.0);
                let l =
                    |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
                Color::Rgb(l(r1, r2), l(g1, g2), l(b1, b2))
            }
            _ if t < 0.5 => a,
            _ => b,
        }
    }

    /// A color along a multi-stop gradient.
    pub fn gradient(&self, stops: &[Color], t: f32) -> Color {
        match stops.len() {
            0 => self.fg,
            1 => stops[0],
            n => {
                let t = t.clamp(0.0, 1.0) * (n - 1) as f32;
                let i = (t.floor() as usize).min(n - 2);
                self.mix(stops[i], stops[i + 1], t - i as f32)
            }
        }
    }

    /// Level color: teal when calm, amber when busy, red when full.
    pub fn level(&self, ratio: f64) -> Color {
        if ratio >= 0.9 {
            self.bad
        } else if ratio >= 0.75 {
            self.warn
        } else {
            self.teal
        }
    }

    /// A faint wash of `c` over the ground: a pill's or a highlight's
    /// background. Without truecolor, the ground itself.
    pub fn tint(&self, c: Color) -> Color {
        match self.mode {
            ColorMode::TrueColor => self.mix(self.bg, c, 0.16),
            _ => self.bg,
        }
    }

    /// `c` on its own tint: a pill. Bold too, where emphasis is weight.
    pub fn pill(&self, c: Color) -> Style {
        let s = Style::default().fg(c).bg(self.tint(c));
        if self.bold {
            s.add_modifier(Modifier::BOLD)
        } else {
            s
        }
    }

    /// Text on a solid fill of `c`: a lit tab, a tier badge, an open tile's
    /// key. On a drawn ground that's the ground's color. Where the ground is
    /// the terminal's own (`Reset`: high contrast, the 16 colors), its
    /// default text color could be anything, often light on a bright fill,
    /// so the ink is black or white, whichever reads on `c`. With no color
    /// at all, reverse video marks it.
    pub fn fill(&self, c: Color) -> Style {
        if c == Color::Reset {
            return Style::default().add_modifier(Modifier::REVERSED);
        }
        let ink = if self.bg == Color::Reset {
            ink_on(c)
        } else {
            self.bg
        };
        Style::default().fg(ink).bg(c)
    }

    /// A key, as the hints show it: accent on its tint, bold.
    pub fn key(&self) -> Style {
        self.pill(self.brass).add_modifier(Modifier::BOLD)
    }

    /// Whether tiles can be drawn as filled surfaces (else they get borders).
    pub fn filled(&self) -> bool {
        matches!(self.mode, ColorMode::TrueColor | ColorMode::Ansi256) && self.panel != self.bg
    }

    /// A risk tier's color: slate, teal, amber, red.
    pub fn tier(&self, tier: reeve_core::policy::Tier) -> Color {
        use reeve_core::policy::Tier;
        match tier {
            Tier::T0 => self.dim,
            Tier::T1 => self.teal,
            Tier::T2 => self.amber,
            Tier::T3 => self.bad,
        }
    }

    /// Plain text on the panel ground.
    pub fn text(&self) -> Style {
        Style::default().fg(self.fg)
    }

    /// Secondary text.
    pub fn muted(&self) -> Style {
        Style::default().fg(self.dim)
    }

    /// Tertiary text.
    pub fn ghost(&self) -> Style {
        Style::default().fg(self.faint)
    }

    /// Bold accent.
    pub fn accent(&self) -> Style {
        Style::default().fg(self.brass).add_modifier(Modifier::BOLD)
    }
}

/// Black or white, whichever reads better on the 16-color `c` (xterm's
/// values): black on the bright ones, white on the dark ones.
fn ink_on(c: Color) -> Color {
    match c {
        Color::Black | Color::Red | Color::Blue | Color::Magenta | Color::LightBlue => Color::White,
        Color::Rgb(r, g, b) if luminance((r, g, b)) < 0.18 => Color::White,
        _ => Color::Black,
    }
}

/// WCAG relative luminance of an sRGB color.
fn luminance((r, g, b): (u8, u8, u8)) -> f64 {
    let ch = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
}

/// Two colors blended at `t` (0–1), at full color.
fn blend(a: Color, b: Color, t: f32) -> Color {
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let l = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
            Color::Rgb(l(r1, r2), l(g1, g2), l(b1, b2))
        }
        _ if t < 0.5 => a,
        _ => b,
    }
}

/// A theme's named colors (Omarchy's `colors.toml`, which custom themes
/// use too), as read by the shared [`reeve_app::ui::Palette`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Palette(pub reeve_app::ui::Palette);

impl Palette {
    /// Read `colors.toml`.
    pub fn parse(text: &str) -> Self {
        Self(reeve_app::ui::Palette::parse(text))
    }

    /// One color by its key.
    pub fn get(&self, key: &str) -> Option<Color> {
        self.0.get(key).map(rgb)
    }
}

fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Nearest color in the xterm 6×6×6 cube or gray ramp.
fn quantize_256(c: Color) -> Color {
    let Color::Rgb(r, g, b) = c else { return c };
    let cube = |v: u8| -> u8 {
        if v < 48 {
            0
        } else if v < 115 {
            1
        } else {
            (v - 35) / 40
        }
    };
    let (cr, cg, cb) = (cube(r), cube(g), cube(b));
    let level = |i: u8| if i == 0 { 0 } else { 55 + 40 * i };
    let cube_rgb = (level(cr), level(cg), level(cb));
    let avg = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
    let gray_i = if avg > 238 {
        23
    } else {
        avg.saturating_sub(3) / 10
    } as u8;
    let gray_v = 8 + 10 * gray_i;
    let dist = |(x, y, z): (u8, u8, u8)| {
        let d = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        d(x, r) + d(y, g) + d(z, b)
    };
    if dist((gray_v, gray_v, gray_v)) < dist(cube_rgb) {
        Color::Indexed(232 + gray_i)
    } else {
        Color::Indexed(16 + 36 * cr + 6 * cg + cb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_color_wins() {
        let env = |k: &str| match k {
            "NO_COLOR" => Some("1".to_string()),
            "COLORTERM" => Some("truecolor".to_string()),
            _ => None,
        };
        assert_eq!(ColorMode::detect("truecolor", env), ColorMode::Mono);
    }

    #[test]
    fn detects_truecolor_and_falls_back() {
        let tc = |k: &str| (k == "COLORTERM").then(|| "truecolor".to_string());
        assert_eq!(ColorMode::detect("auto", tc), ColorMode::TrueColor);
        let xterm = |k: &str| (k == "TERM").then(|| "xterm-256color".to_string());
        assert_eq!(ColorMode::detect("auto", xterm), ColorMode::Ansi256);
        assert_eq!(ColorMode::detect("16", tc), ColorMode::Ansi16);
    }

    const TOKYO_NIGHT: &str = r##"mode = "dark"

accent = "#7aa2f7"
selection = "#292e42"
muted = "#414868"

background = "#1a1b26"
dark_background = "#13141c"
lighter_background = "#24283b"

foreground = "#a9b1d6"   # a comment after a value
dark_foreground = "#565f89"
bright_foreground = "#c0caf5"

red = "#f7768e"
yellow = "#e0af68"
orange = "#eb927b"
green = "#9ece6a"
cyan = "#449dab"
magenta = "#ad8ee6"
bright_cyan = "#0db9d7"
"##;

    const LATTE: &str = r##"mode = "light"
accent = "#1e66f5"
background = "#eff1f5"
foreground = "#4c4f69"
red = "#d20f39"
green = "#40a02b"
"##;

    #[test]
    fn an_omarchy_palette_becomes_a_theme() {
        let p = Palette::parse(TOKYO_NIGHT);
        assert_eq!(p.get("foreground"), Some(rgb(0xa9b1d6)));
        assert_eq!(p.get("mode"), None, "not a color");
        let t = Theme::from_palette(&p).unwrap();
        assert_eq!(
            (t.bg, t.fg, t.brass),
            (rgb(0x1a1b26), rgb(0xa9b1d6), rgb(0x7aa2f7))
        );
        assert_eq!(
            (t.panel, t.input, t.border),
            (rgb(0x24283b), rgb(0x292e42), rgb(0x414868))
        );
        assert_eq!(
            (t.good, t.warn, t.bad, t.copper),
            (rgb(0x9ece6a), rgb(0xe0af68), rgb(0xf7768e), rgb(0xeb927b))
        );
        assert_eq!(t.code, rgb(0x0db9d7));

        // A light theme with only a few keys: the rest is mixed, light.
        let l = Theme::from_palette(&Palette::parse(LATTE)).unwrap();
        assert_eq!(
            (l.bg, l.fg, l.good),
            (rgb(0xeff1f5), rgb(0x4c4f69), rgb(0x40a02b))
        );
        let Color::Rgb(r, ..) = l.panel else { panic!() };
        assert!(r > 0xd0, "the panel stays light: {:?}", l.panel);

        assert!(Theme::from_palette(&Palette::parse("accent = \"#ffffff\"")).is_none());
    }

    #[test]
    fn each_look_becomes_a_theme() {
        use reeve_app::ui::Look;
        let tc = ColorMode::TrueColor;
        assert_eq!(
            Theme::for_look(&Look::Auto, tc),
            Theme::slate(),
            "not Omarchy: slate"
        );
        assert_eq!(Theme::for_look(&Look::Builtin("light"), tc), Theme::light());
        assert_eq!(
            Theme::for_look(&Look::Builtin("ink"), ColorMode::Ansi16),
            Theme::named("ink", ColorMode::Ansi16)
        );
        let tokyo = Look::Palette(reeve_app::ui::Palette::parse(TOKYO_NIGHT));
        assert_eq!(Theme::for_look(&tokyo, tc).bg, rgb(0x1a1b26));
        assert!(!matches!(
            Theme::for_look(&tokyo, ColorMode::Ansi256).bg,
            Color::Rgb(..)
        ));
        // Every name on the shared list is a theme here.
        for t in reeve_app::ui::BUILTIN {
            let _ = Theme::for_look(&Look::Builtin(t), tc);
        }
        assert_eq!(Theme::named("high-contrast", tc), Theme::high_contrast());
    }

    #[test]
    fn high_contrast_is_bold_over_the_16_colors_and_reads_in_mono() {
        let hc = Theme::high_contrast();
        for mode in [ColorMode::TrueColor, ColorMode::Ansi256, ColorMode::Ansi16] {
            assert_eq!(hc.degrade(mode), hc, "{mode:?}: already the 16 colors");
        }
        // No gray: secondary text is as strong as body text.
        assert_eq!(
            (hc.dim, hc.faint, hc.border),
            (Color::Reset, Color::Reset, Color::Reset)
        );
        let mono = hc.degrade(ColorMode::Mono);
        assert!(mono.bold, "weight survives no-color");
        let pill = mono.pill(mono.bad);
        assert!(pill.add_modifier.contains(Modifier::BOLD));
        assert_eq!(pill.fg, Some(Color::Reset));
        assert!(
            !Theme::slate()
                .pill(Theme::slate().bad)
                .add_modifier
                .contains(Modifier::BOLD)
        );
    }

    /// xterm's values for the 16 colors.
    fn xterm(c: Color) -> (u8, u8, u8) {
        match c {
            Color::Black => (0, 0, 0),
            Color::Red => (0xcd, 0, 0),
            Color::Green => (0, 0xcd, 0),
            Color::Yellow => (0xcd, 0xcd, 0),
            Color::Blue => (0, 0, 0xee),
            Color::Magenta => (0xcd, 0, 0xcd),
            Color::Cyan => (0, 0xcd, 0xcd),
            Color::Gray => (0xe5, 0xe5, 0xe5),
            Color::DarkGray => (0x7f, 0x7f, 0x7f),
            Color::LightRed => (0xff, 0, 0),
            Color::LightGreen => (0, 0xff, 0),
            Color::LightYellow => (0xff, 0xff, 0),
            Color::LightBlue => (0x5c, 0x5c, 0xff),
            Color::LightMagenta => (0xff, 0, 0xff),
            Color::LightCyan => (0, 0xff, 0xff),
            Color::White => (0xff, 0xff, 0xff),
            Color::Rgb(r, g, b) => (r, g, b),
            c => panic!("{c:?}"),
        }
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let (x, y) = (luminance(xterm(a)), luminance(xterm(b)));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn a_fill_on_the_terminals_ground_has_its_own_ink() {
        use reeve_core::policy::Tier;
        // On the terminal's own ground its default text color is unknown
        // (light, on a dark terminal), so the lit tab, the tier badges and
        // the open tile's key carry black or white ink that reads on the fill.
        for t in [Theme::high_contrast(), Theme::ansi16()] {
            let fills = [
                t.brass,
                t.tier(Tier::T1),
                t.tier(Tier::T2),
                t.tier(Tier::T3),
                t.bad,
                t.warn,
                t.good,
                t.teal,
            ];
            for c in fills {
                let s = t.fill(c);
                assert_eq!(s.bg, Some(c));
                let ink = s.fg.expect("an ink of its own");
                assert!(matches!(ink, Color::Black | Color::White), "{c:?}");
                assert!(
                    contrast(ink, c) >= 4.5,
                    "{ink:?} on {c:?}: {:.2}:1",
                    contrast(ink, c)
                );
            }
        }
        // T0 in high contrast is body text, the terminal's own: reversed.
        let hc = Theme::high_contrast();
        assert!(
            hc.fill(hc.tier(Tier::T0))
                .add_modifier
                .contains(Modifier::REVERSED)
        );
        // In mono every fill is the terminal's: reverse video marks it.
        let mono = Theme::high_contrast().degrade(ColorMode::Mono);
        let s = mono.fill(mono.brass);
        assert!(s.add_modifier.contains(Modifier::REVERSED), "{s:?}");
        // A drawn ground keeps its own color as the ink.
        let slate = Theme::slate();
        assert_eq!(slate.fill(slate.brass).fg, Some(slate.bg));
    }

    #[test]
    fn light_text_passes_aa_on_every_ground() {
        let l = Theme::light();
        for g in [l.bg, l.panel, l.input, l.inset, l.code_bg] {
            for c in [
                l.fg, l.dim, l.faint, l.brass, l.amber, l.copper, l.teal, l.violet, l.good, l.warn,
                l.bad, l.code,
            ] {
                assert!(
                    contrast(c, g) >= 4.5,
                    "{c:?} on {g:?}: {:.2}:1",
                    contrast(c, g)
                );
            }
        }
    }

    #[test]
    fn light_is_dark_on_light() {
        let l = Theme::light();
        let lum = |c: Color| match c {
            Color::Rgb(r, g, b) => u32::from(r) + u32::from(g) + u32::from(b),
            _ => panic!("{c:?}"),
        };
        assert!(lum(l.bg) > 700 && lum(l.panel) > 700);
        assert!(lum(l.fg) < 150 && lum(l.dim) < lum(l.faint));
        assert!(l.filled(), "tiles fill at full color");
    }

    #[test]
    fn degraded_themes_hold_no_rgb() {
        for mode in [ColorMode::Ansi256, ColorMode::Ansi16, ColorMode::Mono] {
            for t in [Theme::slate(), Theme::ink(), Theme::brass(), Theme::light()] {
                let t = t.degrade(mode);
                assert!(!matches!(t.brass, Color::Rgb(..)), "{mode:?}");
                assert!(!matches!(t.tint(t.bad), Color::Rgb(..)), "{mode:?}");
            }
        }
    }

    #[test]
    fn slate_is_the_default_and_tiles_fill_only_with_color() {
        assert_eq!(Theme::named("", ColorMode::TrueColor), Theme::slate());
        assert_eq!(Theme::named("ink", ColorMode::TrueColor), Theme::ink());
        assert!(Theme::slate().filled());
        assert!(!Theme::slate().degrade(ColorMode::Ansi16).filled());
        assert!(!Theme::slate().degrade(ColorMode::Mono).filled());
    }

    #[test]
    fn gradients_hit_their_stops() {
        let t = Theme::brass();
        assert_eq!(t.gradient(&[t.brass, t.teal], 0.0), t.brass);
        assert_eq!(t.gradient(&[t.brass, t.teal], 1.0), t.teal);
    }
}
