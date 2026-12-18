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
use crate::view::{Screen, View};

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
                    // Where the keys go: see `App::on_paste`.
                    Event::Paste(s) => app.on_paste(view, &s),
                    Event::Mouse(m) => {
                        let size = term.size()?;
                        let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                        if let Some(tile) = mouse(view, area, m.kind, m.column, m.row) {
                            app.open_tile(view, tile);
                        }
                    }
                    _ => {}
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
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

/// What the mouse does: the wheel scrolls, a click may land on a tile
/// (returned, for the controller to open). The pager is over everything:
/// its wheel scrolls it, and clicks under it do nothing.
fn mouse(
    view: &mut View,
    area: ratatui::layout::Rect,
    kind: MouseEventKind,
    column: u16,
    row: u16,
) -> Option<crate::view::Tile> {
    if let Some(p) = view.pager.as_mut() {
        match kind {
            MouseEventKind::ScrollUp => p.scroll(-3),
            MouseEventKind::ScrollDown => p.scroll(3),
            _ => {}
        }
        return None;
    }
    if !view.overlays.iter().all(|o| o.tile().is_some()) {
        return None;
    }
    let chat = view.screen() == Screen::Chat;
    match kind {
        MouseEventKind::Down(event::MouseButton::Left) => {
            return crate::draw::click(area, view, column, row);
        }
        MouseEventKind::ScrollUp if chat => view.scroll += 3,
        MouseEventKind::ScrollDown if chat => {
            view.scroll = view.scroll.saturating_sub(3);
        }
        _ => {}
    }
    None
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

    /// With the pager up, the wheel scrolls it, not the chat under it,
    /// and a click on a tile behind it opens nothing.
    #[test]
    fn the_mouse_reaches_the_pager_not_the_screen_under_it() {
        let area = ratatui::layout::Rect::new(0, 0, 100, 40);
        let mut v = View::new(reeve_observer::HostInfo::default());
        // Somewhere a click opens a tile, with no pager up.
        let spot = (0..40)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .find(|&(x, y)| crate::draw::click(area, &v, x, y).is_some())
            .expect("a tile to click");
        assert!(
            mouse(
                &mut v,
                area,
                MouseEventKind::Down(event::MouseButton::Left),
                spot.0,
                spot.1
            )
            .is_some()
        );
        v.chat = true;
        let pend = reeve_app::pager::Pager::for_approval(&crate::view::Pending {
            req: reeve_core::agent::ApprovalRequest {
                tool: "shell".into(),
                summary: "seq".into(),
                tier: reeve_core::policy::Tier::T1,
                reasons: vec![],
                sudo: false,
                why: None,
                preview: None,
                undoable: false,
                can_allow_session: false,
                session_scope: None,
                can_allow_turn: false,
                command: Some((0..100).map(|i| format!("{i}\n")).collect()),
                paths: vec![],
                txn: None,
                details: vec![],
            },
            typed: String::new(),
            reason: None,
            id: 1,
        });
        pend.shown.set(10);
        v.pager = Some(Box::new(pend));
        v.scroll = 5;
        mouse(&mut v, area, MouseEventKind::ScrollDown, 1, 1);
        assert_eq!(v.pager.as_ref().unwrap().top, 3, "the pager moved");
        assert_eq!(v.scroll, 5, "the chat didn't");
        mouse(&mut v, area, MouseEventKind::ScrollUp, 1, 1);
        assert_eq!((v.pager.as_ref().unwrap().top, v.scroll), (0, 5));
        v.chat = false;
        let clicked = mouse(
            &mut v,
            area,
            MouseEventKind::Down(event::MouseButton::Left),
            spot.0,
            spot.1,
        );
        assert!(clicked.is_none(), "nothing under the pager opens");
    }
}
