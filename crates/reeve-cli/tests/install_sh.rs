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
