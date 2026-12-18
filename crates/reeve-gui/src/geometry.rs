//! The window's size and position, remembered between starts
//! (`[ui.window]` in `settings.toml`, through `reeve_app::remember`). Only
//! the window has these: the terminal fills whatever it's given.
//!
//! The window starts hidden (`tauri.conf.json`), is put where it was, fitted
//! to the monitors there are now ([`reeve_app::remember::place`]), and then
//! shown, so it never flashes at its default size first, nor opens on a
//! monitor that's gone. Each move or resize after that is noted; the save
//! waits for a quiet moment, so a drag writes the file once.

use reeve_app::remember::{Geometry, Rect, Remembered, place};
use tauri::{Monitor, PhysicalPosition, PhysicalSize, Runtime, WebviewWindow, Window};

/// The window's smallest size in its own (logical) pixels, as
/// `tauri.conf.json`'s `minWidth` and `minHeight` say.
const MIN: (f64, f64) = (960.0, 600.0);

/// Whether the window system says where a window is. Wayland doesn't: a
/// window can't read or set its own position there, so a corner read under
/// it means nothing and none is saved.
pub fn corner_known(wayland_display: Option<&str>, gdk_backend: Option<&str>) -> bool {
    let wayland = wayland_display.is_some_and(|d| !d.is_empty());
    let forced_x11 = gdk_backend.is_some_and(|b| b.trim_start().starts_with("x11"));
    !wayland || forced_x11
}

fn corner_known_here() -> bool {
    corner_known(
        std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        std::env::var("GDK_BACKEND").ok().as_deref(),
    )
}

fn rect(m: &Monitor) -> Rect {
    Rect {
        x: m.position().x,
        y: m.position().y,
        width: m.size().width,
        height: m.size().height,
    }
}

/// Put the window where it was, then show it. Anything that fails leaves
/// it where the window system put it: it's shown either way.
pub fn restore<R: Runtime>(w: &WebviewWindow<R>, remember: &Remembered) {
    let monitors: Vec<Rect> = w
        .available_monitors()
        .map(|ms| ms.iter().map(rect).collect())
        .unwrap_or_default();
    let scale = w.scale_factor().unwrap_or(1.0);
    let min = ((MIN.0 * scale).ceil() as u32, (MIN.1 * scale).ceil() as u32);
    let saved = remember.window();
    let mut p = place(saved.as_ref(), &monitors, min);
    if !corner_known_here() {
        p.at = None;
    }
    if let Some((width, height)) = p.size {
        let _ = w.set_size(PhysicalSize::new(width, height));
    }
    match p.at {
        Some((x, y)) => {
            let _ = w.set_position(PhysicalPosition::new(x, y));
        }
        // A size remembered with no corner that's on a monitor now: in the
        // middle of one, rather than wherever it lands.
        None if p.size.is_some() && corner_known_here() => {
            let _ = w.center();
        }
        None => {}
    }
    if p.maximized {
        let _ = w.maximize();
    }
    let _ = w.show();
}

/// The window moved or changed size: remember where it is now. Read from
/// the window rather than the event, so an event queued from before
/// [`restore`] still saves where the window really is.
pub fn moved<R: Runtime>(w: &Window<R>, remember: &Remembered) {
    if w.label() != "main" {
        return;
    }
    // Minimised or hidden: nothing to come back to.
    if w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(false) {
        return;
    }
    let Ok(size) = w.inner_size() else {
        return;
    };
    let corner = if corner_known_here() {
        w.outer_position().ok().map(|p| (p.x, p.y))
    } else {
        None
    };
    let _ = remember.set_window(Geometry {
        width: size.width,
        height: size.height,
        x: corner.map(|c| c.0),
        y: corner.map(|c| c.1),
        maximized: w.is_maximized().unwrap_or(false),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_gives_no_corner_unless_gtk_is_told_x11() {
        assert!(corner_known(None, None), "X11");
        assert!(corner_known(Some(""), None));
        assert!(!corner_known(Some("wayland-1"), None));
        assert!(!corner_known(Some("wayland-1"), Some("wayland")));
        assert!(corner_known(Some("wayland-1"), Some("x11")));
        assert!(!corner_known(Some("wayland-1"), Some("wayland,x11")));
    }
}
