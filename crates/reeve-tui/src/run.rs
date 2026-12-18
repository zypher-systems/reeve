//! The terminal loop: take the terminal, draw the shared state each frame,
//! and hand keys, pastes and clicks to the shared controller
//! (`reeve_app::App`), which owns everything they mean.

use std::io::{self, Stdout};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crossterm::ExecutableCommand;
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyEventKind, MouseEventKind,
};
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use reeve_app::key::{KeyCode, KeyEvent, KeyModifiers};
use reeve_app::{App, UiMsg};
use reeve_core::config::Config;
use reeve_observer::Sampler;

use crate::draw::draw;
use crate::mouse::Mouse;
use crate::theme::{ColorMode, Theme};
use crate::view::View;

type Term = Terminal<CrosstermBackend<Stdout>>;

/// Run the TUI until the user quits.
pub fn run(cfg: Config, home: PathBuf) -> io::Result<()> {
    let mode = ColorMode::detect(&cfg.ui.colors, |k| std::env::var(k).ok());
    let mut theme_source = crate::theme::ThemeSource::new(
        &cfg.ui.theme,
        mode,
        &home,
        reeve_core::update::user_home().as_deref(),
    );
    let mut theme = theme_source
        .changed()
        .unwrap_or_else(|| Theme::named(&cfg.ui.theme, mode));
    let (mut app, mut view, ui_rx) = App::start(cfg, home, "tui").map_err(io::Error::other)?;

    let mouse = app.cfg.ui.mouse;
    let mut term = setup(mouse)?;
    let result = event_loop(
        &mut term,
        &mut view,
        &mut theme,
        &mut theme_source,
        &ui_rx,
        &mut app,
    );
    restore(mouse);
    result
}

fn setup(mouse: bool) -> io::Result<Term> {
    // Put the terminal back even if something panics mid-frame.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore(true);
        hook(info);
    }));
    enter(mouse)?;
    let mut term = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    term.clear()?;
    Ok(term)
}

/// Take the terminal: raw mode, alternate screen, paste, mouse.
fn enter(mouse: bool) -> io::Result<()> {
    enable_raw_mode()?;
    modes_on(&mut io::stdout(), mouse)
}

/// The alternate screen, paste, and the mouse only when `[ui] mouse` is on.
pub(crate) fn modes_on(out: &mut impl io::Write, mouse: bool) -> io::Result<()> {
    out.execute(EnterAlternateScreen)?;
    out.execute(EnableBracketedPaste)?;
    if mouse {
        let _ = out.execute(EnableMouseCapture);
    }
    Ok(())
}

fn restore(mouse: bool) {
    modes_off(&mut io::stdout(), mouse);
    let _ = disable_raw_mode();
    let _ = io::stdout().execute(crossterm::cursor::Show);
}

/// Undo [`modes_on`].
pub(crate) fn modes_off(out: &mut impl io::Write, mouse: bool) {
    if mouse {
        let _ = out.execute(DisableMouseCapture);
    }
    let _ = out.execute(DisableBracketedPaste);
    let _ = out.execute(LeaveAlternateScreen);
}

