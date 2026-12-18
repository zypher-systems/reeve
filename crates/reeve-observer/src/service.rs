//! Installing `reeved` as a systemd user service.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The unit file's path.
pub fn unit_path() -> PathBuf {
    dirs_config().join("systemd/user/reeved.service")
}

fn dirs_config() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())).join(".config")
        })
}

/// One `Environment=` line setting `name` to `value`, quoted the way
/// systemd reads it back as one word: inside double quotes, with `\` and
/// `"` escaped, and `%` doubled so it isn't read as a specifier. A value
/// systemd can't hold on one line (a newline or another control
/// character), or that isn't UTF-8, is refused rather than written as some
/// other path.
fn environment_line(name: &str, value: &Path) -> Result<String, String> {
    let v = value.to_str().ok_or_else(|| {
        format!(
            "{name} ({}) isn't valid UTF-8, so a systemd unit can't name it",
            value.display()
        )
    })?;
    if v.chars().any(char::is_control) {
        return Err(format!(
            "{name} ({v:?}) holds a newline or another control character, \
             which a systemd unit can't hold; choose another directory"
        ));
    }
    let mut q = String::with_capacity(v.len() + 2);
    for c in v.chars() {
        match c {
            '\\' => q.push_str("\\\\"),
            '"' => q.push_str("\\\""),
            '%' => q.push_str("%%"),
            c => q.push(c),
        }
    }
    Ok(format!("Environment=\"{name}={q}\"\n"))
}

/// The unit, running `<exe> daemon run`.
pub fn unit_text(exe: &Path, reeve_home: Option<&Path>) -> Result<String, String> {
    let env = match reeve_home {
        Some(h) => environment_line("REEVE_HOME", h)?,
        None => String::new(),
    };
    Ok(format!(
        "# Written by `reeve daemon install`.\n\
         [Unit]\n\
         Description=Reeve observer: watches this machine, never changes it on its own\n\
         After=graphical-session.target\n\n\
         [Service]\n\
         ExecStart={} daemon run\n\
         {env}Restart=on-failure\n\
         RestartSec=15\n\
         Nice=10\n\
         IOSchedulingClass=idle\n\n\
         [Install]\n\
         WantedBy=default.target\n",
        exe.display()
    ))
}

/// `systemctl --user is-active <unit>`: it prints the state (`active`,
/// `failed`, …) on stdout whatever it exits with.
fn is_active(unit: &str) -> String {
    Command::new("systemctl")
        .args(["--user", "is-active", unit])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "inactive".into())
}

/// The drop-in that hands the tray icon the `REEVE_HOME` reeved runs with,
/// when `reeve daemon install` was given one.
pub fn tray_home_dropin() -> PathBuf {
    dirs_config().join("systemd/user/reeve-tray.service.d/home.conf")
}

/// The drop-in's text.
pub fn tray_home_text(reeve_home: &Path) -> Result<String, String> {
    Ok(format!(
        "# Written by `reeve daemon install`: the tray icon reads the same Reeve home as reeved.\n\
         [Service]\n\
         {}",
        environment_line("REEVE_HOME", reeve_home)?
    ))
}

/// Write or remove the tray's `REEVE_HOME` drop-in to match reeved's unit.
fn sync_tray_home(reeve_home: Option<&Path>) -> Result<(), String> {
    let p = tray_home_dropin();
    match reeve_home {
        Some(h) => {
            let text = tray_home_text(h)?;
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            std::fs::write(&p, text).map_err(|e| e.to_string())
        }
        None => {
            remove_tray_home();
            Ok(())
        }
    }
}

fn remove_tray_home() {
    let p = tray_home_dropin();
    if p.exists() {
        let _ = std::fs::remove_file(&p);
        if let Some(d) = p.parent() {
            let _ = std::fs::remove_dir(d);
        }
    }
}

fn systemctl(args: &[&str]) -> Result<String, String> {
    let o = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .map_err(|e| format!("couldn't run systemctl: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
    }
}

/// Where packages and `install.sh` put the unit.
pub const PACKAGED: &[&str] = &[
    "/usr/lib/systemd/user",
    "/usr/local/lib/systemd/user",
    "/etc/systemd/user",
];

/// A unit installed by a package or `install.sh` (not by `reeve daemon install`).
pub fn packaged_unit() -> Option<PathBuf> {
    let user_share = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share")
        })
        .join("systemd/user");
    PACKAGED
        .iter()
        .map(PathBuf::from)
        .chain(std::iter::once(user_share))
        .map(|d| d.join("reeved.service"))
        .find(|p| p.is_file())
}

