//! The safety facts both front ends show, worked out once: what an approval
//! card says about the verified change and rolling it back, which of its
//! detail lines are code (an AUR package's PKGBUILD), what a receipt says
//! about its change, snapshots and hash chain, and why a finding has no
//! drafted fix. The TUI draws these words as they are; the window shows the
//! same words, so neither side works them out again.

use reeve_core::agent::ApprovalRequest;
use reeve_core::findings::Finding;
use reeve_core::receipts::Receipt;

/// The label before a verified change's goal.
pub const VERIFIED_CHANGE: &str = "verified change";
/// The label before a verified change's checks.
pub const CHECKS: &str = "checks";

/// The verified change (transaction) an approval belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// What the changes are for.
    pub goal: String,
    /// What must be true afterwards, described.
    pub checks: Vec<String>,
}

/// What happens to this step if it goes wrong: the card's last line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rollback {
    /// Part of a verified change and undoable: a failed check puts it back.
    Automatic,
    /// Part of a verified change, but this step can't be put back.
    NotThisStep,
    /// On its own, and a copy is kept for its receipt's undo.
    CopyKept,
    /// On its own, and nothing can put it back.
    CantUndo,
}

impl Rollback {
    pub fn of(r: &ApprovalRequest) -> Self {
        match (r.txn.is_some(), r.undoable) {
            (true, true) => Rollback::Automatic,
            (true, false) => Rollback::NotThisStep,
            (false, true) => Rollback::CopyKept,
            (false, false) => Rollback::CantUndo,
        }
    }

    /// The line, as both cards say it.
    pub fn text(self) -> &'static str {
        match self {
            Rollback::Automatic => "rolled back automatically if a check fails",
            Rollback::NotThisStep => {
                "this step can't be rolled back if a check fails; the rest can"
            }
            Rollback::CopyKept => "a copy is kept: you can undo this from its receipt",
            Rollback::CantUndo => "Reeve can't undo this; the receipt records what ran",
        }
    }

    /// The step can be put back (drawn as ↶; otherwise as a warning, !).
    pub fn safe(self) -> bool {
        matches!(self, Rollback::Automatic | Rollback::CopyKept)
    }

    /// The window's name for it.
    pub fn id(self) -> &'static str {
        match self {
            Rollback::Automatic => "automatic",
            Rollback::NotThisStep => "not_this_step",
            Rollback::CopyKept => "copy_kept",
            Rollback::CantUndo => "cant_undo",
        }
    }
}

/// One of an approval's detail lines: a sentence, or a line of code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    /// Plain words (a standing order, the AUR warning): reflowed to fit.
    Words(String),
    /// A line of code (a PKGBUILD), tabs as four spaces: cut, never
    /// reflowed.
    Code(String),
}

impl Detail {
    pub fn of(line: &str) -> Self {
        match line.strip_prefix(reeve_core::pacman::CODE) {
            Some(src) => Detail::Code(src.replace('\t', "    ")),
            None => Detail::Words(line.to_string()),
        }
    }
}

/// What an approval card shows beyond the step itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub verified: Option<Verified>,
    pub rollback: Rollback,
    pub details: Vec<Detail>,
}

impl Card {
    pub fn of(r: &ApprovalRequest) -> Self {
        Card {
            verified: r.txn.as_ref().map(|t| Verified {
                goal: t.goal.clone(),
                checks: t.checks.clone(),
            }),
            rollback: Rollback::of(r),
            details: r.details.iter().map(|d| Detail::of(d)).collect(),
        }
    }
}

/// A receipt's snapshot line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Snapshot {
    /// `snapper root #12..#13` (`#?` for an after that wasn't taken).
    Taken(String),
    /// snapper covers `/` but took none: `snapshot failed: why`. Not the
    /// same as none at all.
    Failed(String),
}

/// What a receipt's detail says beyond what ran and how it went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptFacts {
    /// The verified change it belongs to: its transaction id.
    pub txn: Option<String>,
    /// Why the policy put it at its tier, joined with ` · `.
    pub risk: Option<String>,
    pub snapshot: Option<Snapshot>,
    /// The previous receipt's hash (empty for the first).
    pub prev: String,
    /// This receipt's hash.
    pub hash: String,
    /// Its arguments as recorded (file contents as their size and hash).
    pub args: String,
}

impl ReceiptFacts {
    pub fn of(r: &Receipt) -> Self {
        let snapshot = match &r.snapshot {
            Some(sp) => {
                let post = sp.post.map_or("?".to_string(), |n| n.to_string());
                Some(Snapshot::Taken(format!(
                    "snapper {} #{}..#{post}",
                    sp.config, sp.pre
                )))
            }
            None => r
                .snapshot_failure()
                .map(|why| Snapshot::Failed(format!("snapshot failed: {why}"))),
        };
        ReceiptFacts {
            txn: r.txn.clone(),
            risk: (!r.reasons.is_empty()).then(|| r.reasons.join(" · ")),
            snapshot,
            prev: r.prev.clone(),
            hash: r.hash.clone(),
            args: r.args.to_string(),
        }
    }

    /// `prev 0123456789ab…`: the chain line's short form.
    pub fn prev_short(&self) -> String {
        format!("prev {}…", self.prev.get(..12).unwrap_or(""))
    }

    /// `this 0123456789ab…`.
    pub fn hash_short(&self) -> String {
        format!("this {}…", self.hash.get(..12).unwrap_or(""))
    }
}

