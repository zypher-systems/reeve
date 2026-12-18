//! The approval card's keys: one table for every front end. The TUI draws
//! its key line from it and the controller answers from it; the window
//! answers the same keys on a focused card and shows the same words.

use reeve_core::agent::{ApprovalRequest, Decision};
use reeve_core::policy::Tier;

use crate::key::KeyCode;

/// What a key on the card does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Yes to this one step.
    Approve,
    /// Yes to the rest of this verified change.
    AllowChange,
    /// Yes to the rest of this request.
    AllowTurn,
    /// Yes to this kind of step for the session.
    AllowSession,
    /// No.
    Deny,
    /// Open the "why not" line (no answer yet).
    SayWhy,
}

impl Answer {
    /// The name the window's answer command takes (`approve`, `deny`, …).
    /// `None` for [`Answer::SayWhy`], which answers nothing.
    pub fn name(self) -> Option<&'static str> {
        Some(match self {
            Answer::Approve => "approve",
            Answer::AllowChange => "allow_change",
            Answer::AllowTurn => "allow_turn",
            Answer::AllowSession => "allow_session",
            Answer::Deny => "deny",
            Answer::SayWhy => return None,
        })
    }
}

/// One row of the table: the keys that do it (the first is the one the
/// TUI names), what it does, and the words for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalKey {
    pub keys: &'static [KeyCode],
    pub answer: Answer,
    pub label: &'static str,
}

/// The keys for this request, in the order the TUI shows them. At the
/// safeguard floor (T3) no single key answers: "yes" is typed out, so the
/// table holds only Esc (no) and Tab (say why not).
pub fn keys(r: &ApprovalRequest) -> Vec<ApprovalKey> {
    let row = |keys, answer, label| ApprovalKey {
        keys,
        answer,
        label,
    };
    let mut out = Vec::new();
    if r.tier != Tier::T3 {
        out.push(row(
            &[KeyCode::Enter, KeyCode::Char('y')],
            Answer::Approve,
            "approve",
        ));
        if r.txn.is_some() {
            out.push(row(
                &[KeyCode::Char('a')],
                Answer::AllowChange,
                "yes to the rest of this change",
            ));
        } else if r.can_allow_turn {
            out.push(row(
                &[KeyCode::Char('a')],
                Answer::AllowTurn,
                "yes to the rest of this request",
            ));
        }
        if r.can_allow_session {
            out.push(row(
                &[KeyCode::Char('s')],
                Answer::AllowSession,
                "this session",
            ));
        }
        out.push(row(
            &[KeyCode::Char('n'), KeyCode::Esc],
            Answer::Deny,
            "deny",
        ));
    } else {
        out.push(row(&[KeyCode::Esc], Answer::Deny, "deny"));
    }
    out.push(row(&[KeyCode::Tab], Answer::SayWhy, "say why not"));
    out
}

/// What `code` does on this request's card, if anything.
pub fn answer_for(r: &ApprovalRequest, code: KeyCode) -> Option<Answer> {
    keys(r)
        .into_iter()
        .find(|k| k.keys.contains(&code))
        .map(|k| k.answer)
}

/// The decision an answer makes; `None` for [`Answer::SayWhy`].
pub fn decision(a: Answer) -> Option<Decision> {
    Some(match a {
        Answer::Approve => Decision::Approve,
        Answer::AllowChange => Decision::AllowChange,
        Answer::AllowTurn => Decision::AllowTurn,
        Answer::AllowSession => Decision::AllowSession,
        Answer::Deny => Decision::Deny(None),
        Answer::SayWhy => return None,
    })
}

/// A key's name as the TUI prints it: `⏎`, `esc`, `tab`, `y`.
pub fn key_name(code: KeyCode) -> String {
    match code {
        KeyCode::Enter => "⏎".into(),
        KeyCode::Esc => "esc".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::Char(c) => c.to_string(),
        other => format!("{other:?}").to_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(tier: Tier) -> ApprovalRequest {
        ApprovalRequest {
            tool: "fs_edit".into(),
            summary: "edit ~/.bashrc".into(),
            tier,
            reasons: vec![],
            sudo: false,
            why: None,
            preview: None,
            undoable: true,
            can_allow_session: true,
            session_scope: None,
            can_allow_turn: true,
            txn: None,
            command: None,
            paths: vec![],
            details: vec![],
        }
    }

    #[test]
    fn y_and_enter_approve_a_and_s_widen_n_and_esc_deny() {
        let r = req(Tier::T1);
        assert_eq!(answer_for(&r, KeyCode::Char('y')), Some(Answer::Approve));
        assert_eq!(answer_for(&r, KeyCode::Enter), Some(Answer::Approve));
        assert_eq!(answer_for(&r, KeyCode::Char('a')), Some(Answer::AllowTurn));
        assert_eq!(
            answer_for(&r, KeyCode::Char('s')),
            Some(Answer::AllowSession)
        );
        assert_eq!(answer_for(&r, KeyCode::Char('n')), Some(Answer::Deny));
        assert_eq!(answer_for(&r, KeyCode::Esc), Some(Answer::Deny));
        assert_eq!(answer_for(&r, KeyCode::Tab), Some(Answer::SayWhy));
        assert_eq!(answer_for(&r, KeyCode::Char('q')), None);
        let labels: Vec<_> = keys(&r)
            .iter()
            .map(|k| format!("{} {}", key_name(k.keys[0]), k.label))
            .collect();
        assert_eq!(
            labels,
            [
                "⏎ approve",
                "a yes to the rest of this request",
                "s this session",
                "n deny",
                "tab say why not"
            ]
        );
    }

    #[test]
    fn a_covers_the_change_when_there_is_one_and_nothing_when_not_offered() {
        let mut r = req(Tier::T2);
        r.txn = Some(reeve_core::txn::TxnBrief {
            goal: "fix dns".into(),
            checks: vec![],
        });
        assert_eq!(
            answer_for(&r, KeyCode::Char('a')),
            Some(Answer::AllowChange)
        );
        r.txn = None;
        r.can_allow_turn = false;
        r.can_allow_session = false;
        assert_eq!(answer_for(&r, KeyCode::Char('a')), None);
        assert_eq!(answer_for(&r, KeyCode::Char('s')), None);
    }

    #[test]
    fn the_floor_takes_no_single_key() {
        let r = req(Tier::T3);
        for c in ['y', 'a', 's', 'n'] {
            assert_eq!(answer_for(&r, KeyCode::Char(c)), None, "{c}");
        }
        assert_eq!(answer_for(&r, KeyCode::Enter), None);
        assert_eq!(answer_for(&r, KeyCode::Esc), Some(Answer::Deny));
    }
}
