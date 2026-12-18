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

/// `v` as one double-quoted systemd word: `\` and `"` escaped, and `%`
/// doubled so it isn't read as a specifier. With `dollar`, `$` is doubled
/// too, for words systemd substitutes variables in (a command's
/// arguments). A value systemd can't hold on one line (a newline or
/// another control character) is refused; `what` names it in the error.
fn systemd_word(what: &str, v: &str, dollar: bool) -> Result<String, String> {
    refuse_control(what, v)?;
    let mut q = String::with_capacity(v.len() + 2);
    q.push('"');
    for c in v.chars() {
        match c {
            '\\' => q.push_str("\\\\"),
            '"' => q.push_str("\\\""),
            '%' => q.push_str("%%"),
            '$' if dollar => q.push_str("$$"),
            c => q.push(c),
        }
    }
    q.push('"');
    Ok(q)
}

fn refuse_control(what: &str, v: &str) -> Result<(), String> {
    if v.chars().any(char::is_control) {
        return Err(format!(
            "{what} ({v:?}) holds a newline or another control character, \
             which a systemd unit can't hold; choose another directory"
        ));
    }
    Ok(())
}

/// One `Environment=` line setting `name` to `value`, quoted the way
/// systemd reads it back as one word (see [`systemd_word`]). A value that
/// isn't UTF-8 is refused rather than written as some other path.
fn environment_line(name: &str, value: &Path) -> Result<String, String> {
    let v = value.to_str().ok_or_else(|| {
        format!(
            "{name} ({}) isn't valid UTF-8, so a systemd unit can't name it",
            value.display()
        )
    })?;
    refuse_control(name, v)?;
    let q = systemd_word(name, &format!("{name}={v}"), false)?;
    Ok(format!("Environment={q}\n"))
}

/// Characters systemd refuses in an executable's path, quoted or not
/// ("Executable path contains special characters", systemd 262): quotes,
/// the backslash, and glob characters.
const EXEC_PATH_REFUSED: &[char] = &['"', '\'', '\\', '*', '?', '['];

/// An `ExecStart=` line running `exe` with `args`: the path and every
/// argument quoted (#151), so a path with spaces or `%` stays one word. The
/// path is not variable-substituted by systemd, so its `$` stays as it is;
/// the arguments are, so theirs is doubled. A path systemd won't run (not
/// absolute, not UTF-8, or holding a character it refuses) is refused here
/// rather than written into a unit that fails to load.
fn exec_line(key: &str, exe: &Path, args: &[&str]) -> Result<String, String> {
    let p = exe.to_str().ok_or_else(|| {
        format!(
            "the reeve binary's path ({}) isn't valid UTF-8, so a systemd unit can't run it",
            exe.display()
        )
    })?;
    if !exe.is_absolute() {
        return Err(format!(
            "the reeve binary's path ({p}) isn't absolute, so a systemd unit can't run it"
        ));
    }
    if let Some(c) = p.chars().find(|c| EXEC_PATH_REFUSED.contains(c)) {
        return Err(format!(
            "the reeve binary's path ({p:?}) holds {c:?}, which systemd refuses in a \
             command's path; move reeve to another directory"
        ));
    }
    let mut line = format!(
        "{key}={}",
        systemd_word("the reeve binary's path", p, false)?
    );
    for a in args {
        line.push(' ');
        line.push_str(&systemd_word("an argument", a, true)?);
    }
    line.push('\n');
    Ok(line)
}

/// The first word of an `ExecStart=` value, read back the way systemd reads
/// it: command prefixes (`-`, `@`, `:`, `+`, `!`, `|`) skipped, quotes and
/// `\` escapes undone, `%%` read as `%`. Anything else (an open quote, an
/// escape that isn't `\\`, `\"`, `\'` or `\ `, or a specifier like `%h`
/// that would need the unit's context) gives `None`: what it runs can't be
/// told, so nothing is guessed.
fn exec_first_word(value: &str) -> Option<String> {
    let v = value
        .trim_start()
        .trim_start_matches(['-', '@', ':', '+', '!', '|']);
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut it = v.chars();
    while let Some(c) = it.next() {
        match (c, quote) {
            ('\\', _) => match it.next()? {
                e @ ('\\' | '"' | '\'') => word.push(e),
                ' ' if quote.is_none() => word.push(' '),
                _ => return None,
            },
            ('"' | '\'', None) => quote = Some(c),
            (c, Some(q)) if c == q => quote = None,
            (c, None) if c.is_whitespace() => break,
            (c, _) => word.push(c),
        }
    }
    if quote.is_some() || word.is_empty() {
        return None;
    }
    // Specifiers: `%%` is a `%`; any other is unit context we don't have.
    let mut out = String::with_capacity(word.len());
    let mut it = word.chars();
    while let Some(c) = it.next() {
        if c == '%' && it.next()? != '%' {
            return None;
        }
        out.push(c);
    }
    Some(out)
}

