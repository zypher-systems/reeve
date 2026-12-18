//! install.sh's uninstall decides which units and entries are this
//! install's by comparing them with `$bindir`. That comparison is text:
//! read as a regex, a bindir's `.` matched any character (removing another
//! install's unit) and its `[x]` never matched itself (leaving this one's).
//! These run the script's own helper in `sh` against temp files; nothing
//! here runs the installer.

use std::path::Path;
use std::process::Command;

const SCRIPT: &str = include_str!("../../../install.sh");

/// The `line_starts` function, as install.sh defines it.
fn line_starts_fn() -> &'static str {
    let start = SCRIPT
        .find("line_starts() {")
        .expect("install.sh defines line_starts");
    let len = SCRIPT[start..]
        .find("\n}\n")
        .expect("line_starts ends with a closing brace")
        + 3;
    &SCRIPT[start..start + len]
}

/// `line_starts file prefix`, in sh: true when it exits 0.
fn line_starts(file: &Path, prefix: &str) -> bool {
    let out = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "set -eu\n{}line_starts \"$1\" \"$2\"",
            line_starts_fn()
        ))
        .arg("sh")
        .arg(file)
        .arg(prefix)
        .output()
        .unwrap();
    match out.status.code() {
        Some(0) => true,
        Some(1) => false,
        other => panic!(
            "line_starts exited {other:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        ),
    }
}

#[test]
fn a_bindir_is_matched_as_text_never_as_a_pattern() {
    let d = tempfile::tempdir().unwrap();
    let unit = |name: &str, text: &str| {
        let p = d.path().join(name);
        std::fs::write(&p, text).unwrap();
        p
    };
    // A `.` in the bindir matched any character: another install's unit.
    let other = unit(
        "other.service",
        "[Service]\nExecStart=/opt/reXve/bin/reeve daemon run\n",
    );
    assert!(!line_starts(&other, "ExecStart=/opt/re.ve/bin/reeve "));
    // A `[x]` matched only `x`, so this install's own unit stayed.
    let own = unit(
        "own.service",
        "[Unit]\nDescription=Reeve observer\n[Service]\nExecStart=/home/u/[x]/bin/reeve daemon run\n",
    );
    assert!(line_starts(&own, "ExecStart=/home/u/[x]/bin/reeve "));
    assert!(!line_starts(&own, "ExecStart=/home/u/x/bin/reeve "));
    // Still the start of a line, and still the whole binary name.
    let commented = unit(
        "commented.service",
        "# ExecStart=/usr/local/bin/reeve daemon run\nExecStart=/usr/local/bin/reeved run\n",
    );
    assert!(!line_starts(&commented, "ExecStart=/usr/local/bin/reeve "));
    // A last line without a newline, and backslashes, read as written.
    let bare = unit("bare.service", "ExecStart=/a\\b/bin/reeve daemon run");
    assert!(line_starts(&bare, "ExecStart=/a\\b/bin/reeve "));
}

/// Every other check against `$bindir` is a fixed-string grep: no
/// `grep -q "^…$bindir…"` is left to read the bindir as a regex.
#[test]
fn every_grep_of_bindir_is_a_fixed_string() {
    for (n, line) in SCRIPT.lines().enumerate() {
        if line.contains("grep") && line.contains("$bindir") {
            let fixed = line
                .split("grep ")
                .skip(1)
                .all(|g| g.starts_with("-qF ") || g.starts_with("-qxF "));
            assert!(fixed, "install.sh:{}: {line}", n + 1);
        }
    }
    let exact = |file: &Path, bindir: &str| {
        Command::new("grep")
            .args(["-qxF", &format!("Exec={bindir}/reeve-gui")])
            .arg(file)
            .status()
            .unwrap()
            .success()
    };
    let d = tempfile::tempdir().unwrap();
    let entry = d.path().join("reeve.desktop");
    std::fs::write(&entry, "[Desktop Entry]\nExec=/opt/reXve/bin/reeve-gui\n").unwrap();
    assert!(!exact(&entry, "/opt/re.ve/bin"));
    assert!(exact(&entry, "/opt/reXve/bin"));
    std::fs::write(&entry, "Exec=/opt/reXve/bin/reeve-gui --x\n").unwrap();
    assert!(!exact(&entry, "/opt/reXve/bin"), "the whole line");
}

