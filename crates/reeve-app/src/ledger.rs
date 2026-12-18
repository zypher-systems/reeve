//! The chat as a ledger, for every front end: which entries a verified
//! change brackets, what its opening and closing lines say, and each
//! round's tokens and the session's running total. The TUI's ledger and
//! the window's chat both read these, so they say the same words.

use reeve_core::receipts::Status;
use reeve_core::spend::{Usage, format_tokens, format_usd};

use crate::view::{Entry, RoundCost, Speaker, ToolView};

/// Where an entry sits relative to a verified change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    /// Not in one.
    Outside,
    /// The change opens: what it's for, and the checks it will run.
    Begin { goal: String, checks: Vec<String> },
    /// A step (or anything said) inside an open change.
    Inside,
    /// The change closes: kept or rolled back.
    End {
        ok: bool,
        /// `verified · kept` or `failed · rolled back`.
        word: &'static str,
        /// What the checks said.
        rest: String,
        /// Its receipt.
        seq: Option<u64>,
    },
}

/// The opening of a verified change, if this tool call is one.
pub fn begin(tv: &ToolView) -> Option<(String, Vec<String>)> {
    if tv.tool != "change_begin" || tv.status == Some(Status::Error) {
        return None;
    }
    let goal = tv
        .summary
        .trim_start_matches("verified change: ")
        .to_string();
    let checks = tv
        .result
        .trim_start_matches("will check: ")
        .split("; ")
        .filter(|c| !c.trim().is_empty())
        .map(str::to_string)
        .collect();
    Some((goal, checks))
}

/// The close of a verified change, once it's settled.
pub fn end(tv: &ToolView) -> Option<Mark> {
    if tv.tool != "change_commit" || tv.status.is_none() {
        return None;
    }
    let ok = tv.status == Some(Status::Ok);
    let (word, rest) = if ok {
        (
            "verified · kept",
            tv.result.trim_start_matches("verified: ").to_string(),
        )
    } else {
        ("failed · rolled back", tv.result.clone())
    };
    Some(Mark::End {
        ok,
        word,
        rest,
        seq: tv.seq,
    })
}

/// Each entry's mark, in order.
pub fn marks(entries: &[Entry]) -> Vec<Mark> {
    let mut open = false;
    entries
        .iter()
        .map(|e| {
            let tool = e.tool.as_ref().filter(|_| e.who == Speaker::Tool);
            if let Some((goal, checks)) = tool.and_then(begin) {
                open = true;
                return Mark::Begin { goal, checks };
            }
            if let Some(m) = tool.and_then(end) {
                open = false;
                return m;
            }
            if open { Mark::Inside } else { Mark::Outside }
        })
        .collect()
}

/// `12.4k in · 310 out`.
pub fn tokens(u: &Usage) -> String {
    format!(
        "{} in · {} out",
        format_tokens(u.input_tokens),
        format_tokens(u.output_tokens)
    )
}

/// A round's money as the ledger shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundText {
    /// `$0.0123`.
    pub cost: String,
    /// `12.4k in · 310 out` (empty when no tokens are known, as for a
    /// drafted fix, which is paid from its own budget).
    pub tokens: String,
    /// The session's total after it, or `own budget` for reeved's and the
    /// drafter's spend.
    pub session: String,
}

/// What an entry's round cost, in words.
pub fn round(e: &Entry) -> Option<RoundText> {
    let c: RoundCost = e.cost?;
    let own = matches!(e.who, Speaker::Reeved | Speaker::Drafter);
    let none = c.usage.input_tokens == 0 && c.usage.output_tokens == 0;
    Some(RoundText {
        cost: format_usd(c.usd),
        tokens: if own && none {
            String::new()
        } else {
            tokens(&c.usage)
        },
        session: if own {
            "own budget".into()
        } else {
            format_usd(Some(c.session))
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_core::policy::Tier;

    fn tool(name: &str, status: Option<Status>, summary: &str, result: &str) -> Entry {
        Entry {
            who: Speaker::Tool,
            text: String::new(),
            at: crate::view::now(),
            transient: false,
            no_model: false,
            tool: Some(ToolView {
                id: name.into(),
                tool: name.into(),
                tier: Tier::T1,
                summary: summary.into(),
                status,
                result: result.into(),
                diff: None,
                output: None,
                seq: Some(7),
                undoable: false,
                approved_by: None,
            }),
            cost: None,
        }
    }

    #[test]
    fn a_verified_change_brackets_its_steps() {
        let entries = vec![
            tool("fs_read", Some(Status::Ok), "read", ""),
            tool(
                "change_begin",
                Some(Status::Ok),
                "verified change: fix dns",
                "will check: dig works; resolv ok",
            ),
            tool("fs_edit", Some(Status::Ok), "edit", ""),
            tool(
                "change_commit",
                Some(Status::Ok),
                "commit",
                "verified: 2 of 2 checks",
            ),
            tool("fs_read", Some(Status::Ok), "read", ""),
        ];
        let m = marks(&entries);
        assert_eq!(m[0], Mark::Outside);
        assert_eq!(
            m[1],
            Mark::Begin {
                goal: "fix dns".into(),
                checks: vec!["dig works".into(), "resolv ok".into()]
            }
        );
        assert_eq!(m[2], Mark::Inside);
        assert_eq!(
            m[3],
            Mark::End {
                ok: true,
                word: "verified · kept",
                rest: "2 of 2 checks".into(),
                seq: Some(7)
            }
        );
        assert_eq!(m[4], Mark::Outside);
    }

    #[test]
    fn a_failed_begin_opens_nothing_and_a_rollback_says_so() {
        let entries = vec![
            tool(
                "change_begin",
                Some(Status::Error),
                "verified change: x",
                "",
            ),
            tool("fs_edit", Some(Status::Ok), "edit", ""),
            tool("change_commit", Some(Status::Error), "c", "check 1 failed"),
        ];
        let m = marks(&entries);
        assert_eq!(m[0], Mark::Outside);
        assert_eq!(m[1], Mark::Outside);
        assert!(matches!(
            &m[2],
            Mark::End { ok: false, word: "failed · rolled back", rest, .. } if rest == "check 1 failed"
        ));
    }

    #[test]
    fn a_round_says_its_tokens_and_the_running_total() {
        let mut e = tool("fs_read", None, "", "");
        e.who = Speaker::Reeve;
        e.cost = Some(RoundCost {
            usd: Some(0.0123),
            usage: Usage {
                input_tokens: 12_400,
                output_tokens: 310,
                ..Default::default()
            },
            session: 1.5,
        });
        let r = round(&e).unwrap();
        assert_eq!(r.cost, "$0.0123");
        assert_eq!(r.tokens, "12.4k in · 310 out");
        assert_eq!(r.session, "$1.50");
        e.who = Speaker::Drafter;
        e.cost = Some(RoundCost {
            usd: Some(0.02),
            usage: Usage::default(),
            session: 0.0,
        });
        let r = round(&e).unwrap();
        assert_eq!(r.tokens, "");
        assert_eq!(r.session, "own budget");
    }
}