/// The binary a unit file runs.
pub fn unit_exec(unit: &Path) -> Option<PathBuf> {
    std::fs::read_to_string(unit)
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("ExecStart="))
        .and_then(|l| l.split_whitespace().next())
        .map(PathBuf::from)
}

/// Enable and start the service: the packaged unit when there is one,
/// otherwise a unit written to `~/.config/systemd/user` for this binary.
pub fn install(exe: &Path, reeve_home: Option<&Path>) -> Result<String, String> {
    // A home no unit can name is refused before anything is written.
    let unit = unit_text(exe, reeve_home)?;
    sync_tray_home(reeve_home)?;
    if let Some(unit) = packaged_unit() {
        if reeve_home.is_none() {
            systemctl(&["daemon-reload"])?;
            systemctl(&["enable", "--now", "reeved.service"])?;
            return Ok(format!(
                "reeved started from the packaged unit ({})",
                unit.display()
            ));
        }
    }
    let p = unit_path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, unit).map_err(|e| e.to_string())?;
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", "--now", "reeved.service"])?;
    Ok(format!("reeved installed ({}) and started", p.display()))
}

/// Stop and disable the service, and remove the unit if `reeve daemon
/// install` wrote it. A packaged unit stays (the package owns it).
pub fn uninstall() -> Result<String, String> {
    let _ = systemctl(&["disable", "--now", "reeved.service"]);
    remove_tray_home();
    let p = unit_path();
    let mut removed = false;
    if p.exists() {
        std::fs::remove_file(&p).map_err(|e| e.to_string())?;
        removed = true;
    }
    let _ = systemctl(&["daemon-reload"]);
    Ok(if removed || packaged_unit().is_none() {
        "reeved stopped and removed".into()
    } else {
        "reeved stopped and disabled (the packaged unit stays; your package manager owns it)".into()
    })
}

/// The tray icon's unit (`reeve-gui tray`), installed with the window. It
/// is part of reeved's: it starts and stops with it.
pub const TRAY_UNIT: &str = "reeve-tray.service";

/// The tray icon's unit is installed (by the window's package or
/// `install.sh`).
pub fn tray_installed() -> bool {
    systemctl(&["cat", TRAY_UNIT]).is_ok()
}

/// The tray icon: `active`, `inactive`, `failed`, or `not installed`.
pub fn tray_state() -> String {
    if !tray_installed() {
        return "not installed".into();
    }
    is_active(TRAY_UNIT)
}

/// What `tray_start` runs: first `reset-failed`, which also clears the
/// unit's start-limit count, so an icon that hit its limit (or one left
/// failed while it had no session bus) starts when asked instead of
/// "start request repeated too quickly".
const TRAY_START: [&[&str]; 2] = [&["reset-failed", TRAY_UNIT], &["start", TRAY_UNIT]];

/// Start the tray icon now (it starts with reeved from then on).
pub fn tray_start() -> Result<(), String> {
    let [reset, start] = TRAY_START;
    // Nothing to reset is no failure; the start says what's wrong.
    let _ = systemctl(reset);
    systemctl(start).map(|_| ())
}

/// Stop the tray icon now.
pub fn tray_stop() -> Result<(), String> {
    systemctl(&["stop", TRAY_UNIT]).map(|_| ())
}