/// The unit, running `<exe> daemon run`.
pub fn unit_text(exe: &Path, reeve_home: Option<&Path>) -> Result<String, String> {
    let exec = exec_line("ExecStart", exe, &["daemon", "run"])?;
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
         {exec}{env}Restart=on-failure\n\
         RestartSec=15\n\
         Nice=10\n\
         IOSchedulingClass=idle\n\n\
         [Install]\n\
         WantedBy=default.target\n"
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

/// The binary a unit file runs, read back through systemd's quoting (#151).
pub fn unit_exec(unit: &Path) -> Option<PathBuf> {
    std::fs::read_to_string(unit)
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("ExecStart="))
        .and_then(exec_first_word)
        .map(PathBuf::from)
}

/// Enable and start the service: the packaged unit when there is one,
/// otherwise a unit written to `~/.config/systemd/user` for this binary.
pub fn install(exe: &Path, reeve_home: Option<&Path>) -> Result<String, String> {
    let packaged = packaged_unit();
    // A program or home no unit can name is refused before anything is
    // written, but only when a unit is to be written.
    let unit = unit_to_write(exe, reeve_home, packaged.is_some())?;
    sync_tray_home(reeve_home)?;
    let Some(unit) = unit else {
        systemctl(&["daemon-reload"])?;
        systemctl(&["enable", "--now", "reeved.service"])?;
        return Ok(format!(
            "reeved started from the packaged unit ({})",
            packaged.unwrap_or_default().display()
        ));
    };
    let p = unit_path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, unit).map_err(|e| e.to_string())?;
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", "--now", "reeved.service"])?;
    Ok(format!("reeved installed ({}) and started", p.display()))
}

