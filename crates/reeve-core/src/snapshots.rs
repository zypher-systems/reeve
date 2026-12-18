//! Filesystem snapshots around system changes: a snapper pre/post pair per
//! root action, described with what Reeve did, so a bad change can be
//! rolled back with `snapper undochange` even when Reeve's own undo can't.
//!
//! Only when snapper has a config for `/`. Reeve never creates one without
//! being asked.
//!
//! On Arch with snap-pac, pacman already takes a pair around every
//! transaction, so Reeve doesn't add its own around pacman: it records the
//! pair snap-pac took.

use serde::{Deserialize, Serialize};

use crate::tools::ToolCtx;
use crate::tools::shell_exec as exec;

/// The snapshots taken around one action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapPair {
    /// Snapper config (usually `root`).
    pub config: String,
    /// Snapshot number before.
    pub pre: u64,
    /// Snapshot number after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post: Option<u64>,
}

/// The snapper config whose subvolume is `/`, looked up once per run.
pub async fn root_config(ctx: &ToolCtx) -> Option<String> {
    ctx.snapper
        .get_or_init(|| async {
            let out = exec(ctx, "command -v snapper >/dev/null && snapper --csvout list-configs --columns config,subvolume", false).await?;
            parse_configs(&out)
        })
        .await
        .clone()
}

fn parse_configs(csv: &str) -> Option<String> {
    csv.lines()
        .skip(1)
        .filter_map(|l| l.split_once(','))
        .find(|(_, sub)| sub.trim() == "/")
        .map(|(c, _)| c.trim().to_string())
}

fn clean(desc: &str) -> String {
    let d: String = desc
        .chars()
        .filter(|c| !c.is_control() && *c != '\'')
        .take(120)
        .collect();
    format!("reeve: {d}")
}

/// What came of asking snapper for the "pre" snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pre {
    /// Taken: its number.
    Taken(u64),
    /// snapper covers `/` but didn't take one: why, from snapper's own
    /// words where it gave any. Never silent: the receipt and the model
    /// both hear of it, so nobody reads "no snapshot" as "none expected".
    Failed(String),
}

/// Take the "pre" snapshot. Only called once snapper has a config for `/`
/// ([`root_config`]), so anything short of a number is a failure.
pub async fn pre(ctx: &ToolCtx, config: &str, desc: &str) -> Pre {
    pre_with(ctx, "sudo snapper", config, desc).await
}

/// [`pre`], with the program to run (`sudo snapper`; a fake in tests).
async fn pre_with(ctx: &ToolCtx, program: &str, config: &str, desc: &str) -> Pre {
    let cmd = format!(
        "{program} -c {} create --type pre --print-number --cleanup-algorithm number --userdata reeve=1 --description '{}'",
        crate::distro::quote(config),
        clean(desc)
    );
    let out = crate::tools::shell::run_command(
        ctx,
        crate::tools::shell::RunSpec {
            command: &cmd,
            cwd: &ctx.paths.home,
            timeout: std::time::Duration::from_secs(60),
            sudo: true,
            stdin: None,
        },
    )
    .await;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let failure = out.failure.as_deref().map(|f| runner_failure(f, 60));
    pre_outcome(out.code, &stdout, &stderr, failure.as_deref())
}

/// The runner's failure, worded for snapper. The runner's own text is for
/// the model's shell tool (a timeout tells it to raise `timeout_secs`),
/// which this command doesn't have; that advice must not reach the
/// receipt. Only "couldn't start" is passed through; anything else is
/// the timeout, the one other way the runner gives up.
fn runner_failure(failure: &str, timeout_secs: u64) -> String {
    if failure.starts_with("couldn't start") {
        failure.to_string()
    } else {
        format!("snapper didn't finish within {timeout_secs}s and was stopped")
    }
}

/// Read snapper's answer: a number on stdout with exit 0, or a failure
/// with the reason. Fails closed: exit 0 without a number is a failure too.
fn pre_outcome(code: Option<i32>, stdout: &str, stderr: &str, failure: Option<&str>) -> Pre {
    if code == Some(0)
        && let Ok(n) = stdout.trim().parse()
    {
        return Pre::Taken(n);
    }
    // Cleaned before the emptiness check: a line of control characters
    // alone (a stray BEL or ESC) cleans to nothing and must not become an
    // empty reason, which a reader would take for no failure at all.
    let said = failure
        .map(reason)
        .filter(|f| !f.is_empty())
        .or_else(|| stderr.lines().map(reason).rfind(|l| !l.is_empty()));
    let why = match (code, said) {
        (_, Some(said)) => said,
        (Some(0), None) => "snapper printed no snapshot number".to_string(),
        (Some(c), None) => format!("snapper exited with status {c}"),
        (None, None) => "snapper was stopped before it finished".to_string(),
    };
    Pre::Failed(reason(&why))
}

