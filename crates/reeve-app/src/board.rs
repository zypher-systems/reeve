//! What the board reads from disk, and what the composer is about. No
//! drawing in here: each front end draws the board its own way.

use crate::view::View;

/// Read what the board shows from disk: today's spend by role and hour,
/// the month, standing orders, and memory. (The day's report comes from
/// the worker; it takes a second or two.)
pub fn read(home: &std::path::Path, memory: &reeve_core::memory::Memory) -> crate::view::Board {
    use reeve_core::ledger;
    use reeve_core::memory::{Layer, NoteStatus};
    let mut b = crate::view::Board::default();
    let today = ledger::since(home, crate::overlay::SpendRange::Day.since());
    for l in ledger::statement(&today) {
        match b.roles.iter_mut().find(|r| r.0 == l.role) {
            Some(r) => {
                r.1 += l.usd;
                r.2 += l.calls;
            }
            None => b.roles.push((l.role.clone(), l.usd, l.calls)),
        }
    }
    b.roles.sort_by(|a, b| b.1.total_cmp(&a.1));
    b.hours = vec![0.0; 24];
    for r in &today {
        let h =
            r.ts.with_timezone(&crate::view::offset())
                .format("%H")
                .to_string();
        if let Ok(h) = h.parse::<usize>() {
            b.hours[h.min(23)] += r.usd.unwrap_or(0.0);
        }
    }
    let month = ledger::since(home, crate::overlay::SpendRange::Month.since());
    let input: u64 = month.iter().map(|r| r.usage.input_tokens).sum();
    let cached: u64 = month.iter().map(|r| r.usage.cached_tokens).sum();
    b.month = (month.iter().filter_map(|r| r.usd).sum(), month.len() as u64);
    b.cached = (input > 0).then(|| cached as f64 / input as f64);
    b.orders = reeve_core::orders::Orders::new(home)
        .load()
        .0
        .iter()
        .map(|o| {
            let mut when = Vec::new();
            if let Some(s) = &o.trigger.schedule {
                when.push(s.clone());
            }
            if !o.trigger.findings.is_empty() {
                when.push("on findings".to_string());
            }
            (o.name.clone(), o.enabled, when.join(" · "))
        })
        .collect();
    let all = memory.all();
    let mut notes: Vec<&reeve_core::memory::Note> = Vec::new();
    for n in &all {
        if n.status == NoteStatus::Retired {
            continue;
        }
        let i = match n.layer {
            Layer::Facts => 0,
            Layer::Runbooks => 1,
            Layer::Preferences => 2,
            Layer::Baselines => 3,
        };
        b.layers[i] += 1;
        if n.layer != Layer::Baselines {
            notes.push(n);
        }
    }
    notes.sort_by(|a, b| b.observed.cmp(&a.observed));
    b.notes = notes
        .into_iter()
        .take(8)
        .map(|n| {
            (
                n.title.clone(),
                matches!(n.status, NoteStatus::New | NoteStatus::Pending),
            )
        })
        .collect();
    b
}

/// A receipt in a few words: its tool and target.
pub fn receipt_title(r: &reeve_core::receipts::Receipt) -> String {
    let target = r.target();
    if target.is_empty() {
        r.tool.clone()
    } else {
        format!("{} {target}", r.tool)
    }
}

/// Reeve's last words this session, for the board's composer.
pub fn last_reeve(v: &View) -> Option<&crate::view::Entry> {
    v.entries
        .iter()
        .rev()
        .find(|e| e.who == crate::view::Speaker::Reeve && !e.text.trim().is_empty())
}

/// What a question typed on a tile's screen is about.
pub fn context(v: &View) -> Option<String> {
    use crate::overlay::{Need, Overlay};
    let top = v.overlays.first()?;
    Some(match top {
        Overlay::Findings(p) => format!("the finding \"{}\"", p.selected()?.title),
        Overlay::Needs(p) => match p.selected()? {
            Need::Approval => format!("the approval \"{}\"", v.approval.as_ref()?.req.summary),
            Need::Fix(i) => format!("the drafted fix for \"{}\"", p.fixes.get(i)?.title),
            Need::Reboot => format!("rebooting into kernel {}", p.reboot.clone()?),
        },
        Overlay::Receipts(p) => {
            let r = p.selected()?;
            format!("receipt #{} ({})", r.seq, receipt_title(r))
        }
        Overlay::Spend(p) => format!("spending this {}", p.range.label()),
        Overlay::System(p) if p.changed => {
            format!("what changed on this machine in the last {} day(s)", p.days)
        }
        Overlay::System(_) => "this machine's health".into(),
        Overlay::Orders(p) => format!("the standing order \"{}\"", p.selected()?.name),
        Overlay::Memory(p) => format!("the memory note \"{}\"", p.selected()?.title),
        _ => return None,
    })
}

/// The composer's context chip: a short `about:`.
pub fn chip(v: &View) -> Option<String> {
    use crate::overlay::{Need, Overlay};
    let top = v.overlays.first()?;
    Some(match top {
        Overlay::Findings(p) => p.selected()?.title.clone(),
        Overlay::Needs(p) => match p.selected()? {
            Need::Approval => "this approval".into(),
            Need::Fix(i) => p.fixes.get(i)?.title.clone(),
            Need::Reboot => "the reboot".into(),
        },
        Overlay::Receipts(p) => format!("receipt #{}", p.selected()?.seq),
        Overlay::Spend(_) => "spend".into(),
        Overlay::System(p) if p.changed => "what changed".into(),
        Overlay::System(_) => "health".into(),
        Overlay::Orders(p) => p.selected()?.name.clone(),
        Overlay::Memory(p) => p.selected()?.title.clone(),
        _ => return None,
    })
}

/// Live findings with a drafted fix.
pub fn fixes(v: &View) -> Vec<&reeve_core::findings::Finding> {
    v.findings
        .iter()
        .filter(|f| f.is_live() && f.proposal.is_some())
        .collect()
}

/// Findings, worst first, then the most frequent.
pub fn worst_first(v: &View) -> Vec<&reeve_core::findings::Finding> {
    let mut out: Vec<&reeve_core::findings::Finding> =
        v.findings.iter().filter(|f| f.is_live()).collect();
    out.sort_by(|a, b| b.severity.cmp(&a.severity).then(b.count.cmp(&a.count)));
    out
}
