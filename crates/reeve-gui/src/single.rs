//! One window. A `reeve-gui` started while a window is open (from the
//! applications menu again, or from the tray icon) hands the open window
//! what it was asked to show and exits, so the open one comes forward
//! instead of a second one saying it can't start.
//!
//! The open window listens on a socket in Reeve's runtime directory (0700,
//! the socket 0600). It takes one request, `show <area>`, and nothing that
//! acts: bringing the window forward and opening a sidebar item is all a
//! caller can do.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::bridge::Cmd;

/// The socket, under the runtime directory, named for Reeve's home so two
/// homes (`REEVE_HOME`) each get their own window.
pub fn path(home: &Path) -> PathBuf {
    reeve_core::config::run_dir(home).join(format!("window-{:08x}.sock", fnv(home)))
}

/// A short, stable name for a path (FNV-1a, 32 bits).
fn fnv(p: &Path) -> u32 {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str()
        .as_bytes()
        .iter()
        .fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(*b)).wrapping_mul(0x0100_0193)
        })
}

/// What a caller may ask to show: nothing in particular, a sidebar item,
/// or Settings.
pub fn valid_area(area: &str) -> bool {
    area.is_empty() || area == "settings" || crate::state::screen_for(area).is_some()
}

/// Ask an open window to come forward (and show `area`). True when one
/// answered; false when none is open, so this one starts.
pub fn forward(home: &Path, area: &str) -> bool {
    forward_to(&path(home), area)
}

fn forward_to(sock: &Path, area: &str) -> bool {
    let Ok(mut s) = UnixStream::connect(sock) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(3)));
    if writeln!(s, "show {area}").is_err() {
        return false;
    }
    let mut reply = String::new();
    BufReader::new(s).read_line(&mut reply).is_ok() && reply.trim() == "ok"
}

/// The longest request taken, newline included. A longer one is dropped
/// after this many bytes, never read whole.
const MAX_REQUEST: u64 = 64;

/// Read one request line, at most [`MAX_REQUEST`] bytes and ending in a
/// newline; anything else is `None`.
fn read_request(r: impl Read) -> Option<String> {
    let mut line = String::new();
    BufReader::new(r.take(MAX_REQUEST + 1))
        .read_line(&mut line)
        .ok()?;
    (line.len() as u64 <= MAX_REQUEST && line.ends_with('\n')).then_some(line)
}

/// One request, read from a caller: the area to show, or why not.
fn request(line: &str) -> Result<String, &'static str> {
    let area = line
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("show")
        .ok_or("unknown request")?;
    let area = area.strip_prefix(' ').unwrap_or(area);
    if !area.is_empty() && !area.starts_with(|c: char| c.is_ascii_lowercase()) {
        return Err("unknown area");
    }
    if valid_area(area) {
        Ok(area.to_string())
    } else {
        Err("unknown area")
    }
}

/// Bind the socket. A socket left by a window that's gone is replaced; a
/// live one (`forward` found nobody, but a window started since) is too,
/// and the front-end lock then keeps one of the two from running Reeve.
fn bind(sock: &Path) -> std::io::Result<UnixListener> {
    if let Some(dir) = sock.parent() {
        reeve_core::config::private_dir(dir)?;
    }
    let _ = std::fs::remove_file(sock);
    let l = UnixListener::bind(sock)?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(sock, std::fs::Permissions::from_mode(0o600))?;
    Ok(l)
}

/// Listen for `show` requests for as long as the window is open.
pub fn listen(home: &Path, cmds: Sender<Cmd>, handle: AppHandle) {
    let sock = path(home);
    let listener = match bind(&sock) {
        Ok(l) => l,
        Err(e) => {
            // The window still works; a second start says the lock is held.
            eprintln!("reeve-gui: {}: {e}", sock.display());
            return;
        }
    };
    let _ = thread::Builder::new()
        .name("reeve-window-socket".into())
        .spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut s) = conn else { continue };
                let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                let Some(line) = read_request(&s) else {
                    continue;
                };
                match request(&line) {
                    Ok(area) => {
                        if !area.is_empty() {
                            let _ = cmds.send(Cmd::Open(area.clone()));
                            crate::smoke::report_shown(&handle, &area);
                        }
                        come_forward(&handle);
                        let _ = writeln!(s, "ok");
                    }
                    Err(why) => {
                        let _ = writeln!(s, "no: {why}");
                    }
                }
            }
        });
}

/// Unminimize, show and focus the window. A Wayland compositor may only
/// mark it as wanting attention rather than raise it.
fn come_forward(handle: &AppHandle) {
    if let Some(w) = handle.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_show_requests_for_real_areas_are_taken() {
        assert_eq!(request("show\n"), Ok(String::new()));
        assert_eq!(request("show \n"), Ok(String::new()));
        assert_eq!(request("show needs\n"), Ok("needs".into()));
        assert_eq!(request("show settings"), Ok("settings".into()));
        assert_eq!(request("show chat\r\n"), Ok("chat".into()));
        assert!(request("show ../etc").is_err());
        assert!(request("show nowhere").is_err());
        assert!(request("send rm -rf /").is_err());
        assert!(request("").is_err());
    }

    #[test]
    fn a_request_is_read_only_up_to_its_limit() {
        assert_eq!(
            read_request(&b"show needs\n"[..]),
            Some("show needs\n".into())
        );
        // Endless, with no newline: cut at the limit and dropped.
        let flood = std::io::repeat(b'a');
        assert_eq!(read_request(flood), None);
        // Just over the limit, newline and all.
        let long = format!("show {}\n", "a".repeat(64));
        assert_eq!(read_request(long.as_bytes()), None);
        // No newline: the caller hung up mid-request.
        assert_eq!(read_request(&b"show needs"[..]), None);
    }

    #[test]
    fn each_home_gets_its_own_socket() {
        let a = path(Path::new("/home/a/.reeve"));
        let b = path(Path::new("/home/b/.reeve"));
        assert_ne!(a, b);
        assert_eq!(a, path(Path::new("/home/a/.reeve")), "stable");
        assert!(
            a.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("window-")
        );
    }

    #[test]
    fn a_running_window_answers_and_nobody_means_start() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("run/window.sock");
        assert!(!forward_to(&sock, "needs"), "nobody listening");
        let l = bind(&sock).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&sock).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let server = thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let line = read_request(&s).unwrap();
            let got = request(&line);
            writeln!(s, "ok").unwrap();
            got
        });
        assert!(forward_to(&sock, "needs"));
        assert_eq!(server.join().unwrap(), Ok("needs".into()));
    }
}