/// Why a finding has no drafted fix (`no draft: the budget is spent`),
/// only while it has none.
pub fn draft_note(f: &Finding) -> Option<String> {
    if f.proposal.is_some() {
        return None;
    }
    f.draft_note.as_ref().map(|n| format!("no draft: {n}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_core::policy::Tier;
    use reeve_core::snapshots::SnapPair;
    use reeve_core::txn::TxnBrief;

    fn req(txn: bool, undoable: bool) -> ApprovalRequest {
        ApprovalRequest {
            tool: "pkg_install".into(),
            summary: "install htop".into(),
            tier: Tier::T2,
            reasons: vec![],
            sudo: true,
            why: None,
            preview: None,
            undoable,
            can_allow_session: false,
            session_scope: None,
            can_allow_turn: false,
            command: None,
            paths: vec![],
            txn: txn.then(|| TxnBrief {
                goal: "get htop working".into(),
                checks: vec!["htop --version exits 0".into()],
            }),
            details: vec![],
        }
    }

    #[test]
    fn the_rollback_line_follows_the_change_and_the_undo() {
        let line = |t, u| Card::of(&req(t, u)).rollback;
        assert_eq!(line(true, true), Rollback::Automatic);
        assert_eq!(line(true, false), Rollback::NotThisStep);
        assert_eq!(line(false, true), Rollback::CopyKept);
        assert_eq!(line(false, false), Rollback::CantUndo);
        assert_eq!(
            Rollback::Automatic.text(),
            "rolled back automatically if a check fails"
        );
        assert!(Rollback::Automatic.safe() && Rollback::CopyKept.safe());
        assert!(!Rollback::NotThisStep.safe() && !Rollback::CantUndo.safe());
    }

    #[test]
    fn the_card_carries_the_verified_change() {
        let c = Card::of(&req(true, true));
        let v = c.verified.unwrap();
        assert_eq!(v.goal, "get htop working");
        assert_eq!(v.checks, ["htop --version exits 0"]);
        assert_eq!(Card::of(&req(false, true)).verified, None);
    }

    #[test]
    fn pkgbuild_lines_are_code_and_the_rest_are_words() {
        let mut r = req(false, false);
        r.details = reeve_core::pacman::aur_details(
            &[("yay".into(), "pkgname=yay\n\tmake".into())],
            "paru",
        );
        let c = Card::of(&r);
        assert!(matches!(&c.details[0], Detail::Words(w) if w.starts_with("AUR:")));
        assert_eq!(c.details[1], Detail::Words("── PKGBUILD: yay ──".into()));
        assert_eq!(c.details[2], Detail::Code("pkgname=yay".into()));
        assert_eq!(
            c.details[3],
            Detail::Code("    make".into()),
            "tabs as spaces"
        );
    }

    fn receipt() -> Receipt {
        let mut r = Receipt::draft(
            "s1",
            "pkg_install",
            serde_json::json!({"packages": ["htop"]}),
            Tier::T2,
        );
        r.prev = "0123456789abcdef".into();
        r.hash = "fedcba9876543210".into();
        r
    }

    #[test]
    fn a_receipt_says_its_change_snapshots_and_chain() {
        let mut r = receipt();
        r.txn = Some("tx-7".into());
        r.reasons = vec!["installs a package".into(), "as root".into()];
        r.snapshot = Some(SnapPair {
            config: "root".into(),
            pre: 12,
            post: Some(13),
        });
        let f = ReceiptFacts::of(&r);
        assert_eq!(f.txn.as_deref(), Some("tx-7"));
        assert_eq!(f.risk.as_deref(), Some("installs a package · as root"));
        assert_eq!(
            f.snapshot,
            Some(Snapshot::Taken("snapper root #12..#13".into()))
        );
        assert_eq!(f.prev_short(), "prev 0123456789ab…");
        assert_eq!(f.hash_short(), "this fedcba987654…");
        assert_eq!(f.args, r#"{"packages":["htop"]}"#);
        r.snapshot.as_mut().unwrap().post = None;
        assert_eq!(
            ReceiptFacts::of(&r).snapshot,
            Some(Snapshot::Taken("snapper root #12..#?".into()))
        );
    }

    #[test]
    fn a_failed_snapshot_is_said_and_none_is_silent() {
        let mut r = receipt();
        assert_eq!(ReceiptFacts::of(&r).snapshot, None);
        assert_eq!(ReceiptFacts::of(&r).risk, None);
        r.snapshot_failed = Some("Creating snapshot failed.".into());
        assert_eq!(
            ReceiptFacts::of(&r).snapshot,
            Some(Snapshot::Failed(
                "snapshot failed: Creating snapshot failed.".into()
            ))
        );
    }

    #[test]
    fn the_draft_note_shows_only_without_a_draft() {
        let mut f: Finding = serde_json::from_value(serde_json::json!({
            "id": "f1", "severity": "warning", "title": "t",
            "detail": "", "first_seen": "2026-12-01T00:00:00Z",
            "last_seen": "2026-12-01T00:00:00Z", "count": 1, "status": "open",
        }))
        .unwrap();
        assert_eq!(draft_note(&f), None);
        f.draft_note = Some("the drafter's budget is spent".into());
        assert_eq!(
            draft_note(&f).as_deref(),
            Some("no draft: the drafter's budget is spent")
        );
        f.proposal = Some(reeve_core::findings::Proposal {
            text: "restart it".into(),
            drafted_at: f.first_seen,
            model: "m".into(),
            usd: None,
        });
        assert_eq!(draft_note(&f), None, "a draft says itself");
    }
}
