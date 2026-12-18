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
use crate::theme::{ColorMode, Theme};
use crate::view::{Screen, Speaker, View};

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
    let mut out = io::stdout();
    out.execute(EnterAlternateScreen)?;
    out.execute(EnableBracketedPaste)?;
    if mouse {
        let _ = out.execute(EnableMouseCapture);
    }
    Ok(())
}

fn restore(mouse: bool) {
    let mut out = io::stdout();
    if mouse {
        let _ = out.execute(DisableMouseCapture);
    }
    let _ = out.execute(DisableBracketedPaste);
    let _ = out.execute(LeaveAlternateScreen);
    let _ = disable_raw_mode();
    let _ = out.execute(crossterm::cursor::Show);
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
            // omarchy-theme-set, or an edited theme file.
            if let Some(t) = theme_source.changed() {
                *theme = t;
            }
        }
        if std::mem::take(&mut view.redraw) {
            term.clear()?;
        }
        term.draw(|f| draw(f, view, theme))?;
        view.frame = view.frame.wrapping_add(1);

        if event::poll(tick)? {
            // Drain everything queued so a paste or key repeat lands at once.
            loop {
                match event::read()? {
                    Event::Key(k) if k.kind != KeyEventKind::Release => app.on_key(view, key(k)),
                    Event::Paste(s) => {
                        let s = s.replace("\r\n", "\n").replace('\r', "\n");
                        match view.overlays.last_mut() {
                            Some(o) => o.on_paste(&s),
                            None => view.insert(&s),
                        }
                    }
                    Event::Mouse(m) if view.overlays.iter().all(|o| o.tile().is_some()) => {
                        let chat = view.screen() == Screen::Chat;
                        match m.kind {
                            MouseEventKind::Down(event::MouseButton::Left) => {
                                let size = term.size()?;
                                let area =
                                    ratatui::layout::Rect::new(0, 0, size.width, size.height);
                                if let Some(tile) = crate::draw::click(area, view, m.column, m.row)
                                {
                                    app.open_tile(view, tile);
                                }
                            }
                            MouseEventKind::ScrollUp if chat => view.scroll += 3,
                            MouseEventKind::ScrollDown if chat => {
                                view.scroll = view.scroll.saturating_sub(3);
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        if let Some(path) = view.edit_file.take() {
            let before = std::fs::read(&path).ok();
            restore(app.cfg.ui.mouse);
            let editor = std::env::var("VISUAL")
                .or_else(|_| std::env::var("EDITOR"))
                .unwrap_or_else(|_| "nano".into());
            let status = std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("{editor} \"$1\""))
                .arg("sh")
                .arg(&path)
                .status();
            enter(app.cfg.ui.mouse)?;
            term.clear()?;
            match status {
                Ok(_) if path.starts_with(reeve_core::skills::Skills::new(&app.home).dir()) => {
                    app.skill_edited(view, &path, before);
                }
                Ok(_) => app.order_edited(view, &path, before),
                Err(e) => view.push(Speaker::Error, format!("couldn't run {editor}: {e}")),
            }
        }
        // An id that isn't one file name opens nothing (and is said so).
        let edit =
            view.edit_request
                .take()
                .and_then(|(layer, id)| match app.memory.path(layer, &id) {
                    Ok(path) => Some((layer, id, path)),
                    Err(e) => {
                        app.memory_note(view, Err(e.to_string()));
                        None
                    }
                });
        if let Some((layer, id, path)) = edit {
            let before = std::fs::read_to_string(&path).ok();
            restore(app.cfg.ui.mouse);
            let editor = std::env::var("VISUAL")
                .or_else(|_| std::env::var("EDITOR"))
                .unwrap_or_else(|_| "nano".into());
            let status = std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("{editor} \"$1\""))
                .arg("sh")
                .arg(&path)
                .status();
            enter(app.cfg.ui.mouse)?;
            term.clear()?;
            match status {
                Ok(_) => app.edited(view, layer, &id, before),
                Err(e) => view.push(Speaker::Error, format!("couldn't run {editor}: {e}")),
            }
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
