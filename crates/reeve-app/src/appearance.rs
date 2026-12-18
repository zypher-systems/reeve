//! `/settings`'s Appearance section (`/appearance` opens it): the theme picker, previewed
//! live as the pick moves, and the mouse and animate toggles. Pure state
//! and keys; saving comes back as an [`Action`] for the controller, which
//! checks a theme with [`crate::ui::validate_theme`], as the window's does.

use crate::key::{KeyCode, KeyEvent};
use crate::overlay::Action;
use crate::ui::{Appearance, Choice};

/// The Appearance panel.
#[derive(Debug, Clone, PartialEq)]
pub struct AppearancePanel {
    /// The picker's rows.
    pub choices: Vec<Choice>,
    /// The row picked: a theme, then [`Self::mouse_row`] and
    /// [`Self::animate_row`].
    pub sel: usize,
    /// The theme in use.
    pub saved: usize,
    /// `[ui] mouse`.
    pub mouse: bool,
    /// `[ui] animate`.
    pub animate: bool,
    /// Why the theme in use isn't what it says (see [`Appearance::note`]).
    pub fallback: Option<String>,
    /// Last result.
    pub note: Option<Result<String, String>>,
}

impl AppearancePanel {
    /// Opened on what's in use, with its row picked.
    pub fn new(a: &Appearance) -> Self {
        let saved = a.chosen();
        Self {
            choices: a.choices.clone(),
            sel: saved,
            saved,
            mouse: a.mouse,
            animate: a.animate,
            fallback: a.note.clone(),
            note: None,
        }
    }

    /// Back in step with what's in use, after a save; the pick stays.
    pub fn refresh(&mut self, a: &Appearance) {
        self.choices = a.choices.clone();
        self.saved = a.chosen();
        self.mouse = a.mouse;
        self.animate = a.animate;
        self.fallback = a.note.clone();
        self.sel = self.sel.min(self.rows() - 1);
    }

    /// The mouse toggle's row.
    pub fn mouse_row(&self) -> usize {
        self.choices.len()
    }

    /// The animate toggle's row.
    pub fn animate_row(&self) -> usize {
        self.choices.len() + 1
    }

    /// Rows in all.
    pub fn rows(&self) -> usize {
        self.choices.len() + 2
    }

    /// The theme to show while the panel is open: the one picked, so the
    /// screen previews it; on a toggle row, the one in use.
    pub fn preview(&self) -> Option<&Choice> {
        self.choices
            .get(self.sel)
            .or_else(|| self.choices.get(self.saved))
    }

    /// Enter on row `sel`: save the theme, or flip a toggle.
    fn enter(&self) -> Action {
        if self.sel == self.mouse_row() {
            Action::SetMouse(!self.mouse)
        } else if self.sel == self.animate_row() {
            Action::SetAnimate(!self.animate)
        } else {
            self.choices
                .get(self.sel)
                .map_or(Action::None, |c| Action::SetTheme(c.id.clone()))
        }
    }

    pub(crate) fn on_key(&mut self, k: KeyEvent) -> Action {
        let last = self.rows() - 1;
        match k.code {
            KeyCode::Down | KeyCode::Char('j') => self.sel = (self.sel + 1).min(last),
            KeyCode::Up | KeyCode::Char('k') => self.sel = self.sel.saturating_sub(1),
            KeyCode::Home | KeyCode::Char('g') => self.sel = 0,
            KeyCode::End | KeyCode::Char('G') => self.sel = last,
            KeyCode::Enter | KeyCode::Char(' ') => return self.enter(),
            KeyCode::Char('m') => return Action::SetMouse(!self.mouse),
            KeyCode::Char('a') => return Action::SetAnimate(!self.animate),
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

    #[test]
    fn the_pick_previews_and_enter_saves() {
        let a = Appearance {
            theme: "ink".into(),
            ..Appearance::default()
        };
        let mut p = AppearancePanel::new(&a);
        assert_eq!(p.sel, 2, "opens on the theme in use");
        assert_eq!(p.preview().map(|c| c.id.as_str()), Some("ink"));
        p.on_key(key(KeyCode::Down));
        p.on_key(key(KeyCode::Down));
        assert_eq!(p.preview().map(|c| c.id.as_str()), Some("light"));
        assert_eq!(
            p.on_key(key(KeyCode::Enter)),
            Action::SetTheme("light".into())
        );

        // Past the themes: the toggles, and the preview goes back to the
        // theme in use.
        p.on_key(key(KeyCode::End));
        assert_eq!(p.sel, p.animate_row());
        assert_eq!(p.preview().map(|c| c.id.as_str()), Some("ink"));
        assert_eq!(p.on_key(key(KeyCode::Enter)), Action::SetAnimate(false));
        p.on_key(key(KeyCode::Up));
        assert_eq!(p.on_key(key(KeyCode::Char(' '))), Action::SetMouse(false));
        assert_eq!(p.on_key(key(KeyCode::Char('a'))), Action::SetAnimate(false));
        p.on_key(key(KeyCode::Down));
        p.on_key(key(KeyCode::Down));
        assert_eq!(p.sel, p.animate_row(), "stops at the last row");
    }
}