/// One function of install.sh, as it defines it.
fn sh_fn(name: &str) -> &'static str {
    let start = SCRIPT
        .find(&format!("\n{name}() {{"))
        .unwrap_or_else(|| panic!("install.sh defines {name}"))
        + 1;
    let line_end = SCRIPT[start..].find('\n').unwrap();
    if SCRIPT[start..start + line_end].trim_end().ends_with('}') {
        return &SCRIPT[start..start + line_end + 1];
    }
    let len = SCRIPT[start..]
        .find("\n}\n")
        .unwrap_or_else(|| panic!("{name} ends with a closing brace"))
        + 3;
    &SCRIPT[start..start + len]
}

/// The one line of install.sh that starts with `prefix` (trimmed).
fn sh_line(prefix: &str) -> &'static str {
    let mut it = SCRIPT
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with(prefix));
    let l = it
        .next()
        .unwrap_or_else(|| panic!("install.sh has {prefix}"));
    assert!(it.next().is_none(), "one {prefix} line");
    l
}

/// The "to add the window later" command install.sh prints for a
/// `--prefix`, read back by `sh` as the arguments it passes the installer.
fn printed_gui_args(prefix: &str, user: bool) -> Vec<String> {
    let parse = sh_line("--prefix)");
    let parse = parse
        .strip_prefix("--prefix)")
        .and_then(|l| l.strip_suffix("shift ;;"))
        .expect("--prefix) …; shift ;;");
    let script = format!(
        "set -eu\n{quote}\
         prefix_flag=\"\"\nmode=system\n[ \"$3\" = 1 ] && mode=user\n\
         set -- --prefix \"$2\"\n{parse}\n\
         HOME_URL=https://example.invalid/r\n\
         {user}\n{cmd}\n\
         rest=${{gui_cmd#*'| sh -s '}}\n\
         eval \"set -- $rest\"\n\
         for a in \"$@\"; do printf '%s\\0' \"$a\"; done\n",
        quote = sh_fn("sh_quote"),
        user = sh_line("if [ \"$mode\" = user ]; then user_flag="),
        cmd = sh_line("gui_cmd="),
    );
    let out = Command::new("sh")
        .arg("-c")
        .arg(script)
        .arg("sh")
        .arg("unused")
        .arg(prefix)
        .arg(if user { "1" } else { "0" })
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .split_terminator('\0')
        .map(String::from)
        .collect()
}

/// The printed command keeps a prefix with spaces, quotes and shell
/// metacharacters as the one directory it is (#31).
#[test]
fn the_printed_prefix_is_one_shell_word() {
    for prefix in [
        "/opt/reeve",
        "/opt/my reeve",
        "/opt/it's here",
        "/opt/''",
        "/opt/\"q\" $(touch /tmp/pwned) `id` ; | & * ?",
        "/opt/back\\slash\\",
        "/opt/line\nbreak\n",
        "-x",
    ] {
        assert_eq!(
            printed_gui_args(prefix, false),
            ["--", "--prefix", prefix, "--gui"],
            "{prefix:?}"
        );
        assert_eq!(
            printed_gui_args(prefix, true),
            ["--", "--user", "--prefix", prefix, "--gui"],
            "{prefix:?}"
        );
    }
}

/// The installer clears the icon's start limit before it restarts it, so
/// an update after a few quick restarts of reeved doesn't fail (#31).
#[test]
fn the_tray_restart_clears_its_start_limit_first() {
    let lines: Vec<&str> = SCRIPT.lines().map(str::trim).collect();
    let restart = lines
        .iter()
        .position(|l| l.starts_with("systemctl --user restart reeve-tray.service"))
        .expect("install.sh restarts the icon");
    assert_eq!(
        lines[restart - 1],
        "systemctl --user reset-failed reeve-tray.service >/dev/null 2>&1 || true"
    );
}