/// One line, no control characters, at most 200 characters.
pub(crate) fn reason(s: &str) -> String {
    let one: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let one = one.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 200 {
        format!("{}…", one.chars().take(199).collect::<String>())
    } else {
        one
    }
}

/// Take the matching "post" snapshot.
pub async fn post(ctx: &ToolCtx, config: &str, pre: u64, desc: &str) -> Option<u64> {
    let cmd = format!(
        "sudo snapper -c {} create --type post --pre-number {pre} --print-number --cleanup-algorithm number --userdata reeve=1 --description '{}'",
        crate::distro::quote(config),
        clean(desc)
    );
    exec(ctx, &cmd, true).await?.trim().parse().ok()
}

/// snap-pac is installed and its hooks aren't masked in `/etc/pacman.d/hooks`.
pub fn snap_pac() -> bool {
    snap_pac_in(
        std::path::Path::new("/usr/share/libalpm/hooks"),
        std::path::Path::new("/etc/pacman.d/hooks"),
    )
}

fn snap_pac_in(hooks: &std::path::Path, overrides: &std::path::Path) -> bool {
    let masked = |name: &std::ffi::OsStr| {
        std::fs::read_link(overrides.join(name))
            .is_ok_and(|t| t == std::path::Path::new("/dev/null"))
    };
    std::fs::read_dir(hooks).is_ok_and(|rd| {
        rd.flatten().any(|e| {
            let n = e.file_name();
            n.to_string_lossy().contains("snap-pac") && !masked(&n)
        })
    })
}

/// The newest snapshot number in `config`, so snap-pac's new pair can be
/// told apart afterwards. `None` when the list couldn't be read: there is
/// then no mark, and no telling which snapshots a command took.
pub async fn newest(ctx: &ToolCtx, config: &str) -> Option<u64> {
    let cmd = format!(
        "sudo snapper -c {} --csvout list --columns number",
        crate::distro::quote(config)
    );
    parse_newest(&exec(ctx, &cmd, true).await?)
}

fn parse_newest(csv: &str) -> Option<u64> {
    csv.lines()
        .skip(1)
        .filter_map(|l| l.trim().parse().ok())
        .max()
}

/// The snapshots snap-pac took after snapshot `after`: the first pre, and
/// the last post of the transactions the command ran (a repo install and
/// an AUR build are two), so `snapper undochange pre..post` covers them all.
pub async fn snap_pac_pair(ctx: &ToolCtx, config: &str, after: u64) -> Option<SnapPair> {
    let cmd = format!(
        "sudo snapper -c {} --csvout list --columns number,type,pre-number",
        crate::distro::quote(config)
    );
    let out = exec(ctx, &cmd, true).await?;
    parse_pair(&out, after).map(|(pre, post)| SnapPair {
        config: config.to_string(),
        pre,
        post,
    })
}