/// The unit `install` writes, or `None` when it only enables the packaged
/// one (there is one and no `REEVE_HOME` to hand it). The packaged unit
/// names its own program, so `exe` is checked only when it goes in a unit:
/// a build under a path systemd won't run (`[`, a relative `reeve` from
/// PATH) can still enable the packaged unit.
fn unit_to_write(
    exe: &Path,
    reeve_home: Option<&Path>,
    packaged: bool,
) -> Result<Option<String>, String> {
    if packaged && reeve_home.is_none() {
        return Ok(None);
    }
    unit_text(exe, reeve_home).map(Some)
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
        assert!(u.contains("\nExecStart=\"/usr/local/bin/reeve\" \"daemon\" \"run\"\n"));
        assert!(u.contains("Environment=\"REEVE_HOME=/tmp/h\"\n") && u.contains("Nice=10"));
    }

    /// Write `text` as a unit and read back the binary it runs.
    fn exec_of(text: &str) -> Option<PathBuf> {
        let dir = tempfile::tempdir().unwrap();
        let unit = dir.path().join("reeved.service");
        std::fs::write(&unit, text).unwrap();
        unit_exec(&unit)
    }

    /// A reeve binary under a path with spaces, `%`, `$` and the like is
    /// written as one quoted word and read back as the same path (#151).
    #[test]
    fn a_binary_path_round_trips_through_the_unit() {
        for exe in [
            "/opt/my apps/bin/reeve",
            "/home/a b/.local/bin/reeve",
            "/opt/100% sure %h %%/reeve",
            "/opt/$HOME ${X} $$/reeve",
            "/opt/a;b & c|d/reeve",
            "/opt/ünï/reeve",
            "/usr/local/bin/reeve",
        ] {
            let unit = unit_text(Path::new(exe), None).unwrap();
            assert_eq!(exec_of(&unit), Some(PathBuf::from(exe)), "{unit}");
            let line = unit
                .lines()
                .find(|l| l.starts_with("ExecStart="))
                .expect("an ExecStart line");
            // systemd's own reading of the line: `%%` is `%`, then words.
            let words = systemd_env(&line.replacen("ExecStart=", "Environment=", 1));
            let want_exe = exe.to_string();
            assert_eq!(words, [want_exe.as_str(), "daemon", "run"], "{line}");
        }
    }

    /// A path systemd refuses to run, or can't hold, is refused before
    /// anything is written, never written as some other path (#151).
    #[test]
    fn a_binary_path_systemd_wont_run_is_refused() {
        for exe in [
            "/opt/say \"hi\"/reeve",
            "/opt/it's/reeve",
            "/opt/back\\slash/reeve",
            "/opt/a*b/reeve",
            "/opt/a?b/reeve",
            "/opt/a[1]/reeve",
        ] {
            let e = unit_text(Path::new(exe), None).unwrap_err();
            assert!(e.contains("systemd refuses"), "{exe}: {e}");
        }
        let e = unit_text(Path::new("/opt/a\nExecStartPre=/bin/evil/reeve"), None).unwrap_err();
        assert!(e.contains("control character"), "{e}");
        let e = unit_text(Path::new("bin/reeve"), None).unwrap_err();
        assert!(e.contains("isn't absolute"), "{e}");
        use std::os::unix::ffi::OsStrExt;
        let bad = Path::new(std::ffi::OsStr::from_bytes(b"/opt/\xff/reeve"));
        assert!(unit_text(bad, None).unwrap_err().contains("UTF-8"));
    }

    /// With a packaged unit and no `REEVE_HOME`, install only enables the
    /// packaged unit, so a program path no unit could name doesn't stop it:
    /// the check is for the unit it writes, and that one still refuses.
    #[test]
    fn the_packaged_unit_is_enabled_whatever_the_program_path() {
        let home = Path::new("/home/u/reeve home");
        for exe in ["/home/u/src/reeve[1]/target/release/reeve", "reeve"] {
            let exe = Path::new(exe);
            assert_eq!(unit_to_write(exe, None, true), Ok(None), "{exe:?}");
            assert!(unit_to_write(exe, None, false).is_err(), "{exe:?}");
            assert!(unit_to_write(exe, Some(home), true).is_err(), "{exe:?}");
        }
        use std::os::unix::ffi::OsStrExt;
        let bad = Path::new(std::ffi::OsStr::from_bytes(b"/opt/\xff/reeve"));
        assert_eq!(unit_to_write(bad, None, true), Ok(None));
        // A unit to write is the unit unit_text writes; a home is still
        // checked even with a packaged unit, since that one is written.
        let ok = Path::new("/usr/local/bin/reeve");
        assert_eq!(
            unit_to_write(ok, Some(home), true),
            unit_text(ok, Some(home)).map(Some)
        );
        assert_eq!(
            unit_to_write(ok, None, false),
            unit_text(ok, None).map(Some)
        );
        assert!(unit_to_write(ok, Some(Path::new("/a\nb")), true).is_err());
    }

    /// Units written before #151, packaged ones, and hand-edited ones: what
    /// they run is read the way systemd reads it, or not at all.
    #[test]
    fn unit_exec_reads_exec_start_as_systemd_does() {
        let read = |v: &str| exec_of(&format!("[Service]\nExecStart={v}\n"));
        let p = |s: &str| Some(PathBuf::from(s));
        assert_eq!(read("/usr/bin/reeve daemon run"), p("/usr/bin/reeve"));
        assert_eq!(read("  /usr/bin/reeve"), p("/usr/bin/reeve"));
        assert_eq!(read("-/usr/bin/reeve daemon run"), p("/usr/bin/reeve"));
        assert_eq!(read("\"/a b/reeve\" daemon run"), p("/a b/reeve"));
        assert_eq!(read("'/a b/reeve' daemon"), p("/a b/reeve"));
        assert_eq!(read("/a\\ b/reeve daemon"), p("/a b/reeve"));
        assert_eq!(read("\"/a \\\"q\\\"/reeve\""), p("/a \"q\"/reeve"));
        assert_eq!(read("\"/a\\\\b/reeve\""), p("/a\\b/reeve"));
        assert_eq!(read("\"/100%%/reeve\""), p("/100%/reeve"));
        // What can't be told gives nothing rather than a guess.
        assert_eq!(read("%h/.local/bin/reeve daemon run"), None);
        assert_eq!(read("\"/a b/reeve daemon run"), None);
        assert_eq!(read("\"/a\\nb/reeve\""), None);
        assert_eq!(read("/a%/reeve"), None);
        assert_eq!(read(""), None);
        assert_eq!(read("\"\""), None);
    }
}