/// Run `body` in `sh` with install.sh's own helpers defined, passing
/// `args` as `$1…`: its stdout, or `None` when it exits non-zero.
fn with_helpers(body: &str, args: &[&str]) -> Option<String> {
    let script = format!(
        "set -eu\n{}{}{}{}{body}\n",
        sh_fn("systemd_quote"),
        sh_fn("desktop_quote"),
        sh_fn("replace_line"),
        line_starts_fn(),
    );
    let out = Command::new("sh")
        .arg("-c")
        .arg(script)
        .arg("sh")
        .args(args)
        .output()
        .unwrap();
    out.status
        .success()
        .then(|| String::from_utf8(out.stdout).unwrap())
}

const PACKAGED_REEVED: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packaging/systemd/reeved.service"
);

/// The unit install.sh writes for `$1` (a bindir): its reeved.service with
/// the ExecStart line replaced the way the script replaces it.
fn sh_unit(bindir: &str) -> Option<String> {
    let line = sh_line("replace_line \"$src/reeved.service\"")
        .replace("$src/reeved.service", "$2")
        .replace("$tmp/reeved.service", "/dev/stdout");
    with_helpers(
        &format!("bindir=$1\nreeve_q=$(systemd_quote \"$bindir/reeve\")\n{line}"),
        &[bindir, PACKAGED_REEVED],
    )
}

/// A bindir with spaces, `%`, `$`, `|` and `&` reaches install.sh's units as
/// the one path it is, in the same words `reeve daemon install` writes, and
/// `reeve doctor` reads it back (#151).
#[test]
fn a_bindir_with_spaces_reaches_the_units_as_one_word() {
    let d = tempfile::tempdir().unwrap();
    for bindir in [
        "/usr/local/bin",
        "/home/a b/.local/bin",
        "/opt/100% sure %h/bin",
        "/opt/$HOME ${X}/bin",
        "/opt/a|b & c;d/bin",
        "/opt/ünï/bin",
    ] {
        let exe = format!("{bindir}/reeve");
        let unit = sh_unit(bindir).unwrap_or_else(|| panic!("{bindir}: refused"));
        let line = unit.lines().find(|l| l.starts_with("ExecStart=")).unwrap();
        // The same line `reeve daemon install` writes for that binary.
        let ours = reeve_observer::service::unit_text(Path::new(&exe), None).unwrap();
        assert!(ours.lines().any(|l| l == line), "{line}\n{ours}");
        assert_eq!(
            unit.lines().filter(|l| l.starts_with("ExecStart")).count(),
            1
        );
        assert!(unit.contains("Reeve observer"), "the uninstall's mark");
        let p = d.path().join("reeved.service");
        std::fs::write(&p, &unit).unwrap();
        assert_eq!(
            reeve_observer::service::unit_exec(&p),
            Some(exe.clone().into())
        );
        // The uninstall finds this install's units, `reeve daemon
        // install`'s too, and not another bindir's.
        let q = with_helpers("systemd_quote \"$1\"", &[&exe]).unwrap();
        assert!(line_starts(&p, &format!("ExecStart={q} ")), "{q}");
        let other = with_helpers("systemd_quote \"$1\"", &[&format!("{bindir}x/reeve")]).unwrap();
        assert!(!line_starts(&p, &format!("ExecStart={other} ")));
        std::fs::write(&p, &ours).unwrap();
        assert!(line_starts(&p, &format!("ExecStart={q} ")), "{ours}");
        // The tray icon's unit runs this bindir's reeve-gui, and the
        // uninstall finds it.
        let tray = sh_line("replace_line \"$gsrc/reeve-tray.service\"")
            .replace("$gsrc/reeve-tray.service", "$2")
            .replace("$tmp/reeve-tray.service", "/dev/stdout");
        let tray = with_helpers(
            &format!("bindir=$1\ngui_q=$(systemd_quote \"$bindir/reeve-gui\")\n{tray}"),
            &[bindir, PACKAGED_TRAY],
        )
        .unwrap();
        let gui = format!("{bindir}/reeve-gui");
        let q = with_helpers("systemd_quote \"$1\"", &[&gui]).unwrap();
        assert!(
            tray.lines().any(|l| l == format!("ExecStart={q} \"tray\"")),
            "{tray}"
        );
        assert!(tray.contains("PartOf=reeved.service"), "{tray}");
        std::fs::write(&p, &tray).unwrap();
        assert_eq!(reeve_observer::service::unit_exec(&p), Some(gui.into()));
    }
}