fn parse_pair(csv: &str, after: u64) -> Option<(u64, Option<u64>)> {
    let rows: Vec<(u64, String, Option<u64>)> = csv
        .lines()
        .skip(1)
        .filter_map(|l| {
            let mut f = l.split(',');
            let n = f.next()?.trim().parse().ok()?;
            let kind = f.next()?.trim().to_string();
            let pre = f.next().and_then(|x| x.trim().parse().ok());
            Some((n, kind, pre))
        })
        .collect();
    let pres: Vec<u64> = rows
        .iter()
        .filter(|(n, kind, _)| *n > after && kind == "pre")
        .map(|(n, ..)| *n)
        .collect();
    let pre = *pres.iter().min()?;
    let post = rows
        .iter()
        .filter(|(_, kind, p)| kind == "post" && p.is_some_and(|p| pres.contains(&p)))
        .map(|(n, ..)| *n)
        .max();
    Some((pre, post))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_pacs_pair_is_found_after_the_mark() {
        let csv = "number,type,pre-number\n0,single,\n40,pre,\n41,post,40\n42,pre,\n43,post,42\n44,pre,\n45,post,44\n";
        // Two transactions after the mark: from the first pre to the last post.
        assert_eq!(parse_pair(csv, 41), Some((42, Some(45))));
        assert_eq!(parse_pair(csv, 43), Some((44, Some(45))));
        assert_eq!(parse_pair(csv, 45), None);
        assert_eq!(
            parse_pair("number,type,pre-number\n50,pre,\n", 45),
            Some((50, None))
        );
    }

    #[test]
    fn no_list_is_no_mark() {
        // A config with only snapper's own snapshot 0 has a mark; a list
        // that failed or came back empty has none (never 0 by default,
        // which would claim every snapshot there is).
        assert_eq!(parse_newest("number\n0\n"), Some(0));
        assert_eq!(parse_newest("number\n0\n41\n7\n"), Some(41));
        assert_eq!(parse_newest(""), None);
        assert_eq!(parse_newest("number\n"), None);
    }

    #[test]
    fn a_masked_snap_pac_hook_doesnt_count() {
        let d = tempfile::tempdir().unwrap();
        let (hooks, over) = (d.path().join("hooks"), d.path().join("over"));
        std::fs::create_dir_all(&hooks).unwrap();
        std::fs::create_dir_all(&over).unwrap();
        assert!(!snap_pac_in(&hooks, &over));
        std::fs::write(hooks.join("05-snap-pac-pre.hook"), "").unwrap();
        assert!(snap_pac_in(&hooks, &over));
        std::os::unix::fs::symlink("/dev/null", over.join("05-snap-pac-pre.hook")).unwrap();
        assert!(!snap_pac_in(&hooks, &over));
    }

    #[test]
    fn a_failed_pre_says_why() {
        assert_eq!(pre_outcome(Some(0), "42\n", "", None), Pre::Taken(42));
        assert_eq!(
            pre_outcome(Some(1), "", "Creating snapshot failed.\n", None),
            Pre::Failed("Creating snapshot failed.".into())
        );
        // Exit 0 without a number isn't a snapshot.
        assert_eq!(
            pre_outcome(Some(0), "", "", None),
            Pre::Failed("snapper printed no snapshot number".into())
        );
        assert_eq!(
            pre_outcome(Some(3), "", "  \n", None),
            Pre::Failed("snapper exited with status 3".into())
        );
        assert_eq!(
            pre_outcome(None, "", "", Some("timed out after 60s")),
            Pre::Failed("timed out after 60s".into())
        );
        // A last stderr line of control characters alone is no reason:
        // fall back to the exit status, never an empty one.
        assert_eq!(
            pre_outcome(Some(1), "", "\x07\n", None),
            Pre::Failed("snapper exited with status 1".into())
        );
        assert_eq!(
            pre_outcome(Some(1), "", "Creating snapshot failed.\n\x1b\n", None),
            Pre::Failed("Creating snapshot failed.".into())
        );
        assert_eq!(
            pre_outcome(None, "", "", Some("\x07")),
            Pre::Failed("snapper was stopped before it finished".into())
        );
        let long = "x".repeat(500);
        let Pre::Failed(r) = pre_outcome(Some(1), "", &format!("a\x1b[31m{long}"), None) else {
            panic!("taken");
        };
        assert!(
            r.chars().count() <= 200 && !r.chars().any(char::is_control),
            "{r}"
        );
    }

    #[test]
    fn a_runner_timeout_is_worded_for_snapper() {
        let shell_text =
            "timed out after 60s and was stopped. For long jobs, raise timeout_secs (max 3600).";
        let r = runner_failure(shell_text, 60);
        assert_eq!(r, "snapper didn't finish within 60s and was stopped");
        let Pre::Failed(why) = pre_outcome(None, "", "", Some(&r)) else {
            panic!("taken");
        };
        assert!(!why.contains("timeout_secs"), "{why}");
        // A start failure says what it is.
        assert_eq!(
            runner_failure("couldn't start bash: no such file", 60),
            "couldn't start bash: no such file"
        );
    }

    #[tokio::test]
    async fn a_fake_snapper_printing_only_a_bell_still_gives_a_reason() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let fake = d.path().join("snapper");
        std::fs::write(&fake, "#!/bin/sh\nprintf '\\a\\n' >&2\nexit 1\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut ctx = ToolCtx::new(d.path().join("reeve"), Vec::new());
        ctx.paths.home = d.path().to_path_buf();
        let got = pre_with(&ctx, &fake.display().to_string(), "root", "install htop").await;
        assert_eq!(got, Pre::Failed("snapper exited with status 1".into()));
    }

    #[tokio::test]
    async fn a_fake_snapper_that_fails_is_a_failed_pre() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let fake = d.path().join("snapper");
        std::fs::write(
            &fake,
            "#!/bin/sh\necho 'Failure (error.something).' >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut ctx = ToolCtx::new(d.path().join("reeve"), Vec::new());
        ctx.paths.home = d.path().to_path_buf();
        let got = pre_with(&ctx, &fake.display().to_string(), "root", "install htop").await;
        assert_eq!(got, Pre::Failed("Failure (error.something).".into()));

        // And one that works is taken.
        std::fs::write(&fake, "#!/bin/sh\necho 7\n").unwrap();
        let got = pre_with(&ctx, &fake.display().to_string(), "root", "install htop").await;
        assert_eq!(got, Pre::Taken(7));
    }

    #[test]
    fn finds_the_root_config() {
        assert_eq!(
            parse_configs("config,subvolume\nhome,/home\nroot,/\n"),
            Some("root".into())
        );
        assert_eq!(parse_configs("config,subvolume\n"), None);
        assert_eq!(clean("it's\nfine"), "reeve: itsfine");
    }
}
