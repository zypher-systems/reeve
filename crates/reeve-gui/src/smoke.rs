//! For CI's smoke run of the real window (`ui-tests/smoke.sh`) only, when
//! `REEVE_GUI_SMOKE=1`; unset, as it always is in use, nothing here does
//! anything.
//!
//! With it set, WebKit writes the page's console to stdout (its own
//! `CONSOLE … ERROR …` lines, uncaught exceptions included), and each area
//! a `show` request opens (`reeve-gui --open <area>` against the open
//! window) is reported on that console once the page has drawn it, as
//! `REEVE_SMOKE shown {…}`, or `REEVE_SMOKE missed {…}` after 10 s.

use std::sync::OnceLock;

use tauri::{AppHandle, Manager};

/// `REEVE_GUI_SMOKE=1`, read once.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("REEVE_GUI_SMOKE").is_some_and(|v| v == "1"))
}

/// Have WebKit write the page's console to stdout.
pub fn console(app: &AppHandle) {
    if !on() {
        return;
    }
    let Some(w) = app.get_webview_window("main") else {
        eprintln!("reeve-gui: smoke: no main window");
        return;
    };
    let _ = w.with_webview(|wv| {
        use webkit2gtk::{SettingsExt, WebViewExt};
        if let Some(s) = WebViewExt::settings(&wv.inner()) {
            s.set_enable_write_console_messages_to_stdout(true);
        }
    });
}

/// Once the page shows `area`, say so on its console, with what the page
/// drew: the crumbs' text and how many nodes the content holds.
pub fn report_shown(app: &AppHandle, area: &str) {
    if !on() {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.eval(script(area));
    }
}

/// Once the window has been put where it was remembered and shown, say
/// where it is, as `REEVE_WINDOW {"width":…,"height":…,"x":…,"y":…}`
/// on stdout (not a `REEVE_SMOKE ` line: those answer `show` requests), for the smoke run to compare with the `settings.toml` it
/// wrote. Read a moment later: the window system moves it asynchronously.
pub fn report_window(w: &tauri::WebviewWindow) {
    if !on() {
        return;
    }
    let w = w.clone();
    let _ = std::thread::Builder::new()
        .name("reeve-smoke-window".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let size = w.inner_size().ok();
            let at = w.outer_position().ok();
            println!(
                "REEVE_WINDOW {}",
                serde_json::json!({
                    "width": size.map(|s| s.width),
                    "height": size.map(|s| s.height),
                    "x": at.map(|p| p.x),
                    "y": at.map(|p| p.y),
                })
            );
        });
}

/// The page-side check for [`report_shown`]. `area` is quoted as a JSON
/// string, so it can only ever be data.
fn script(area: &str) -> String {
    let want = serde_json::to_string(area).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(() => {{
  const want = {want}, t0 = Date.now();
  const tick = () => {{
    const s = typeof state === "undefined" ? null : state;
    const done = s && s.open === want;
    if (!done && Date.now() - t0 < 10000) return setTimeout(tick, 100);
    const c = document.getElementById("content"), crumbs = document.getElementById("crumbs");
    setTimeout(() => console.log("REEVE_SMOKE " + (done ? "shown " : "missed ") + JSON.stringify({{
      want, open: s && s.open, crumbs: crumbs ? crumbs.textContent : null,
      nodes: c ? c.querySelectorAll("*").length : 0, blocked: !!(s && s.blocked)
    }})), 300);
  }};
  tick();
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_area_is_quoted_as_data() {
        let s = script("needs");
        assert!(s.contains(r#"const want = "needs""#));
        let s = script(r#"x"; alert(1); ""#);
        assert!(s.contains(r#"const want = "x\"; alert(1); \"""#), "{s}");
    }
}