fn event_loop(
    term: &mut Term,
    view: &mut View,
    theme: &mut Theme,
    theme_source: &mut crate::theme::ThemeSource,
    ui_rx: &Receiver<UiMsg>,
    app: &mut App,
) -> io::Result<()> {
    let mut sampler = Sampler::new();
    view.sample(sampler.sample());
    let mut last_sample = Instant::now();
    let tick = Duration::from_millis(50);
    loop {
        while let Ok(msg) = ui_rx.try_recv() {
            app.receive(view, msg);
        }
        if last_sample.elapsed() >= Duration::from_secs(1) {
            view.sample(sampler.sample());
            last_sample = Instant::now();
            // A few small files: cheap enough every second.
            app.poll_observer(view);
            app.refresh_board(view);
            // /settings shows what's saved now (config.toml edited, or
            // `reeve tray off` run, since it opened).
            if view
                .overlays
                .iter()
                .any(|o| matches!(o, reeve_app::overlay::Overlay::Settings(_)))
            {
                app.reload_settings(view);
            }
            // omarchy-theme-set, or an edited theme file.
            if let Some(t) = theme_source.changed() {
                *theme = t;
            }
        }
        if std::mem::take(&mut view.redraw) {
            term.clear()?;
        }
        term.draw(|f| draw(f, view, theme))?;
        // A resize the pager hadn't seen: fitted to the new size, drawn again.
        if crate::pager::refit(view) {
            term.draw(|f| draw(f, view, theme))?;
        }
        view.frame = view.frame.wrapping_add(1);

        if event::poll(tick)? {
            // Drain everything queued so a paste or key repeat lands at once.
            loop {
                match event::read()? {
                    Event::Key(k) if k.kind != KeyEventKind::Release => app.on_key(view, key(k)),
                    // Where the keys go: see `App::on_paste`.
                    Event::Paste(s) => app.on_paste(view, &s),
                    // Clicks and the wheel, on the last frame's map.
                    Event::Mouse(m) => {
                        let what = match m.kind {
                            MouseEventKind::Down(event::MouseButton::Left) => Some(Mouse::Click),
                            MouseEventKind::ScrollUp => Some(Mouse::WheelUp),
                            MouseEventKind::ScrollDown => Some(Mouse::WheelDown),
                            _ => None,
                        };
                        if let Some(what) = what {
                            crate::mouse::on_mouse(app, view, what, m.column, m.row);
                        }
                    }
                    _ => {}
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        // "Copy the target": OSC 52, and the text stays on screen for
        // terminals that block it.
        if let Some(text) = view.copy.take() {
            let _ = crate::mouse::osc52(&mut io::stdout(), &text);
        }
        // `$EDITOR` gets the terminal, on a copy; the copy is saved only
        // over what was opened (see `crate::edit`).
        while crate::edit::wanted(view) {
            restore(app.cfg.ui.mouse);
            crate::edit::edit(
                app,
                view,
                &mut crate::edit::run_editor,
                &mut crate::edit::ask_terminal,
            );
            enter(app.cfg.ui.mouse)?;
            term.clear()?;
        }
        if view.quit {
            return Ok(());
        }
    }
}

/// A crossterm key as the shared controller takes it.
fn key(k: crossterm::event::KeyEvent) -> KeyEvent {
    use crossterm::event::KeyCode as C;
    use crossterm::event::KeyModifiers as M;
    let code = match k.code {
        C::Char(c) => KeyCode::Char(c),
        C::F(n) => KeyCode::F(n),
        C::Enter => KeyCode::Enter,
        C::Esc => KeyCode::Esc,
        C::Tab => KeyCode::Tab,
        C::BackTab => KeyCode::BackTab,
        C::Backspace => KeyCode::Backspace,
        C::Delete => KeyCode::Delete,
        C::Insert => KeyCode::Insert,
        C::Left => KeyCode::Left,
        C::Right => KeyCode::Right,
        C::Up => KeyCode::Up,
        C::Down => KeyCode::Down,
        C::Home => KeyCode::Home,
        C::End => KeyCode::End,
        C::PageUp => KeyCode::PageUp,
        C::PageDown => KeyCode::PageDown,
        _ => KeyCode::Null,
    };
    let mut modifiers = KeyModifiers::NONE;
    if k.modifiers.contains(M::SHIFT) {
        modifiers |= KeyModifiers::SHIFT;
    }
    if k.modifiers.contains(M::CONTROL) {
        modifiers |= KeyModifiers::CONTROL;
    }
    if k.modifiers.contains(M::ALT) {
        modifiers |= KeyModifiers::ALT;
    }
    KeyEvent::new(code, modifiers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode as C, KeyModifiers as M};

    #[test]
    fn crossterm_keys_reach_the_controller_unchanged() {
        let k = key(crossterm::event::KeyEvent::new(
            C::Char('s'),
            M::CONTROL | M::SHIFT,
        ));
        assert_eq!(k.code, KeyCode::Char('s'));
        assert!(
            k.modifiers
                .contains(KeyModifiers::CONTROL | KeyModifiers::SHIFT)
        );
        assert!(!k.modifiers.contains(KeyModifiers::ALT));
        assert_eq!(key(C::F(3).into()).code, KeyCode::F(3));
        assert_eq!(key(C::BackTab.into()).code, KeyCode::BackTab);
        assert_eq!(key(C::CapsLock.into()).code, KeyCode::Null);
    }
}