/// `active`, `inactive`, `failed`, or `not installed`.
pub fn state() -> String {
    if !unit_path().exists() && packaged_unit().is_none() {
        return "not installed".into();
    }
    is_active("reeved.service")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packaged_unit_parses() {
        let dir = tempfile::tempdir().unwrap();
        let unit = dir.path().join("reeved.service");
        std::fs::copy(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../packaging/systemd/reeved.service"
            ),
            &unit,
        )
        .unwrap();
        assert_eq!(unit_exec(&unit), Some(PathBuf::from("/usr/bin/reeve")));
        assert!(
            std::fs::read_to_string(&unit)
                .unwrap()
                .contains("Reeve observer"),
            "install.sh finds units by this mark"
        );
    }

    /// How systemd reads an `Environment=` line back: `%%` is a `%` (and
    /// any other `%x` is a specifier, which a test value never needs), then
    /// the value splits into assignments on whitespace outside double
    /// quotes, and inside them `\\` and `\"` are `\` and `"`.
    fn systemd_env(line: &str) -> Vec<String> {
        let v = line
            .strip_prefix("Environment=")
            .expect("an Environment= line");
        let mut s = String::new();
        let mut it = v.chars().peekable();
        while let Some(c) = it.next() {
            if c == '%' {
                assert_eq!(it.next(), Some('%'), "a bare % is a specifier: {line}");
            }
            s.push(c);
        }
        let (mut out, mut cur, mut quoted, mut word) = (vec![], String::new(), false, false);
        let mut it = s.chars();
        while let Some(c) = it.next() {
            match c {
                '"' => {
                    quoted = !quoted;
                    word = true;
                }
                '\\' if quoted => {
                    let e = it.next().expect("an escape ends the line");
                    assert!(matches!(e, '\\' | '"'), "\\{e} is a C escape: {line}");
                    cur.push(e);
                }
                c if c.is_whitespace() && !quoted => {
                    if word {
                        out.push(std::mem::take(&mut cur));
                        word = false;
                    }
                }
                c => {
                    cur.push(c);
                    word = true;
                }
            }
        }
        assert!(!quoted, "an open quote: {line}");
        if word {
            out.push(cur);
        }
        out
    }

    fn env_lines(text: &str) -> Vec<String> {
        text.lines()
            .filter(|l| l.starts_with("Environment="))
            .flat_map(systemd_env)
            .collect()
    }

    /// Homes with spaces, quotes, backslashes and `%` reach both units as
    /// the one assignment they are (#31).
    #[test]
    fn reeve_home_reaches_systemd_as_written() {
        for home in [
            "/srv/reeve home",
            " /srv/a  b ",
            "/srv/say \"hi\"",
            "/srv/back\\slash\\",
            "/srv/100% sure %h %%",
            "/srv/it's $HOME ${X}",
            "/srv/ünï",
        ] {
            let want = vec![format!("REEVE_HOME={home}")];
            let unit = unit_text(Path::new("/usr/bin/reeve"), Some(Path::new(home))).unwrap();
            assert_eq!(env_lines(&unit), want, "{unit}");
            let tray = tray_home_text(Path::new(home)).unwrap();
            assert_eq!(env_lines(&tray), want, "{tray}");
            assert!(tray.contains("[Service]\nEnvironment="), "{tray}");
        }
        assert!(tray_home_dropin().ends_with("systemd/user/reeve-tray.service.d/home.conf"));
    }

    /// A home no unit can hold is refused, never written as another path.
    #[test]
    fn a_home_a_unit_cant_hold_is_refused() {
        for home in [
            "/srv/a\nExecStart=/bin/evil",
            "/srv/a\rb",
            "/srv/a\tb",
            "/srv/a\u{7}b",
        ] {
            let e = unit_text(Path::new("/usr/bin/reeve"), Some(Path::new(home))).unwrap_err();
            assert!(
                e.contains("REEVE_HOME") && e.contains("control character"),
                "{e}"
            );
            assert!(tray_home_text(Path::new(home)).is_err());
        }
        use std::os::unix::ffi::OsStrExt;
        let bad = Path::new(std::ffi::OsStr::from_bytes(b"/srv/\xff"));
        assert!(
            unit_text(Path::new("/usr/bin/reeve"), Some(bad))
                .unwrap_err()
                .contains("UTF-8")
        );
        assert!(tray_home_text(bad).is_err());
        // No home, no line.
        let u = unit_text(Path::new("/usr/bin/reeve"), None).unwrap();
        assert!(!u.contains("Environment"), "{u}");
    }

    #[test]
    fn the_tray_unit_gives_up_without_a_bus() {
        let unit = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packaging/systemd/reeve-tray.service"
        ));
        assert!(unit.contains("PartOf=reeved.service"));
        assert!(unit.contains("StartLimitBurst="));
        // reeved's starts don't count against the icon's limit (#31).
        let dropin = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packaging/systemd/reeved.service.d/tray.conf"
        ));
        assert!(dropin.contains("\nWants=reeve-tray.service\n"), "{dropin}");
        assert!(dropin.contains("\n[Service]\n"), "{dropin}");
        assert!(
            dropin
                .lines()
                .any(|l| l == "ExecStartPost=-systemctl --user reset-failed reeve-tray.service"),
            "{dropin}"
        );
        // `reeve tray on` clears a hit limit before it starts the icon.
        assert_eq!(TRAY_START[0], ["reset-failed", TRAY_UNIT]);
        assert_eq!(TRAY_START[1], ["start", TRAY_UNIT]);
        assert!(
            unit.contains("ExecStart=/usr/bin/reeve-gui tray"),
            "install.sh rewrites this line"
        );
    }

    #[test]
    fn the_unit_runs_the_daemon_quietly() {
        let u = unit_text(Path::new("/usr/local/bin/reeve"), Some(Path::new("/tmp/h"))).unwrap();
        assert!(u.contains("ExecStart=/usr/local/bin/reeve daemon run"));
        assert!(u.contains("Environment=\"REEVE_HOME=/tmp/h\"\n") && u.contains("Nice=10"));
    }
}