const PACKAGED_TRAY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packaging/systemd/reeve-tray.service"
);

/// A bindir systemd won't run a command from is refused, never written
/// into a unit that fails to load (#151).
#[test]
fn a_bindir_systemd_refuses_is_refused() {
    for bindir in [
        "/opt/say \"hi\"/bin",
        "/opt/it's/bin",
        "/opt/back\\slash/bin",
        "/opt/a*b/bin",
        "/opt/a?b/bin",
        "/opt/a[1]/bin",
        "/opt/line\nExecStartPre=/bin/evil/bin",
        "/opt/tab\there/bin",
    ] {
        assert_eq!(sh_unit(bindir), None, "{bindir:?}");
        assert!(
            reeve_observer::service::unit_text(Path::new(&format!("{bindir}/reeve")), None)
                .is_err(),
            "{bindir:?}"
        );
    }
    // And the script says so before installing anything.
    let check = SCRIPT
        .find("if [ \"$service\" -eq 1 ] && [ -z \"$reeve_q\" ]; then")
        .expect("install.sh refuses a bindir no unit can run");
    assert!(check < SCRIPT.find("as_root install -m 755").unwrap());
}

/// How a desktop entry's `Exec=` is read: the string's own escapes first
/// (`\\` is `\`), then `%%` is `%`, then the words as the spec quotes them
/// (inside double quotes, `\` escapes `"`, `` ` ``, `$` and `\`).
fn desktop_exec(value: &str) -> Vec<String> {
    let mut s = String::new();
    let mut it = value.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next().expect("an escape ends the value") {
                '\\' => s.push('\\'),
                e => panic!("\\{e} in {value}"),
            }
        } else {
            s.push(c);
        }
    }
    let s = s.replace("%%", "\u{0}");
    assert!(!s.contains('%'), "a field code: {value}");
    let s = s.replace('\u{0}', "%");
    let (mut out, mut cur, mut quoted, mut word) = (vec![], String::new(), false, false);
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => {
                quoted = !quoted;
                word = true;
            }
            '\\' if quoted => {
                let e = it.next().unwrap();
                assert!(matches!(e, '"' | '`' | '$' | '\\'), "\\{e}: {value}");
                cur.push(e);
            }
            c if c == ' ' && !quoted => {
                if word {
                    out.push(std::mem::take(&mut cur));
                    word = false;
                }
            }
            c => {
                assert!(
                    quoted || !"\"'\\><~|&;$*?#()`".contains(c),
                    "{c} unquoted: {value}"
                );
                cur.push(c);
                word = true;
            }
        }
    }
    assert!(!quoted, "an open quote: {value}");
    if word {
        out.push(cur);
    }
    out
}

/// The window's desktop entry runs the reeve-gui under any bindir, quoted
/// the way desktop entries are, and the uninstall finds it again (#151).
#[test]
fn the_desktop_entry_names_the_window_as_one_word() {
    let d = tempfile::tempdir().unwrap();
    let src = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packaging/desktop/systems.zypher.reeve.desktop"
    );
    let line = sh_line("replace_line \"$gsrc/systems.zypher.reeve.desktop\"")
        .replace("$gsrc/systems.zypher.reeve.desktop", "$2")
        .replace("$tmp/reeve.desktop", "/dev/stdout");
    for bindir in [
        "/usr/local/bin",
        "/home/a b/.local/bin",
        "/opt/say \"hi\" `id` $HOME/bin",
        "/opt/back\\slash\\/bin",
        "/opt/it's & | ;/bin",
    ] {
        let entry = with_helpers(
            &format!("bindir=$1\nentry_q=$(desktop_quote \"$bindir/reeve-gui\")\n{line}"),
            &[bindir, src],
        )
        .unwrap_or_else(|| panic!("{bindir}: refused"));
        let exec = entry
            .lines()
            .find_map(|l| l.strip_prefix("Exec="))
            .expect("an Exec line");
        assert_eq!(
            desktop_exec(exec),
            [format!("{bindir}/reeve-gui")],
            "{exec}"
        );
        assert!(entry.contains("[Desktop Entry]"), "{entry}");
        let p = d.path().join("reeve.desktop");
        std::fs::write(&p, &entry).unwrap();
        let found = with_helpers(
            "q=$(desktop_quote \"$1\") && grep -qxF \"Exec=$q\" \"$2\"",
            &[&format!("{bindir}/reeve-gui"), p.to_str().unwrap()],
        );
        assert!(found.is_some(), "{exec}");
    }
    // GLib looks for the program before it reads `%%` as `%`, so no entry
    // can start one whose path holds a `%`; a control character can't be
    // held at all. Both are refused, and before anything is installed.
    for bad in [
        "/opt/a\nb/reeve-gui",
        "/opt/100%/reeve-gui",
        "/opt/%f/reeve-gui",
    ] {
        assert_eq!(
            with_helpers("desktop_quote \"$1\"", &[bad]),
            None,
            "{bad:?}"
        );
    }
    let check = SCRIPT
        .find("if [ \"$gui\" -eq 1 ] && [ -z \"$entry_q\" ]; then")
        .expect("install.sh refuses a bindir no entry can run");
    assert!(check < SCRIPT.find("as_root install -m 755").unwrap());
}

