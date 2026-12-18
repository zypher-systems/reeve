//! Desktop notifications through `notify-send` (libnotify), which every
//! Linux desktop ships. Rate-limited by the daemon.

use reeve_core::findings::{Finding, Severity};

/// Tell the desktop about findings. One finding gets its own notification;
/// several are summed up in one.
pub fn send(findings: &[&Finding]) {
    let Some(worst) = findings.iter().map(|f| f.severity).max() else {
        return;
    };
    let Some((summary, body)) = findings_text(findings) else {
        return;
    };
    let urgency = match worst {
        Severity::Critical => "critical",
        Severity::Warning => "normal",
        Severity::Info => "low",
    };
    let icon = match worst {
        Severity::Critical => "dialog-error",
        Severity::Warning => "dialog-warning",
        Severity::Info => "dialog-information",
    };
    let _ = std::process::Command::new("notify-send")
        .args([
            "--app-name=Reeve",
            &format!("--urgency={urgency}"),
            &format!("--icon={icon}"),
            &summary,
            &body,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or("")
}

// What the popups say. They are read before either front end is open, so
// they name the place in words both share (Findings, Standing orders), never
// a key or command that only one of them has.

/// The line every findings popup ends with.
pub const REVIEW_FINDINGS: &str = "Open Reeve's Findings to review.";

/// The popup for new findings: one gets its own, several are summed up.
/// `None` when there are none.
pub fn findings_text(findings: &[&Finding]) -> Option<(String, String)> {
    match findings {
        [] => None,
        [one] => Some((
            format!("Reeve: {}", one.title),
            format!("{}\n{REVIEW_FINDINGS}", first_line(&one.detail)),
        )),
        many => Some((
            format!("Reeve: {} things need a look", many.len()),
            many.iter()
                .take(5)
                .map(|f| format!("• {}", f.title))
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
                + REVIEW_FINDINGS,
        )),
    }
}

/// The popup when the drafter has written a fix: its title, and the first
/// line of the plan.
pub fn fix_ready_text(title: &str, plan: &str) -> (String, String) {
    let first = plan
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default();
    (
        format!("Reeve has a fix ready: {title}"),
        format!("{first}\nOpen Reeve's Findings to review the fix and use it."),
    )
}

/// The popup after a standing order's run, by its status.
pub fn order_ran_text(
    name: &str,
    status: &str,
    summary_line: &str,
    receipts: usize,
) -> (String, String) {
    let title = match status {
        "done" => format!("Reeve did: {name}"),
        "blocked" | "rolled_back" => format!("Reeve has a proposal: {name}"),
        _ => format!("Reeve couldn't: {name}"),
    };
    let tail = match status {
        "blocked" | "rolled_back" => "open Reeve's Findings to review its proposal",
        _ => "open Reeve's Standing orders to review",
    };
    (
        title,
        format!("{summary_line}\n{receipts} receipts · {tail}"),
    )
}

/// A plain notification (standing orders reporting back).
pub fn plain(summary: &str, body: &str, urgent: bool) {
    let _ = std::process::Command::new("notify-send")
        .args([
            "--app-name=Reeve",
            if urgent {
                "--urgency=critical"
            } else {
                "--urgency=normal"
            },
            "--icon=dialog-information",
            summary,
            body,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_core::findings::FindingStatus;

    fn finding(title: &str, detail: &str) -> Finding {
        Finding {
            id: format!("disk:{title}"),
            severity: Severity::Warning,
            title: title.into(),
            detail: detail.into(),
            evidence: Vec::new(),
            first_seen: chrono::Utc::now(),
            last_seen: chrono::Utc::now(),
            count: 1,
            status: FindingStatus::Open,
            resolved_at: None,
            notified_at: None,
            notified_severity: None,
            proposal: None,
            draft_note: None,
        }
    }

    /// Keys and commands that only one front end has. A popup is read
    /// before either is open, and the window has no `p` or F-keys.
    fn only_one_front_end_has(text: &str) {
        for bad in [
            "/findings",
            "/orders",
            "/receipts",
            "then p",
            "`p`",
            "`e`",
            "(F",
        ] {
            assert!(!text.contains(bad), "{bad:?} in {text:?}");
        }
    }

    /// What the popups say, word for word.
    #[test]
    fn the_popups_read_the_same_in_both_front_ends() {
        let a = finding("/ is 93% full", "Used 465 of 500 GB.\nGrowing 2 GB a day.");
        let b = finding("sshd failed", "It exited with status 255.");
        assert_eq!(findings_text(&[]), None);
        assert_eq!(
            findings_text(&[&a]).unwrap(),
            (
                "Reeve: / is 93% full".to_string(),
                "Used 465 of 500 GB.\nOpen Reeve's Findings to review.".to_string()
            )
        );
        assert_eq!(
            findings_text(&[&a, &b]).unwrap(),
            (
                "Reeve: 2 things need a look".to_string(),
                "• / is 93% full\n• sshd failed\nOpen Reeve's Findings to review.".to_string()
            )
        );
        assert_eq!(
            fix_ready_text("sshd failed", "\n\nRestart sshd after fixing its config.\n2. …"),
            (
                "Reeve has a fix ready: sshd failed".to_string(),
                "Restart sshd after fixing its config.\nOpen Reeve's Findings to review the fix and use it."
                    .to_string()
            )
        );
        assert_eq!(
            fix_ready_text("x", "").1,
            "\nOpen Reeve's Findings to review the fix and use it."
        );
        assert_eq!(
            order_ran_text("Clear the cache", "done", "Freed 1.2 GB.", 2),
            (
                "Reeve did: Clear the cache".to_string(),
                "Freed 1.2 GB.\n2 receipts · open Reeve's Standing orders to review".to_string()
            )
        );
        assert_eq!(
            order_ran_text("Clear the cache", "blocked", "It needed root.", 0),
            (
                "Reeve has a proposal: Clear the cache".to_string(),
                "It needed root.\n0 receipts · open Reeve's Findings to review its proposal"
                    .to_string()
            )
        );
        assert_eq!(
            order_ran_text("Clear the cache", "failed", "No model.", 0).0,
            "Reeve couldn't: Clear the cache"
        );
        let mut all = vec![
            findings_text(&[&a]).unwrap(),
            findings_text(&[&a, &b]).unwrap(),
            fix_ready_text("t", "p"),
        ];
        for s in ["done", "blocked", "rolled_back", "failed"] {
            all.push(order_ran_text("n", s, "s", 1));
        }
        for (summary, body) in all {
            only_one_front_end_has(&summary);
            only_one_front_end_has(&body);
        }
        // A proposal a standing order leaves is read in Findings too.
        only_one_front_end_has(crate::orders::BLOCKED_TAIL);
        only_one_front_end_has(crate::orders::ROLLED_BACK_TAIL);
    }
}