/// install.sh's choice of the window, from `if [ "$gui" = 1 ]` through the
/// refusal of a bindir no menu entry can start, run in `sh` with the
/// release and the session stubbed: `(exit code, stdout, stderr)`.
fn gui_choice(gui: &str, bindir: &str) -> (i32, String, String) {
    let start = SCRIPT
        .find("\nif [ \"$gui\" = 1 ]; then\n")
        .expect("install.sh chooses the window")
        + 1;
    let refusal = start
        + SCRIPT[start..]
            .find("if [ \"$gui\" -eq 1 ] && [ -z \"$entry_q\" ]; then")
            .expect("install.sh refuses a bindir no entry can run");
    let end = refusal + SCRIPT[refusal..].find("\nfi\n").unwrap() + 4;
    let script = format!(
        "set -eu\n{say}\n{die}\n{dq}\
         release_has_window() {{ return 0; }}\n\
         desktop_session() {{ return 0; }}\n\
         release_name() {{ printf 'Reeve 9.9.9'; }}\n\
         gui=$1\nbindir=$2\ncpu=x86_64\ngui_cmd=GUI_CMD\n\
         entry_q=$(desktop_quote \"$bindir/reeve-gui\") || entry_q=\"\"\n\
         {block}echo \"gui=$gui\"\n",
        say = sh_line("say() {"),
        die = sh_line("die() {"),
        dq = sh_fn("desktop_quote"),
        block = &SCRIPT[start..end],
    );
    let out = Command::new("sh")
        .arg("-c")
        .arg(script)
        .arg("sh")
        .arg(gui)
        .arg(bindir)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

/// A bindir no menu entry can start stops the install only when the window
/// was asked for; chosen automatically, it falls back to the terminal only
/// and says why, as every other reason the window can't be added does.
#[test]
fn a_bindir_no_entry_can_start_falls_back_to_the_terminal_unless_asked() {
    let d = tempfile::tempdir().unwrap();
    let bindir = d.path().join("100%/bin");
    std::fs::create_dir_all(&bindir).unwrap();
    let bindir = bindir.to_str().unwrap();

    let (code, out, err) = gui_choice("", bindir);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.ends_with("gui=0\n"), "{out}");
    assert!(
        out.contains("installing the terminal only: the applications menu can't start"),
        "{out}"
    );
    assert!(
        !out.contains("GUI_CMD"),
        "no --gui hint that would fail: {out}"
    );

    // An update of an install that has the window keeps it as it is.
    let gui_bin = Path::new(bindir).join("reeve-gui");
    std::fs::write(&gui_bin, "#!/bin/sh\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&gui_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, out, err) = gui_choice("", bindir);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.ends_with("gui=0\n"), "{out}");
    assert!(out.contains("the window installed stays as it is"), "{out}");

    // --gui still stops before anything is installed.
    let (code, out, err) = gui_choice("1", bindir);
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("the applications menu can't start"), "{err}");

    // A bindir an entry can start still gets the window, automatically.
    let ok = d.path().join("plain/bin");
    std::fs::create_dir_all(&ok).unwrap();
    let (code, out, err) = gui_choice("", ok.to_str().unwrap());
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.ends_with("gui=1\n"), "{out}");
}
