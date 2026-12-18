// Reeve's window: each area opened in full, and Settings. Uses the helpers
// in app.js (el, svg, icon, call, open, markdown, diffView, tierPill, usd…).
// What the person has chosen on a page (the selected row, a filter, a tab)
// lives in `ui` so a redraw keeps it.
"use strict";

const ui = {
  // `chain` is the receipt whose "Hashes and arguments" fold is open, so a
  // rebuild (typing in the filter, a new receipt) leaves it open.
  activity: { sel: null, filter: "all", q: "", chain: null },
  findings: { sel: null, filter: "live", q: "" },
  // `sel` is "<layer>/<id>": note ids are unique only within a layer.
  // Memory's and orders' `sel` mark a search hit; nothing on those pages
  // selects, so the mark lasts only while the page stays open (see
  // forgetReveals). `open` unfolds the hit's note on the reveal's own
  // redraw and no other: a later rebuild leaves it as drawn by default.
  memory: { tab: "facts", sel: null, open: null },
  orders: { sel: null },
  // `addrFor` is the connection whose address is being edited; `last` the
  // section of the last change sent, where its note shows.
  settings: { keyFor: null, q: "", addrFor: null, last: "spend" },
};

const act = (what) => call("act", { action: what });

// ── shared pieces ─────────────────────────────────────────────────────────

// The controller's notes name the TUI's keys here and there; the window
// says where the button is instead.
const TUI_HINTS = [[/ · u undoes it$/, " · undo it from Activity"], [/\(\/observer\)/g, "(Start reeved)"]];
function noteLine(n) {
  if (!n) return null;
  let text = n.text;
  for (const [re, to] of TUI_HINTS) text = text.replace(re, to);
  return el("div", { class: "area-note " + (n.ok ? "ok" : "err") }, text);
}

function head(title, sub, ...right) {
  return el(
    "div",
    { class: "area-head" },
    el("div", {}, el("h1", {}, title), sub ? el("p", { class: "area-sub" }, sub) : null),
    el("div", { class: "area-tools" }, ...right),
  );
}

function segmented(options, current, onpick) {
  return el(
    "div",
    { class: "seg", role: "tablist" },
    options.map(([value, text]) =>
      el("button", { type: "button", role: "tab", class: "seg-btn", "aria-selected": value === current ? "true" : "false", onclick: () => onpick(value) }, text),
    ),
  );
}

function filterBox(placeholder, value, oninput, keep) {
  const box = el("input", { type: "search", class: "filter", placeholder, value, "data-keep": keep, "aria-label": placeholder });
  box.addEventListener("input", () => oninput(box.value));
  return box;
}

function empty(title, text, ...buttons) {
  return el("div", { class: "area-empty" }, el("h2", {}, title), el("p", {}, text), buttons.length ? el("div", { class: "row" }, ...buttons) : null);
}

function button(text, cls, onclick, attrs) {
  return el("button", Object.assign({ type: "button", class: "btn " + cls, onclick }, attrs || {}), text);
}

// A right-click menu. `items` is [[label, fn, danger?] | null (separator)].
function contextMenu(ev, items) {
  ev.preventDefault();
  closeContextMenu();
  const m = el("div", { class: "ctx", role: "menu", id: "ctx-menu" });
  // `false` is left out; `null` is a separator (never first, last or doubled).
  const kept = items.filter((it) => it !== false && it !== undefined)
    .filter((it, i, all) => it !== null || (i > 0 && i < all.length - 1 && all[i - 1] !== null));
  for (const it of kept) {
    if (!it) { m.append(el("div", { class: "ctx-sep" })); continue; }
    const [text, fn, danger] = it;
    m.append(el("button", { type: "button", class: "ctx-item" + (danger ? " danger" : ""), role: "menuitem", onclick: () => { closeContextMenu(); fn(); } }, text));
  }
  document.body.append(m);
  const r = m.getBoundingClientRect();
  m.style.left = Math.min(ev.clientX, window.innerWidth - r.width - 8) + "px";
  m.style.top = Math.min(ev.clientY, window.innerHeight - r.height - 8) + "px";
}
function closeContextMenu() { const m = $("ctx-menu"); if (m) m.remove(); }
document.addEventListener("click", closeContextMenu);
document.addEventListener("scroll", closeContextMenu, true);

// Ask before something that can't be taken back. Resolves true on yes.
function confirmBox(title, text, okText, danger) {
  return new Promise((resolve) => {
    const m = $("confirm-modal");
    $("confirm-title").textContent = title;
    $("confirm-text").textContent = text;
    const ok = $("confirm-ok");
    ok.textContent = okText;
    ok.className = "btn " + (danger ? "btn-danger" : "btn-primary");
    const done = (v) => { m.hidden = true; ok.onclick = null; $("confirm-cancel").onclick = null; resolve(v); };
    ok.onclick = () => done(true);
    $("confirm-cancel").onclick = () => done(false);
    m.hidden = false;
    ok.focus();
  });
}

// Put a question in the composer, ready to edit and send.
function prefill(text) {
  const box = $("input");
  box.value = text;
  autosize();
  box.focus();
  box.setSelectionRange(text.length, text.length);
}
// The controller decides whether it's taken, not the state last drawn.
// Not from the composer: refused mid-turn, the toast says why and the
// composer's hint stays as it was (there's no text there to send again).
function askReeve(text) {
  invoke("send", { text }).catch((e) => toast(refusal(e)));
}

const sevPill = (sev) => el("span", { class: "pill sev sev-" + sev }, sev);

// A list with a detail pane, the divider between them draggable.
function twoPane(listNode, detailNode, key) {
  const left = el("div", { class: "pane-list" }, listNode);
  const right = el("div", { class: "pane-detail" }, detailNode);
  const grip = el("div", { class: "pane-grip", role: "separator", "aria-orientation": "vertical", title: "Drag to resize" });
  const wrap = el("div", { class: "panes" }, left, grip, right);
  const saved = paneWidths[key];
  if (saved) left.style.width = saved + "px";
  grip.addEventListener("mousedown", (ev) => {
    ev.preventDefault();
    const startX = ev.clientX, startW = left.getBoundingClientRect().width, was = paneWidths[key];
    const move = (e) => {
      const w = Math.max(260, Math.min(startW + e.clientX - startX, wrap.clientWidth - 320));
      left.style.width = w + "px";
      paneWidths[key] = w;
    };
    // Remembered once the drag ends, not at every step.
    const up = () => {
      document.removeEventListener("mousemove", move);
      document.removeEventListener("mouseup", up);
      if (paneWidths[key] !== was) rememberPane(key, paneWidths[key]);
    };
    document.addEventListener("mousemove", move);
    document.addEventListener("mouseup", up);
  });
  return wrap;
}
const paneWidths = {};

// ── remembered between starts ─────────────────────────────────────────────

// The filters on Activity and Findings, as the terminal names them too:
// the one picked last comes back at the next start, in either front end.
const ACTIVITY_FILTERS = [["all", "All"], ["changes", "Changes"], ["undoable", "Undoable"], ["failed", "Failed"]];
const FINDING_FILTERS = [["live", "Live"], ["acknowledged", "Acknowledged"], ["dismissed", "Dismissed"], ["resolved", "Resolved"], ["all", "All"]];
const REMEMBERED_FILTERS = { activity: ACTIVITY_FILTERS, findings: FINDING_FILTERS };
// A list narrower than this, or wider, isn't taken back (the controller
// checks the same when it's saved).
const PANE_LIMITS = [200, 4000];

// What the controller says was remembered (`remembered`): filters by page,
// and the two-pane pages' list widths. Anything it doesn't know is skipped.
function applyRemembered(r) {
  if (!r || typeof r !== "object") return;
  for (const [page, name] of Object.entries(r.filters || {})) {
    const known = REMEMBERED_FILTERS[page];
    if (known && known.some(([v]) => v === name)) ui[page].filter = name;
  }
  for (const [page, w] of Object.entries(r.panes || {})) {
    if (page in REMEMBERED_FILTERS && Number.isFinite(w) && w >= PANE_LIMITS[0] && w <= PANE_LIMITS[1]) paneWidths[page] = w;
  }
}

// A filter picked on a page: shown, and remembered. Widening one to show a
// receipt or finding (a jump, a search pick) goes round this: that isn't a
// pick, and the terminal doesn't remember those either.
function pickFilter(page, name) {
  ui[page].filter = name;
  act({ do: "remember_filter", screen: page, filter: name });
  redraw();
}

function rememberPane(page, w) {
  act({ do: "remember_pane", page, width: Math.round(w) });
}

// ── needs you ─────────────────────────────────────────────────────────────

function drawNeeds(s, a) {
  const items = [];
  if (s.approval) {
    items.push(el("div", { class: "card card-warn" },
      el("div", { class: "card-head" }, tierPill(s.approval.tier, s.approval.tier_means), el("strong", {}, "Reeve is asking"), el("span", { class: "mono grow" }, s.approval.summary)),
      el("div", { class: "row" }, button("Answer in the chat", "btn-primary", () => open("chat")))));
  }
  if (a.reboot) {
    items.push(el("div", { class: "card" },
      el("div", { class: "card-head" }, el("strong", {}, `Kernel ${a.reboot} is installed`), el("span", { class: "muted" }, "the machine still runs the old one")),
      el("p", { class: "muted" }, "Reboot when it suits you; Reeve won't do it for you."),
      el("div", { class: "row" }, button("Ask Reeve about it", "btn-secondary", () => prefill(`About rebooting into kernel ${a.reboot}: `)))));
  }
  // Plans open while they fit; a short window shows each fix with its
  // actions and a closed plan, so the whole queue stays in view.
  const roomy = window.innerHeight >= 800;
  a.fixes.forEach((f) => {
    items.push(el("div", { class: "card" },
      el("div", { class: "card-head" }, sevPill(f.severity), el("strong", { class: "grow" }, f.title), el("span", { class: "muted small" }, `drafted ${f.drafted} by ${f.model}${f.usd !== null ? " · " + usd(f.usd) : ""}`)),
      f.detail ? el("p", { class: "muted" }, f.detail) : null,
      // The decision first, so it's on screen however long the plan is.
      el("div", { class: "row" },
        button("Use this fix", "btn-primary", () => act({ do: "use_fix", id: f.id }), { title: "Reeve re-checks the machine, then carries out the plan step by step; you approve each change" }),
        button("Ask Reeve about it", "btn-secondary", () => act({ do: "diagnose", id: f.id })),
        el("span", { class: "fill" }),
        button("Dismiss", "btn-ghost", () => act({ do: "finding", id: f.id, status: "dismissed" }))),
      el("details", { class: "plan", open: roomy && a.fixes.length <= 3 }, el("summary", {}, "The drafted plan"), markdown(f.plan))));
  });
  return el("div", { class: "area" },
    head("Needs you", "Approvals waiting, and fixes the drafter wrote while you were away."),
    items.length ? el("div", { class: "stack" }, items) : empty("Nothing needs you", s.observer_alive ? "reeved is watching; drafted fixes appear here." : "Start reeved to have fixes drafted while you're away."));
}

// ── activity (receipts) ───────────────────────────────────────────────────

function receiptDetail(r) {
  if (!r) return empty("Pick a receipt", "Every action Reeve takes gets one, chained so none can be quietly removed.");
  return el("div", { class: "detail" },
    el("div", { class: "detail-head" }, el("span", { class: "mono muted" }, `#${r.seq}`), tierPill(r.tier), el("h2", { class: "mono" }, r.tool)),
    el("div", { class: "mono detail-target" }, r.target || "—"),
    el("div", { class: "kv kv-wide" },
      el("span", {}, "When"), el("span", {}, r.at),
      el("span", {}, "Result"), el("span", { class: (STATUS[r.status] || ["", ""])[1] }, (STATUS[r.status] || [r.status])[0]),
      el("span", {}, "Approved"), el("span", {}, r.approved_by || "—"),
      r.why ? el("span", {}, "Why") : null, r.why ? el("span", {}, r.why) : null,
      r.risk ? el("span", {}, "Risk") : null, r.risk ? el("span", {}, r.risk) : null,
      r.txn ? el("span", {}, "Change") : null, r.txn ? el("span", { class: "mono small" }, r.txn) : null,
      el("span", {}, "Snapshot"), r.snapshot
        ? el("span", { class: "mono snapshot" }, r.snapshot)
        : r.snapshot_failed != null
          ? el("span", { class: "warn" }, r.snapshot_failed)
          : el("span", {}, "none"),
      r.undoes !== null ? el("span", {}, "Undoes") : null, r.undoes !== null ? undoesLink(r.undoes) : null,
      el("span", {}, "Session"), el("span", { class: "mono small" }, r.session)),
    r.summary ? el("pre", { class: "tool-result" }, r.summary) : null,
    receiptChain(r),
    el("div", { class: "row" },
      r.undoable ? button("Undo", "btn-primary", () => undoReceipt(r)) : r.undone ? el("span", { class: "pill pill-undo" }, "undone") : el("span", { class: "muted small" }, "Nothing to undo"),
      button("Ask Reeve about this", "btn-secondary", () => askReeve(`Tell me about receipt #${r.seq} (${r.tool} ${r.target}): what it did, and whether anything about it needs my attention.`))));
}

// A receipt's hash chain and arguments, folded: what `Check the chain`
// re-hashes, in full. Open or shut, it stays as the person left it across
// rebuilds: the page is rebuilt from scratch, so the fold's state lives in
// `ui.activity.chain`.
function receiptChain(r) {
  const st = ui.activity;
  const ontoggle = (ev) => {
    if (ev.target.open) st.chain = r.seq;
    else if (st.chain === r.seq) st.chain = null;
  };
  return el("details", { class: "plan receipt-chain", open: st.chain === r.seq, ontoggle }, el("summary", {}, "Hashes and arguments"),
    el("div", { class: "kv kv-wide" },
      el("span", {}, "Chain"), el("span", { class: "mono small hash" }, `prev ${r.prev || "—"}`),
      el("span", {}, ""), el("span", { class: "mono small hash" }, `this ${r.hash || "—"}`)),
    el("pre", { class: "tool-result receipt-args" }, r.args));
}

// The receipt an undo undid: a jump to it, shown even if the filter or the
// words hid it. One no longer in the list (past the newest 500) is only
// named, since there's nothing there to land on.
function undoesLink(seq) {
  const a = state && state.area;
  if (!a || a.kind !== "activity" || !a.receipts.some((x) => x.seq === seq)) return el("span", { class: "mono" }, `#${seq}`);
  return el("button", { type: "button", class: "link", onclick: () => {
    // The data as it is now: a refresh may have come since this was drawn.
    const now = state && state.area;
    if (!now || now.kind !== "activity" || !now.receipts.some((x) => x.seq === seq)) { redraw(); return; }
    const st = ui.activity;
    if (!activityShown(now).some((x) => x.seq === seq)) { st.filter = "all"; st.q = ""; }
    st.sel = seq;
    redraw();
  } }, `#${seq}`);
}

// The receipts the filter and the words let through, in the list's order.
function activityShown(a) {
  return a.receipts.filter((r) => receiptShown(ui.activity, r));
}

// The picked receipt, only while the list shows it: a hidden one has no
// detail, no Undo and is nobody's chat context.
function activitySelected(a) {
  return activityShown(a).find((r) => r.seq === ui.activity.sel) || null;
}

// Keep the pick on a receipt the list shows, after a search, a filter or
// new data (an undo hides its receipt under "Undoable", and its own receipt
// can push it past the newest 500). It moves to the first one shown that
// isn't an undo of it, as the terminal does, so a second Undo can't undo
// the undo; with none, it stays put and nothing is picked.
function settleActivity(shown) {
  const st = ui.activity;
  if (shown.some((r) => r.seq === st.sel)) return;
  const was = st.sel;
  const next = shown.find((r) => was === null || r.undoes !== was);
  if (next) st.sel = next.seq;
}

async function undoReceipt(r) {
  const ok = await confirmBox(`Undo #${r.seq}?`, `${r.tool} ${r.target}\n\nReeve puts back what it changed, with a receipt of its own. Root changes may ask for your password.`, "Undo", false);
  if (ok) act({ do: "undo", seq: r.seq });
}

// The Activity page's filter and typed filter let this receipt through.
function receiptShown(st, r) {
  const q = st.q.toLowerCase();
  return (st.filter === "all" || (st.filter === "undoable" && r.undoable) || (st.filter === "changes" && r.tier !== "T0") || (st.filter === "failed" && r.status !== "ok"))
    && (!q || `${r.seq} ${r.tool} ${r.target} ${r.summary}`.toLowerCase().includes(q));
}

function drawActivity(s, a) {
  const st = ui.activity;
  const shown = activityShown(a);
  settleActivity(shown);
  drawAbout();
  const sel = activitySelected(a);
  const list = shown.length
    ? el("ul", { class: "list" }, shown.map((r) => el("li", {},
        el("button", {
          type: "button", class: "list-row", "aria-current": r.seq === st.sel ? "true" : null, "data-reveal": `receipt:${r.seq}`,
          onclick: () => { st.sel = r.seq; redraw(); },
          oncontextmenu: (ev) => contextMenu(ev, [
            r.undoable && ["Undo", () => undoReceipt(r)],
            ["Ask Reeve about this", () => askReeve(`Tell me about receipt #${r.seq} (${r.tool} ${r.target}).`)],
            ["Copy the target", () => navigator.clipboard.writeText(r.target)],
          ]),
        },
        el("span", { class: "mono muted small" }, `#${r.seq}`), tierPill(r.tier),
        el("span", { class: "grow" }, el("span", { class: "mono" }, r.tool), " ", el("span", { class: "mono muted" }, r.target)),
        r.undone ? el("span", { class: "badge" }, "undone") : r.undoable ? el("span", { class: "badge badge-undo" }, "undo") : null,
        el("span", { class: "small " + (STATUS[r.status] || ["", "muted"])[1] }, r.status === "ok" ? "" : (STATUS[r.status] || [r.status])[0]),
        el("span", { class: "muted small" }, r.at)))))
    : el("div", { class: "pad muted" }, a.receipts.length ? "Nothing matches." : "Nothing done yet.");
  return el("div", { class: "area area-fill" },
    head("Activity", "Every receipt: what Reeve did, and which of it can be undone.",
      filterBox("Filter receipts", st.q, (v) => { st.q = v; redraw(); }, "activity-q"),
      segmented(ACTIVITY_FILTERS, st.filter, (v) => pickFilter("activity", v)),
      button("Check the chain", "btn-secondary", () => act({ do: "verify_receipts" }), { title: "Re-hash every receipt and check none is missing or altered" })),
    noteLine(a.note),
    twoPane(list, receiptDetail(sel), "activity"));
}

// ── findings ──────────────────────────────────────────────────────────────

function findingDetail(f) {
  if (!f) return empty("Pick a finding", "What reeved noticed on this machine.");
  return el("div", { class: "detail" },
    el("div", { class: "detail-head" }, sevPill(f.severity), el("h2", {}, f.title)),
    el("div", { class: "muted small" }, `${f.status}${f.live ? " · still happening" : ""} · seen ${f.count}× · first ${f.first_seen} · last ${f.last_seen}`),
    f.detail ? el("p", {}, f.detail) : null,
    el("div", { class: "row" },
      f.plan ? button("Use the drafted fix", "btn-primary", () => act({ do: "use_fix", id: f.id })) : null,
      button("Ask Reeve to look into it", f.plan ? "btn-secondary" : "btn-primary", () => act({ do: "diagnose", id: f.id }), { title: "Reeve investigates first and changes nothing until you approve" }),
      el("span", { class: "fill" }),
      f.status === "open" ? button("Acknowledge", "btn-ghost", () => act({ do: "finding", id: f.id, status: "acknowledged" })) : null,
      f.status !== "dismissed" ? button("Dismiss", "btn-ghost", () => act({ do: "finding", id: f.id, status: "dismissed" })) : null,
      f.status !== "open" ? button("Reopen", "btn-ghost", () => act({ do: "finding", id: f.id, status: "open" })) : null),
    f.plan ? el("details", { class: "plan", open: true }, el("summary", {}, "The drafted fix"), markdown(f.plan))
      : f.draft_note ? el("p", { class: "muted small draft-note" }, f.draft_note) : null,
    f.evidence.length ? el("details", { class: "plan", open: true }, el("summary", {}, "Evidence from the logs"), el("pre", { class: "tool-result" }, f.evidence.join("\n"))) : null);
}

// The Findings page's filter and typed filter let this finding through.
function findingShown(st, f) {
  const q = st.q.toLowerCase();
  return (st.filter === "all" || (st.filter === "live" && f.live && (f.status === "open" || f.status === "acknowledged")) || f.status === st.filter)
    && (!q || `${f.title} ${f.detail}`.toLowerCase().includes(q));
}

function drawFindings(s, a) {
  const st = ui.findings;
  const shown = a.items.filter((f) => findingShown(st, f));
  if (!shown.some((f) => f.id === st.sel)) st.sel = shown.length ? shown[0].id : null;
  drawAbout();
  const sel = a.items.find((f) => f.id === st.sel) || null;
  const list = shown.length
    ? el("ul", { class: "list" }, shown.map((f) => el("li", {},
        el("button", {
          type: "button", class: "list-row", "aria-current": f.id === st.sel ? "true" : null, "data-reveal": `finding:${f.id}`,
          onclick: () => { st.sel = f.id; redraw(); },
          oncontextmenu: (ev) => contextMenu(ev, [
            ["Ask Reeve to look into it", () => act({ do: "diagnose", id: f.id })],
            !!f.plan && ["Use the drafted fix", () => act({ do: "use_fix", id: f.id })],
            null,
            f.status === "open" && ["Acknowledge", () => act({ do: "finding", id: f.id, status: "acknowledged" })],
            f.status !== "dismissed" && ["Dismiss", () => act({ do: "finding", id: f.id, status: "dismissed" })],
            f.status !== "open" && ["Reopen", () => act({ do: "finding", id: f.id, status: "open" })],
          ]),
        },
        el("span", { class: "dot-sm " + SEV[f.severity] }),
        el("span", { class: "grow" }, f.title),
        f.plan ? el("span", { class: "badge badge-new" }, "fix ready") : null,
        f.count > 1 ? el("span", { class: "muted small" }, `×${f.count}`) : null,
        el("span", { class: "muted small" }, f.last_seen)))))
    : el("div", { class: "pad muted" }, a.items.length ? "Nothing matches." : "Nothing found yet.");
  return el("div", { class: "area area-fill" },
    head("Findings", s.observer_alive ? "What reeved noticed, worst first." : "What reeved noticed. reeved isn't running, so nothing new is being noticed.",
      filterBox("Filter findings", st.q, (v) => { st.q = v; redraw(); }, "findings-q"),
      segmented(FINDING_FILTERS, st.filter, (v) => pickFilter("findings", v)),
      !s.observer_alive ? button("Start reeved", "btn-secondary", () => act({ do: "install_daemon" })) : null),
    twoPane(list, findingDetail(sel), "findings"));
}

// ── standing orders ───────────────────────────────────────────────────────

function toggle(on, onchange, labelText) {
  const input = el("input", { type: "checkbox", role: "switch", "aria-label": labelText });
  input.checked = on;
  input.addEventListener("change", () => onchange(input.checked));
  return el("label", { class: "switch", title: labelText }, input, el("span", { class: "switch-track" }));
}

function drawOrders(s, a) {
  if (a.form) return orderForm(s, a.form);
  const cards = a.items.map((o) => el("div", { class: "card" + (o.enabled ? "" : " card-off") + (o.id === ui.orders.sel ? " card-active" : ""), "data-reveal": `order:${o.id}`, "aria-current": o.id === ui.orders.sel ? "true" : null },
    el("div", { class: "card-head" },
      toggle(o.enabled, (on) => act({ do: "order_toggle", id: o.id, on }), o.enabled ? "On: click to turn off" : "Off: click to turn on"),
      el("strong", { class: "grow" }, o.name),
      o.last_run ? el("span", { class: "muted small" }, `last ran ${o.last_run}`) : el("span", { class: "muted small" }, "hasn't run yet")),
    el("ul", { class: "describe" }, o.describe.map((line) => el("li", {}, line))),
    o.runs.length ? el("details", { class: "plan" }, el("summary", {}, "Recent runs"),
      el("ul", { class: "runs" }, o.runs.map(([at, status, summary]) => el("li", {}, el("span", { class: "muted small" }, at), el("span", { class: "badge" }, status), el("span", {}, summary))))) : null,
    el("div", { class: "row" },
      button("Run now", "btn-secondary", () => act({ do: "order_run", id: o.id }), { title: "Ask reeved to run it within 10 seconds" }),
      button("Change it", "btn-ghost", () => act({ do: "order_form", id: o.id })),
      button("Ask Reeve to change it", "btn-ghost", () => prefill(`Change my standing order "${o.name}" (${o.id}) so that `)),
      button("Ask about it", "btn-ghost", () => prefill(`About the standing order "${o.name}": `)),
      button("Edit the file", "btn-ghost", () => act({ do: "order_edit", id: o.id })),
      o.describe.some((l) => l.includes("sudoers")) ? button("Sudoers lines", "btn-ghost", () => act({ do: "order_sudoers", id: o.id }), { title: "The lines that let it run its sudo commands with nobody there to type a password" }) : null,
      el("span", { class: "fill" }),
      button("Delete", "btn-ghost-danger", async () => {
        if (await confirmBox(`Delete "${o.name}"?`, "Its file is removed, with a receipt, so `reeve undo` can bring it back.", "Delete", true)) act({ do: "order_delete", id: o.id });
      }))));
  return el("div", { class: "area" },
    head("Standing orders", "Jobs Reeve does on its own: on a schedule, or when reeved notices something. They never do anything destructive.",
      button("Ask Reeve to write one", "btn-ghost", () => prefill("Make a standing order that "), { title: "Describe it to Reeve, who writes it and asks you before saving" }),
      button("New order", "btn-primary", () => act({ do: "order_form" }))),
    noteLine(a.note),
    a.extra.length ? el("pre", { class: "tool-result" }, a.extra.join("\n")) : null,
    a.bad.length ? el("div", { class: "area-note err" }, a.bad.map(([file, why]) => el("div", {}, `${file}: ${why}`))) : null,
    cards.length ? el("div", { class: "stack" }, cards) : empty("No standing orders yet", "Fill in the form, or tell Reeve what to do and how often, such as \"every morning, check for failed services and tell me\".", button("New order", "btn-primary", () => act({ do: "order_form" })), button("Ask Reeve to write one", "btn-secondary", () => prefill("Make a standing order that "))),
    !s.observer_alive && a.items.length ? el("div", { class: "area-note err" }, "reeved isn't running, so orders won't run on their own.", " ", button("Start reeved", "btn-secondary btn-sm", () => act({ do: "install_daemon" }))) : null);
}


// ── the standing-order form ───────────────────────────────────────────────

// The form on the page, as last drawn: { editing, sendValues }.
let formShown = null;
let formTimer = null, formWaiting = false;

// Send what the form's controls hold now, if typing is still waiting for
// its pause: before Cancel, Save, an example, or the form leaving the page
// (another area, a question from Reeve). Resolves once it's sent.
function flushForm() {
  clearTimeout(formTimer);
  formTimer = null;
  if (!formWaiting || !formShown) return Promise.resolve();
  formWaiting = false;
  return formShown.sendValues();
}

function orderForm(s, f) {
  const v = f.values;
  const err = f.error_field;
  // Read every control and send them, with the values the page was drawn
  // from, so only what changed here is taken; text after a pause.
  const send = (now) => {
    clearTimeout(formTimer);
    formWaiting = true;
    if (now) flushForm(); else formTimer = setTimeout(flushForm, 300);
  };
  let limitsTyped = v.limits_typed;
  const text = (key, value, attrs) => {
    const i = el("input", Object.assign({ class: "field-input", "data-keep": "of-" + key, "data-field": key, value }, attrs || {}));
    i.addEventListener("input", () => { if (key === "perday" || key === "between") limitsTyped = true; send(false); });
    return i;
  };
  const area = (key, value, placeholder, rows) => {
    const t = el("textarea", { class: "field-input", "data-keep": "of-" + key, "data-field": key, placeholder, rows: String(rows || 3) });
    t.value = value;
    t.addEventListener("input", () => send(false));
    return t;
  };
  const select = (key, options, value) => {
    const sel = el("select", { class: "field-input", "data-keep": "of-" + key, "data-field": key }, options.map((o, i) => el("option", { value: String(i) }, o)));
    sel.value = String(value);
    sel.addEventListener("change", () => send(true));
    return sel;
  };
  const check = (key, on, labelText, sub) => {
    const c = el("input", { type: "checkbox", "data-field": key });
    c.checked = on;
    c.addEventListener("change", () => send(true));
    return el("label", { class: "check-row" }, c, el("span", {}, labelText, sub ? el("span", { class: "muted small" }, " · " + sub) : null));
  };
  const field = (labelText, help, control, key) => el("label", { class: "ffield" + (err && key && err.startsWith(key) ? " ffield-err" : "") }, el("span", { class: "flabel" }, labelText), control, help ? el("span", { class: "fhelp" }, help) : null);

  const name = text("name", v.name, { placeholder: "e.g. Keep the journal small" });
  const task = area("task", v.task, "What Reeve should do each time, in plain words.", 4);
  const when = select("when", f.when, v.when);
  const repeat = select("repeat", f.repeat, v.repeat);
  const every = text("every", v.every, { inputmode: "numeric", style: null });
  const time = el("input", { type: "time", class: "field-input", "data-keep": "of-time", "data-field": "time", value: v.time });
  time.addEventListener("change", () => send(true));
  const day = select("day", f.days, v.day);
  const kinds = f.kinds.map(([pat, means], i) => check("kind(" + i + ")", v.kinds[i], means, pat));
  const custom = area("custom", v.custom, "Other finding patterns, one a line", 2);
  const severity = select("severity", f.severity, v.severity);
  const tier = select("tier", f.tiers, v.tier);
  const tools = f.tool_groups.map((g, i) => check("tool(" + i + ")", v.tools[i], g));
  const commands = area("commands", v.commands, "Commands it may run, one a line (globs like `journalctl --vacuum-*`)", 3);
  const paths = area("paths", v.paths, "Paths it may write, one a line", 2);
  const perRun = text("perrun", v.per_run, { inputmode: "decimal" });
  const perDay = text("perday", v.per_day, { inputmode: "numeric" });
  const between = text("between", v.between, { inputmode: "decimal" });
  const notify = select("notify", f.notify.map(([, means]) => means), v.notify);
  const enabled = check("enabled", v.enabled, "Turn it on when saved");

  // Every value, from the controls on the page; a part of the form that's
  // hidden (no schedule, no findings) keeps what it held.
  function collect() {
    const box = (key) => document.querySelector(`#content [data-field="${CSS.escape(key)}"]`);
    const str = (key, was) => { const b = box(key); return b ? b.value : was; };
    const num = (key, was) => { const b = box(key); return b ? Number(b.value) : was; };
    const on = (key, was) => { const b = box(key); return b ? b.checked : was; };
    return {
      name: str("name", v.name), task: str("task", v.task),
      when: num("when", v.when), repeat: num("repeat", v.repeat),
      every: str("every", v.every), time: str("time", v.time), day: num("day", v.day),
      kinds: f.kinds.map((_, i) => on("kind(" + i + ")", v.kinds[i])),
      custom: str("custom", v.custom), severity: num("severity", v.severity), tier: num("tier", v.tier),
      tools: f.tool_groups.map((_, i) => on("tool(" + i + ")", v.tools[i])),
      commands: str("commands", v.commands), paths: str("paths", v.paths),
      per_run: str("perrun", v.per_run), per_day: str("perday", v.per_day), between: str("between", v.between),
      notify: num("notify", v.notify), enabled: on("enabled", v.enabled),
      limits_typed: limitsTyped,
    };
  }
  // A redraw keeps typing that wasn't sent (see `replaceKeeping`): what
  // was sent from each field is how it tells its own typing coming back.
  function sendValues() {
    const values = collect();
    document.querySelectorAll("#content [data-keep^='of-']").forEach((b) => { b.__sent = b.value; });
    return act({ do: "order_values", editing: f.editing, values, base: v });
  }
  // Something the page has that the form doesn't yet.
  const changedHere = () => {
    const now = collect();
    return Object.keys(now).some((k) => k !== "limits_typed" && JSON.stringify(now[k]) !== JSON.stringify(v[k]));
  };
  formShown = { editing: f.editing, sendValues };

  const scheduled = v.when !== 1, onFindings = v.when !== 0;
  const timed = v.repeat <= 1;
  const sections = [
    ["What", [
      f.editing ? null : field("Start from", "An example fills the form; change anything.",
        (() => {
          const sel = el("select", { class: "field-input", "data-field": "start" }, [el("option", { value: "0" }, "a blank order"), ...f.examples.map((id, i) => el("option", { value: String(i + 1) }, id))]);
          sel.value = String(f.start);
          sel.addEventListener("change", async () => {
            const index = Number(sel.value);
            // The page shows the example once the form has it.
            sel.value = String(f.start);
            const mine = f.typed || changedHere();
            await flushForm();
            // Over what was written by hand, ask first, as the TUI does.
            const replace = mine && await confirmBox("Start from this example?", "It replaces what you've written in the form.", "Replace", true);
            if (mine && !replace) return;
            act({ do: "order_example", index, replace });
          });
          return sel;
        })()),
      field("Name", null, name, "name"),
      field("What to do", "Reeve reads this each time it runs.", task, "task"),
    ]],
    ["When", [
      field("Runs", null, when, "when"),
      scheduled ? el("div", { class: "frow" },
        field("How often", null, repeat, "repeat"),
        v.repeat === 1 ? field("Day", null, day, "day") : null,
        timed ? field("At", null, time, "time") : field(v.repeat === 2 ? "Every (hours)" : "Every (minutes)", null, every, "every")) : null,
      onFindings ? el("div", { class: "fgroup" }, el("span", { class: "flabel" }, "When reeved finds"), el("div", { class: "checks" }, kinds), field("Other patterns", null, custom, "custom"), field("At least this severe", null, severity, "severity")) : null,
    ]],
    ["What it may do", [
      field("At most", "The highest tier it may use; T3 is never allowed.", tier, "tier"),
      el("div", { class: "fgroup" }, el("span", { class: "flabel" }, "Tools"), el("div", { class: "checks" }, tools)),
      field("Commands", null, commands, "commands"),
      field("Paths", null, paths, "paths"),
    ]],
    ["Limits", [
      el("div", { class: "frow" },
        field("Per run ($)", null, perRun, "perrun"),
        field("Runs a day", null, perDay, "perday"),
        field("Hours between", null, between, "between")),
      f.pace ? el("div", { class: "area-note err" }, f.pace) : null,
    ]],
    ["After", [field("Tell me", null, notify, "notify"), enabled]],
  ];

  const save = button(f.editing ? "Save changes" : "Save order", "btn-primary", async () => {
    formWaiting = true;
    await flushForm();
    act({ do: "order_save" });
  });
  const cancel = button("Cancel", "btn-ghost", async () => {
    // What was typed in the last moment counts: it goes first.
    const changed = f.dirty || changedHere();
    if (changed) { formWaiting = true; await flushForm(); }
    if (changed) {
      const ok = f.closed
        ? await confirmBox("Throw this draft away?", `You closed it once already, so closing it now throws it away for good: ${f.editing ? "Change it" : "New order"} won't bring it back.`, "Throw it away", true)
        : await confirmBox("Close the form?", "Your changes are kept as a draft until Reeve quits: New order (or Change it) brings them back.", "Close", false);
      if (!ok) return;
    }
    act({ do: "close" });
  });
  return el("div", { class: "area" },
    head(f.editing ? "Change the order" : "New standing order", f.restored ? (f.closed ? "Picked up where you left off. Cancel now throws it away." : "Picked up where you left off.") : "Every part in plain words; what it will do is on the right.", cancel, save),
    f.error ? el("div", { class: "area-note err" }, f.error.replace(/ctrl\+s again/g, "Save again").replace(/ \(u in Orders undoes that\)/g, "")) : null,
    el("div", { class: "form-layout" },
      el("div", { class: "form-main" }, sections.map(([title, parts], i) => el("section", { class: "card fsection" }, el("h3", {}, el("span", { class: "fnum" }, String(i + 1)), title), parts))),
      el("aside", { class: "card form-preview" }, el("h3", {}, "What it will do"),
        f.preview.length ? el("ul", { class: "describe" }, f.preview.map((l) => el("li", {}, l))) : el("p", { class: "muted" }, "Fill in a name and what to do, and it's described here."),
        el("p", { class: "muted small" }, f.editing ? `Saves to ~/.reeve/orders/${f.editing}.toml, with a receipt.` : "Saves to ~/.reeve/orders/, with a receipt."))));
}

// ── memory and skills ─────────────────────────────────────────────────────

const LAYERS = [["facts", "Facts"], ["runbooks", "Runbooks"], ["preferences", "Preferences"], ["baselines", "Baselines"], ["skills", "Skills"]];

function drawMemory(s, a) {
  const st = ui.memory;
  let body;
  if (st.tab === "skills") {
    body = a.skills.length
      ? el("div", { class: "stack" }, a.skills.map((k) => el("div", { class: "card" },
          el("div", { class: "card-head" }, el("strong", { class: "mono" }, "/" + k.id), el("span", { class: "grow muted" }, k.description)),
          el("details", { class: "plan" }, el("summary", {}, "What it says"), markdown(k.body)),
          el("div", { class: "row" },
            button("Run it", "btn-secondary", () => prefill("/" + k.id + " ")),
            button("Edit", "btn-ghost", () => act({ do: "skill_edit", id: k.id })),
            el("span", { class: "fill" }),
            button("Delete", "btn-ghost-danger", async () => { if (await confirmBox(`Delete the skill /${k.id}?`, "It's removed with a receipt, so it can be undone.", "Delete", true)) act({ do: "skill_delete", id: k.id }); })))))
      : empty("No skills", "A skill is a how-to Reeve follows when you ask, by /name or when a request fits.");
    if (a.skill_errors.length) body = el("div", {}, el("div", { class: "area-note err" }, a.skill_errors.map(([f, w]) => el("div", {}, `${f}: ${w}`))), body);
  } else {
    const layer = a.layers.find((l) => l.layer === st.tab) || { notes: [] };
    body = layer.notes.length
      ? el("div", { class: "stack" }, layer.notes.map((n) => el("div", { class: "card" + (n.status === "retired" ? " card-off" : "") + (st.sel === `${st.tab}/${n.id}` ? " card-active" : ""), "data-reveal": `note:${st.tab}/${n.id}`, "aria-current": st.sel === `${st.tab}/${n.id}` ? "true" : null },
          el("div", { class: "card-head" },
            el("strong", { class: "grow" }, n.title),
            n.status !== "active" ? el("span", { class: "badge " + (n.status === "retired" ? "" : "badge-new") }, n.status) : null,
            el("span", { class: "muted small" }, `${n.source} · ${n.observed}`)),
          el("details", { class: "plan", open: st.open === `${st.tab}/${n.id}` }, el("summary", {}, "What Reeve knows"), markdown(n.body)),
          n.tags.length ? el("div", { class: "tags" }, n.tags.map((t) => el("span", { class: "badge" }, t))) : null,
          el("div", { class: "row" },
            n.status === "new" || n.status === "pending" ? button("Keep it", "btn-primary", () => act({ do: "memory_accept", layer: st.tab, id: n.id }), { title: "Put it in effect: Reeve uses it from now on" }) : null,
            button(n.status === "retired" ? "Restore" : "Retire", "btn-ghost", () => act({ do: "memory_retire", layer: st.tab, id: n.id })),
            button("Edit", "btn-ghost", () => act({ do: "memory_edit", layer: st.tab, id: n.id })),
            button("Ask about it", "btn-ghost", () => prefill(`About the memory note "${n.title}": `)),
            el("span", { class: "fill" }),
            button("Delete", "btn-ghost-danger", async () => { if (await confirmBox(`Delete "${n.title}"?`, "Its file is removed for good.", "Delete", true)) act({ do: "memory_delete", layer: st.tab, id: n.id }); })))))
      : empty("Nothing here yet", st.tab === "facts" ? "Run a survey and Reeve learns how this machine is set up." : "Reeve adds notes as it learns; new ones wait for your yes.");
  }
  const counts = Object.fromEntries(a.layers.map((l) => [l.layer, l.notes.length]));
  counts.skills = a.skills.length;
  return el("div", { class: "area" },
    head("Memory", "What Reeve knows about this machine and how you like things done.",
      st.tab === "skills"
        ? button("New skill", "btn-primary", () => prefill("Save a skill that "))
        : button("Survey the machine", "btn-secondary", () => act({ do: "survey" }), { title: "Read-only: Reeve looks around and updates its facts" }),
      button("Reflect on this session", "btn-ghost", () => act({ do: "reflect" }), { title: "One model call: Reeve proposes what it learned, for your yes" })),
    segmented(LAYERS.map(([id, text]) => [id, `${text} ${counts[id] || 0}`]), st.tab, (v) => { st.tab = v; st.sel = null; redraw(); }),
    noteLine(a.note),
    body);
}

// ── health and what changed ───────────────────────────────────────────────

function line(points, max) {
  const w = 600, h = 120;
  const g = svg("svg", { class: "chart", viewBox: `0 0 ${w} ${h}`, preserveAspectRatio: "none", "aria-hidden": "true" });
  for (const f of [0.25, 0.5, 0.75]) {
    const y = (h - 4 - f * (h - 8)).toFixed(1);
    g.append(svg("path", { class: "grid", d: `M0,${y}L${w},${y}` }));
  }
  const step = w / Math.max(points.length - 1, 1);
  let d = "", pen = false;
  points.forEach((p, i) => {
    if (p === null) { pen = false; return; }
    const y = h - 4 - (Math.min(max, Math.max(0, p)) / max) * (h - 8);
    d += `${pen ? "L" : "M"}${(i * step).toFixed(1)},${y.toFixed(1)}`;
    pen = true;
  });
  g.append(svg("path", { class: "line", d }));
  return g;
}

// `total`: how many there are, when only some are listed. `cls`: a list
// laid out as columns (path, time, by Reeve) instead of bullets.
function listBlock(title, items, fmt, total, cls) {
  if (!items.length) return null;
  const n = total || items.length;
  return el("div", { class: "card" }, el("div", { class: "card-head" }, el("strong", {}, title), el("span", { class: "badge" }, String(n))),
    el("ul", { class: (cls || "plain-list") + " mono" }, items.slice(0, 60).map((x) => el("li", {}, fmt ? fmt(x) : x))),
    n > Math.min(items.length, 60) ? el("div", { class: "muted small" }, `and ${n - Math.min(items.length, 60)} more`) : null);
}

function drawSystem(s, a) {
  const r = a.report;
  const title = a.changed ? "What changed" : "Health";
  const days = segmented([[1, "Day"], [7, "Week"], [30, "Month"]], a.days, (d) => act({ do: "system_report", days: d }));
  let body;
  if (a.loading || !r) {
    body = el("div", { class: "working" }, el("span", { class: "spinner" }), el("span", {}, "Gathering…"));
  } else if (a.changed) {
    body = el("div", { class: "stack" },
      r.reboot_for ? el("div", { class: "card card-warn" }, el("strong", {}, `Kernel ${r.reboot_for} is installed: reboot to use it.`)) : null,
      listBlock("Installed", r.installed), listBlock("Upgraded", r.upgraded), listBlock("Removed", r.removed),
      listBlock("Changed in /etc", r.etc, ([path, at, seq]) => [el("span", { class: "etc-path" }, path), el("span", { class: "muted" }, at), seq !== null ? el("span", { class: "badge badge-new" }, `Reeve #${seq}`) : el("span", {})], r.etc_total, "cols-list"),
      listBlock("Services enabled", r.units_enabled), listBlock("Services disabled", r.units_disabled),
      !(r.installed.length || r.upgraded.length || r.removed.length || r.etc.length || r.units_enabled.length || r.units_disabled.length) ? empty("Nothing changed", "No packages, /etc files or services changed in this window.") : null);
  } else if (!r.coverage) {
    body = el("div", { class: "stack" },
      r.headlines.length ? el("div", { class: "card" }, el("ul", { class: "tile-rows" }, r.headlines.map(([tone, t]) => el("li", {}, el("span", { class: "dot-sm " + tone }), el("span", {}, t))))) : null,
      empty("No history yet", "reeved records how the machine runs, a sample a minute. With it running, this fills in; the board's Health tile shows what's happening now.",
        s.observer_alive ? null : button("Start reeved", "btn-primary", () => act({ do: "install_daemon" }))));
  } else {
    body = el("div", { class: "stack" },
      r.headlines.length ? el("div", { class: "card" }, el("ul", { class: "tile-rows" }, r.headlines.map(([tone, t]) => el("li", {}, el("span", { class: "dot-sm " + tone }), el("span", {}, t))))) : null,
      el("div", { class: "grid2" },
        chartCard("CPU", r.cpu, a.days),
        chartCard("Memory", r.mem, a.days),
        r.temp_caption ? chartCard("Temperature", r.temp, a.days, { max: 100, labels: ["100°C", "50°C", "0°C"], unit: "", caption: r.temp_caption }) : null,
        chartCard("Network in", r.rx, a.days, { max: r.net_top, labels: [r.net_top_label, r.net_mid_label, "0"], unit: "", caption: r.net_caption })),
      diskForecast(r.disks),
      el("div", { class: "card" }, el("table", { class: "table" },
        el("thead", {}, el("tr", {}, el("th", {}, ""), el("th", { class: "num" }, "Low"), el("th", { class: "num" }, "Average"), el("th", { class: "num" }, "Peak"))),
        el("tbody", {}, r.stats.map(([what, lo, avg, hi]) => el("tr", {}, el("td", {}, what), el("td", { class: "num" }, lo.toFixed(1)), el("td", { class: "num" }, avg.toFixed(1)), el("td", { class: "num" }, hi.toFixed(1))))))),
      el("div", { class: "muted small" }, `reeved covered ${Math.round(r.coverage * 100)}% of this window · ${r.receipts} receipts by Reeve`));
  }
  return el("div", { class: "area" },
    head(title, a.changed ? "Packages, /etc and services, and which of it Reeve did." : "How the machine has been running.", days,
      button("Open the full report", "btn-ghost", () => act({ do: "open_report" }), { title: "The state of the machine for the last 7 days, in your browser" })),
    body);
}

// Each disk's use and how fast it fills, as the TUI's System panel says it.
function diskForecast(disks) {
  if (!disks || !disks.length) return null;
  return el("div", { class: "card" },
    el("div", { class: "card-head" }, el("strong", {}, "Disks"), el("span", { class: "muted small" }, "at this window's rate")),
    el("table", { class: "table disk-forecast" },
      el("thead", {}, el("tr", {}, el("th", {}, "Mount"), el("th", { class: "num" }, "Used"), el("th", { class: "num" }, "Grows/day"), el("th", { class: "num" }, "Full in"))),
      el("tbody", {}, disks.map((d) => el("tr", {},
        el("td", { class: "mono" }, d.mount),
        el("td", { class: "num" + (d.used >= 0.9 ? " bad" : d.used >= 0.75 ? " warn" : "") }, pct(d.used)),
        el("td", { class: "num mono" }, d.grows),
        el("td", { class: "num" + (d.soon ? " warn" : "") }, d.full_in))))));
}

// The middle of a chart's span, exactly: 7 days is "3½ days ago", not 4 (#26).
function midAgo(days) {
  if (days === 1) return "12 h ago";
  const half = days / 2;
  return Number.isInteger(half) ? `${half} days ago` : `${Math.floor(half)}½ days ago`;
}

// A series over the window, with its scale and its span of time: a
// percentage (0–100%) unless `scale` says otherwise ({max, labels: [top,
// middle, bottom], unit, caption}).
function chartCard(title, points, days, scale) {
  const sc = Object.assign({ max: 100, labels: ["100%", "50%", "0%"], unit: " %", caption: "" }, scale || {});
  const vals = points.filter((p) => p !== null);
  const peak = vals.length ? Math.max(...vals) : null;
  const span = [days === 1 ? "24 h ago" : `${days} days ago`, midAgo(days)];
  const over = peak !== null && peak > sc.max;
  return el("div", { class: "card" },
    el("div", { class: "card-head" }, el("strong", {}, title + sc.unit),
      over ? el("span", { class: "muted small" }, `above ${sc.labels[0]} is drawn at the top`) : sc.caption ? el("span", { class: "muted small" }, sc.caption) : null),
    el("div", { class: "chart-wrap" },
      el("div", { class: "chart-y", "aria-hidden": "true" }, sc.labels.map((l) => el("span", {}, l))),
      line(points, sc.max),
      el("div", { class: "chart-x", "aria-hidden": "true" }, el("span", {}, span[0]), el("span", {}, span[1]), el("span", {}, "now"))));
}

// ── spend ─────────────────────────────────────────────────────────────────

function drawSpend(s, a) {
  const { session: sessionCap, daily: dayCap, monthly: monthCap, drafter: drafterCap } = a.caps;
  const capFor = { day: dayCap, week: 0, month: monthCap }[a.range];
  return el("div", { class: "area" },
    head("Spend", "What Reeve's model calls cost, by role and model.",
      segmented([["day", "Today"], ["week", "7 days"], ["month", "This month"]], a.range, (v) => act({ do: "spend_range", range: v })),
      button("Export CSV", "btn-ghost", () => act({ do: "export_spend" }))),
    noteLine(a.note),
    el("div", { class: "card" },
      el("div", { class: "tile-big" }, usd(a.total), capFor ? el("span", { class: "unit" }, `of ${usd(capFor)}`) : null),
      capFor ? meter(a.total, capFor) : null,
      el("div", { class: "muted small" }, [sessionCap ? `Session cap ${usd(sessionCap)}` : "No session cap", dayCap ? `daily ${usd(dayCap)}` : "no daily cap", monthCap ? `monthly ${usd(monthCap)}` : "no monthly cap", drafterCap ? `drafter ${usd(drafterCap)}/day` : null].filter(Boolean).join(" · ") + ". Caps stop work; change them in Settings.")),
    a.lines.length
      ? el("div", { class: "card" }, el("table", { class: "table" },
          el("thead", {}, el("tr", {}, el("th", {}, "Role"), el("th", {}, "Model"), el("th", { class: "num" }, "Calls"), el("th", { class: "num" }, "Cost"))),
          el("tbody", {}, a.lines.map(([role, model, calls, cost, session, now]) => el("tr", {
            class: "pick",
            title: now ? "This session: open the chat" : "An earlier session",
            onclick: () => (now ? open("chat") : toast(`An earlier session: its report is in ~/.reeve/sessions/${session}/report.md`)),
          }, el("td", {}, role), el("td", { class: "mono" }, model), el("td", { class: "num" }, String(calls)), el("td", { class: "mono num" }, usd(cost)))))))
      : empty("Nothing spent", "No model calls in this range."));
}

// ── settings ──────────────────────────────────────────────────────────────

function keyForm(c) {
  const input = el("input", { type: "password", class: "field-input", placeholder: `API key for ${c.name}`, "data-keep": "key-" + c.name, autocomplete: "off", spellcheck: "false" });
  const save = () => {
    if (!input.value.trim()) return;
    act({ do: "save_key", connection: c.name, secret: input.value.trim(), then_use: false });
    input.value = "";
    ui.settings.keyFor = null;
  };
  input.addEventListener("keydown", (ev) => { if (ev.key === "Enter") save(); });
  setTimeout(() => input.focus(), 0);
  return el("div", { class: "row" }, input, button("Save key", "btn-primary", save), button("Cancel", "btn-ghost", () => { ui.settings.keyFor = null; redraw(); }),
    el("span", { class: "muted small" }, "Stored in ~/.reeve/keys, readable only by you."));
}

// `drafter`: the drafter's own picker (Settings → Observer).
function modelPicker(m, drafter) {
  const st = ui.settings;
  const q = st.q.toLowerCase();
  const choose = (model) => act({ do: drafter ? "choose_drafter_model" : "choose_model", connection: m.connection, model });
  const list = m.list.filter(([id, name]) => !q || id.toLowerCase().includes(q) || (name || "").toLowerCase().includes(q)).slice(0, 200);
  const price = (v) => (v === null || v === undefined ? "—" : "$" + (v < 1 ? v.toFixed(2) : v.toFixed(v < 10 ? 2 : 0)));
  return el("div", { class: "card picker" },
    el("div", { class: "card-head" }, el("strong", {}, `${drafter ? "The drafter's model" : "Models"} on ${m.connection}`), m.current ? el("span", { class: "muted small" }, `now: ${m.current}`) : null, el("span", { class: "fill" }), button("Close", "btn-ghost btn-sm", () => act({ do: "close" }))),
    el("div", { class: "row" }, filterBox("Search models, or type an id", st.q, (v) => { st.q = v; redraw(); }, drafter ? "drafter-model-q" : "model-q"),
      q && !m.list.some(([id]) => id.toLowerCase() === q) ? button(`Use "${st.q}"`, "btn-secondary", () => choose(st.q.trim())) : null,
      m.hidden || m.show_all
        ? el("label", { class: "check-row", title: "Models that can't call tools or chat, which Reeve can't drive" },
            (() => { const c = el("input", { type: "checkbox" }); c.checked = m.show_all; c.addEventListener("change", () => act({ do: "models_show_all", on: c.checked })); return c; })(),
            m.show_all ? "Showing every model" : `Show ${m.hidden} more Reeve can't drive`)
        : null),
    m.loading ? el("div", { class: "working" }, el("span", { class: "spinner" }), el("span", {}, "Asking for the list…")) : null,
    m.error ? el("div", { class: "area-note err" }, m.error) : null,
    el("div", { class: "picker-list" }, el("table", { class: "table" },
      el("thead", {}, el("tr", {}, el("th", {}, "Model"), el("th", {}, "In $/M"), el("th", {}, "Out $/M"), el("th", {}, "Context"))),
      el("tbody", {}, list.map(([id, name, inp, out, ctx]) => el("tr", { class: "pick" + (id === m.current ? " current" : ""), onclick: () => choose(id), title: "Use this model" },
        el("td", {}, el("div", { class: "mono" }, id), name && name !== id ? el("div", { class: "muted small" }, name) : null),
        el("td", { class: "mono" }, price(inp)), el("td", { class: "mono" }, price(out)), el("td", { class: "mono" }, ctx ? Math.round(ctx / 1000) + "k" : "—")))))));
}

function addForm(kinds) {
  const name = el("input", { class: "field-input", placeholder: "name, e.g. work-openai", "data-keep": "add-name" });
  const kind = el("select", { class: "field-input", "data-keep": "add-kind" }, kinds.map(([k, text]) => el("option", { value: k }, text)));
  const url = el("input", { class: "field-input", placeholder: "base URL (blank: the kind's usual one)", "data-keep": "add-url" });
  const model = el("input", { class: "field-input", placeholder: "default model (optional)", "data-keep": "add-model" });
  return el("div", { class: "card" },
    el("div", { class: "card-head" }, el("strong", {}, "Add a connection")),
    el("div", { class: "form-grid" },
      el("label", {}, "Name", name), el("label", {}, "Kind", kind), el("label", {}, "Base URL", url), el("label", {}, "Model", model)),
    el("div", { class: "row" }, button("Add", "btn-primary", () => {
      act({ do: "add_connection", name: name.value, kind: kind.value, base_url: url.value, model: model.value });
      name.value = ""; url.value = ""; model.value = "";
    }), el("span", { class: "muted small" }, "Then set its key and pick a model.")));
}

// reeved and the drafter: the TUI's /observer.
function observerSection(s, o, picker) {
  const d = o.drafter;
  const save = (patch) => act({ do: "save_drafter", drafter: Object.assign({}, d, patch) });
  const installed = o.service && o.service !== "not installed";
  const num = (key, value, step, label) => {
    // Kept across redraws while typing, under the saved value: once a save
    // comes back, the field shows what was saved (rounded, or unchanged if
    // refused), not what was typed.
    const i = el("input", { type: "number", class: "field-input", min: "0", step, value: String(value), "data-keep": `drafter-${key}-${value}`, "aria-label": label });
    i.addEventListener("change", () => {
      const v = Number(i.value);
      i.value = String(value);
      if (Number.isFinite(v) && v >= 0) save({ [key]: key === "max_drafts_per_day" ? Math.round(v) : v });
    });
    return i;
  };
  const conn = el("select", { class: "field-input", "aria-label": "The drafter's connection" },
    el("option", { value: "" }, "the main connection"),
    o.connections.map((c) => el("option", { value: c }, c)));
  conn.value = d.connection || "";
  conn.addEventListener("change", () => save({ connection: conn.value || null, model: null }));
  const sev = el("select", { class: "field-input", "aria-label": "The least severe finding worth a draft" },
    [["info", "info and above"], ["warning", "warnings and above"], ["critical", "critical only"]].map(([v, t]) => el("option", { value: v }, t)));
  sev.value = d.min_severity;
  sev.addEventListener("change", () => save({ min_severity: sev.value }));
  return el("div", { class: "stack" },
    el("div", { class: "card" },
      el("div", { class: "card-head" },
        el("strong", {}, "reeved"),
        el("span", { class: "pill " + (s.observer_alive ? "pill-undo" : "pill-warn") }, s.observer_alive ? "running" : "not running"),
        el("span", { class: "muted small" }, `service: ${o.service}`)),
      el("p", { class: "muted" }, "Watches this machine with rules only: no model, no cost. It never changes anything."),
      el("div", { class: "kv kv-wide" },
        el("span", {}, "Started"), el("span", {}, o.started || "—"),
        el("span", {}, "Last check-in"), el("span", {}, o.beat || "never"),
        o.journal !== null ? el("span", {}, "Journal") : null,
        o.journal !== null ? el("span", { class: o.journal ? null : "warn" }, o.journal ? "readable" : "not readable: join the systemd-journal group") : null,
        ...o.busy.flatMap((b) => [el("span", {}, "Now"), el("span", {}, b)]),
        o.last_error ? el("span", {}, "Last note") : null, o.last_error ? el("span", { class: "warn" }, o.last_error) : null),
      el("div", { class: "row" },
        !s.observer_alive ? button(installed ? "Start reeved" : "Install and start reeved", "btn-primary", () => act({ do: "install_daemon" })) : null,
        el("span", { class: "fill" }),
        installed ? button("Stop and remove reeved", "btn-ghost-danger", async () => {
          if (await confirmBox("Stop and remove reeved?", "Its service is stopped and removed. Nothing watches this machine until you start it again; findings, receipts and memory are kept.", "Stop and remove", true)) act({ do: "uninstall_daemon" });
        }) : null)),
    el("div", { class: "card" + (d.enabled ? "" : " card-off") },
      el("div", { class: "card-head" },
        toggle(d.enabled, (on) => save({ enabled: on }), d.enabled ? "The drafter is on: click to turn it off" : "The drafter is off: click to turn it on"),
        el("strong", {}, "The drafter"),
        el("span", { class: "muted small" }, `$${o.spent_today.toFixed(2)} spent today · ${o.drafts_today} draft${o.drafts_today === 1 ? "" : "s"} today`)),
      el("p", { class: "muted" }, "Drafts a proposed fix for each finding while you're away. It only reads, and has its own budget; you approve every change when you use a fix."),
      el("div", { class: "form-grid" },
        el("label", {}, "Connection", conn),
        el("label", {}, "Model", el("div", { class: "row" },
          el("span", { class: "mono grow" }, d.model || `the main model (${o.main_model})`),
          button("Choose…", "btn-secondary btn-sm", () => { ui.settings.q = ""; act({ do: "drafter_model", connection: d.connection || "" }); }))),
        el("label", {}, "Daily budget, $", num("daily_usd", d.daily_usd, "0.05", "Daily budget in dollars")),
        el("label", {}, "Most per draft, $", num("per_draft_usd", d.per_draft_usd, "0.01", "Most per draft in dollars")),
        el("label", {}, "Drafts a day, at most", num("max_drafts_per_day", d.max_drafts_per_day, "1", "Drafts a day, at most")),
        el("label", {}, "Draft for", sev)),
      el("div", { class: "muted small" }, "Its spend counts toward your day and month caps too; whichever is hit first stops it. A model with no known price won't run while any budget is set."),
      noteLine(o.note)),
    picker ? modelPicker(picker, true) : null);
}

// Masking and OpenRouter routing: the TUI's /privacy.
function privacySection(p) {
  const save = (patch) => act(Object.assign({ do: "save_privacy", level: p.level, background: p.background, no_training: p.no_training, zdr: p.zdr }, patch));
  const LEVELS = [["off", "Off"], ["standard", "Standard"], ["strict", "Strict"]];
  return el("div", { class: "stack" },
    el("div", { class: "card" },
      el("p", { class: "muted" }, "Before anything leaves this machine, Reeve swaps these for placeholders, and puts the real values back here."),
      p.local ? el("div", { class: "good small" }, "The connection in use is local: nothing leaves the machine, so nothing is masked.") : null,
      el("div", { class: "kv kv-wide kv-controls" },
        el("span", {}, "In the chat"), el("div", { class: "row" }, segmented(LEVELS, p.level, (v) => save({ level: v })), el("span", { class: "muted small" }, "standard: secrets, emails, public IPs, user and host names")),
        el("span", {}, "In the background"), el("div", { class: "row" }, segmented(LEVELS, p.background, (v) => save({ background: v })), el("span", { class: "muted small" }, "the drafter and standing orders; strict adds private IPs, MACs and UUIDs"))),
      el("div", { class: "muted small" }, "Pattern matching, not a guarantee. Your own words to mask are below.")),
    el("div", { class: "card" },
      el("div", { class: "card-head" }, el("strong", {}, "OpenRouter routing"), p.openrouter ? null : el("span", { class: "muted small" }, "not the connection in use")),
      el("div", { class: "check" }, toggle(p.no_training, (on) => save({ no_training: on }), "No training on prompts"), el("span", {}, el("strong", {}, "No training on prompts"), el("br"), el("span", { class: "muted small" }, "Only providers that don't store or train on them"))),
      el("div", { class: "check" }, toggle(p.zdr, (on) => save({ zdr: on }), "Zero data retention"), el("span", {}, el("strong", {}, "Zero data retention"), el("br"), el("span", { class: "muted small" }, "Only zero-data-retention endpoints (fewer models)")))),
    el("div", { class: "card" },
      el("div", { class: "card-head" }, el("strong", {}, "Masked this session"), el("span", { class: "badge" }, String(p.masked.length))),
      p.masked.length
        ? el("div", { class: "picker-list" }, el("table", { class: "table" },
            el("thead", {}, el("tr", {}, el("th", {}, "Placeholder"), el("th", {}, "What it is"), el("th", {}, "Value"))),
            el("tbody", {}, p.masked.slice(0, 300).map(([ph, kind, preview]) => el("tr", {}, el("td", { class: "mono" }, ph), el("td", { class: "muted" }, kind), el("td", { class: "mono" }, preview))))))
        : el("div", { class: "muted small" }, "Nothing yet: the list fills as values turn up in what Reeve sends."),
      noteLine(p.note)));
}

// ── the settings form (the TUI's /settings) ───────────────────────────────

// Every value goes to the controller as typed: reeve-app's one check per
// setting (`settings::validate`) accepts or refuses it for both front ends,
// and a refusal comes back as the form's note.
function setSetting(f, value, section) {
  ui.settings.last = section || f.section;
  act({ do: "set", key: f.key, value: String(value) });
}

// One setting's control: a switch, a choice, a number with its unit, or
// text. Kept across redraws while typing, under the saved value (as the
// drafter's numbers are): once a save comes back, it shows what was saved.
function settingControl(f) {
  const keep = `set-${f.key}-${f.value}`;
  if (f.kind === "toggle") {
    return toggle(f.value === "on", (on) => setSetting(f, on ? "on" : "off"), f.label);
  }
  if (f.kind === "choice") {
    const sel = el("select", { class: "field-input", "aria-label": f.label, "data-setting": f.key },
      f.choices.map(([v, t]) => el("option", { value: v }, t)));
    sel.value = f.value;
    sel.addEventListener("change", () => setSetting(f, sel.value));
    return sel;
  }
  const number = f.kind === "number";
  const input = el("input", Object.assign(
    { class: "field-input setting-input" + (number ? " setting-num" : ""), value: f.value, "data-keep": keep, "data-setting": f.key, "aria-label": f.label, spellcheck: "false", placeholder: f.placeholder || "" },
    // A number is typed as text, so what was typed reaches the shared
    // check as typed: a number input gives "" for "9e" or "-", and "" on a
    // mount's level means remove. The TUI refuses the same keystrokes.
    number ? { type: "text", inputmode: "decimal" } : { type: "text" }));
  const send = () => { if (input.value !== f.value) setSetting(f, input.value); };
  input.addEventListener("change", send);
  input.addEventListener("keydown", (ev) => { if (ev.key === "Enter") { ev.preventDefault(); send(); } });
  if (!number) return input;
  return el("span", { class: "setting-unit" }, f.unit === "$" ? el("span", { class: "muted" }, "$") : null, input, f.unit !== "$" ? el("span", { class: "muted" }, f.unit) : null);
}

// A row to add to (a price, a mount's level): typed, then Add.
function settingAdd(f) {
  const input = el("input", { type: "text", class: "field-input setting-input", placeholder: f.placeholder, "data-keep": "add-" + f.key, "data-setting": f.key, "aria-label": f.label, spellcheck: "false" });
  const add = () => { if (input.value.trim()) { setSetting(f, input.value); input.value = ""; } };
  input.addEventListener("keydown", (ev) => { if (ev.key === "Enter") { ev.preventDefault(); add(); } });
  return el("div", { class: "row" }, input, button("Add", "btn-secondary btn-sm", add));
}

function settingRow(f) {
  const adding = f.key.endsWith(":+");
  return el("div", { class: "setting", "data-key": f.key },
    el("div", { class: "setting-text" }, el("div", { class: "setting-label" }, f.label), el("div", { class: "muted small" }, f.about)),
    el("div", { class: "setting-control" },
      adding ? settingAdd(f) : settingControl(f),
      f.removable ? button("Remove", "btn-ghost-danger btn-sm", () => setSetting(f, ""), { title: `Remove ${f.label}`, "aria-label": `Remove ${f.label}` }) : null));
}

// The question the form is asking (a raised cap, a removal), where it was
// asked: Spend for a cap, Connections for a removal.
function settingConfirm(c) {
  const yes = c.kind === "raise"
    ? () => act({ do: "set", key: c.key, value: c.value, confirmed: true })
    : () => act({ do: "remove_connection", connection: c.key, confirmed: true });
  const [ask, more] = c.question.split(/\? (.*)/s);
  return el("div", { class: "card card-warn setting-confirm", role: "alertdialog", "aria-label": ask + "?" },
    el("strong", {}, ask + "?"),
    more ? el("div", {}, more) : null,
    el("div", { class: "row" },
      button(c.kind === "raise" ? "Raise it" : "Remove it", c.kind === "raise" ? "btn-primary" : "btn-danger", yes),
      button("Keep it", "btn-ghost", () => act({ do: "settings_cancel" }))));
}

// A section's settings, with its question and the last note when they're
// this section's. `skip` leaves out rows drawn elsewhere (connections).
function settingsCard(form, section, skip) {
  if (!form) return null;
  const rows = form.fields.filter((f) => f.section === section && !(skip && skip(f)));
  const asking = form.confirm && (form.confirm.kind === "raise" ? "spend" : "connections") === section ? form.confirm : null;
  const noted = !form.confirm && ui.settings.last === section ? noteLine(form.note) : null;
  if (!rows.length && !asking && !noted) return null;
  return el("div", { class: "stack" },
    asking ? settingConfirm(asking) : null,
    rows.length ? el("div", { class: "card settings-card", "data-section": section }, rows.map(settingRow)) : null,
    noted);
}

// A connection's address, edited in place.
function addressForm(c, form) {
  const f = form && form.fields.find((x) => x.key === "connection:" + c.name);
  const input = el("input", { type: "text", class: "field-input", value: c.base_url, "data-keep": "addr-" + c.name, "aria-label": `Address of ${c.name}`, spellcheck: "false" });
  const save = () => {
    if (f) setSetting(f, input.value, "connections");
    ui.settings.addrFor = null;
  };
  input.addEventListener("keydown", (ev) => { if (ev.key === "Enter") save(); if (ev.key === "Escape") { ui.settings.addrFor = null; redraw(); } });
  setTimeout(() => input.focus(), 0);
  return el("div", { class: "row" }, input, button("Save", "btn-primary", save), button("Cancel", "btn-ghost", () => { ui.settings.addrFor = null; redraw(); }));
}

// The theme picker over the shared list (the TUI's /appearance), animate,
// and the terminal's mouse setting, shown here so it can be seen and set.
function themeSwatch(look) {
  const sw = el("span", { class: "theme-swatch", "aria-hidden": "true" },
    el("span", { class: "sw-fg" }, "Aa"), el("span", { class: "sw-dot sw-accent" }), el("span", { class: "sw-dot sw-good" }), el("span", { class: "sw-dot sw-warn" }), el("span", { class: "sw-dot sw-bad" }));
  paintTheme(sw, look);
  return sw;
}
function appearanceSection(p) {
  const picker = el("div", { class: "theme-grid", role: "radiogroup", "aria-label": "Theme" },
    p.choices.map((c) => el("button", {
      type: "button", role: "radio", class: "theme-choice", "data-theme-id": c.id,
      "aria-checked": c.id === p.theme ? "true" : "false",
      title: c.about,
      // The row in use sends nothing, unless it's only shown because the
      // saved name fell back (an unknown name, a theme file gone): then
      // picking it saves it, as the TUI's Enter does, and the note goes.
      onclick: () => { if (c.id !== p.theme || p.fallback) act({ do: "theme", name: c.id }); },
    }, themeSwatch(c.look), el("span", { class: "theme-text" }, el("strong", {}, c.label), el("span", { class: "muted small" }, c.about)))));
  return el("div", { class: "stack" },
    el("div", { class: "card" },
      el("div", { class: "card-head" }, el("strong", {}, "Theme"), el("span", { class: "fill" }), el("span", { class: "muted small" }, "the terminal app offers the same list")),
      p.fallback ? el("div", { class: "area-note err" }, p.fallback) : null,
      picker,
      el("div", { class: "muted small" }, "Saved in ~/.reeve/settings.toml. Your own themes: ~/.reeve/themes/<name>.toml, with the keys of an Omarchy colors.toml.")),
    el("div", { class: "card" },
      el("div", { class: "check" }, toggle(p.animate, (on) => act({ do: "animate", on }), "Animation"), el("span", {}, el("strong", {}, "Animation"), el("br"), el("span", { class: "muted small" }, "Transitions and the approval card's pulse. Your desktop's reduced-motion setting turns them off too."))),
      el("div", { class: "check" }, toggle(p.mouse, (on) => act({ do: "mouse", on }), "Mouse in the terminal app"), el("span", {}, el("strong", {}, "Mouse"), el("span", { class: "pill pill-term" }, "applies to the terminal app"), el("br"), el("span", { class: "muted small" }, "Off lets the terminal select text as usual. This window always takes the pointer.")))),
    noteLine(p.note));
}

// Bring a section into view when it was asked for (search, /observer).
let settingsFocus = "connections";
// Connections is the top of the page: there, the section buttons show too.
function showSection(id) {
  const behavior = motionOK() ? "smooth" : "auto";
  if (id === "connections") { $("content").scrollTo({ top: 0, behavior }); return; }
  const h = document.getElementById("sec-" + id);
  if (h) h.scrollIntoView({ block: "start", behavior });
}
function focusSection(focus) {
  if (focus === settingsFocus) return;
  settingsFocus = focus;
  requestAnimationFrame(() => showSection(focus));
}

function drawSettings(s, a) {
  const st = ui.settings;
  const conns = a.connections.map((c) => el("div", { class: "card" + (c.active ? " card-active" : "") },
    el("div", { class: "card-head" },
      el("strong", {}, c.name),
      c.active ? el("span", { class: "pill tier-t1" }, "in use") : null,
      c.kind !== c.name ? el("span", { class: "muted small" }, c.kind) : null,
      el("span", { class: "fill" }),
      c.status ? el("span", { class: "small " + (c.status.ok ? "good" : "bad") }, c.status.text) : null),
    el("div", { class: "kv kv-wide" },
      el("span", {}, "Address"), el("span", { class: "mono" }, c.base_url),
      el("span", {}, "Key"), c.key || c.kind === "local" ? el("span", {}, c.key || "none needed") : el("span", { class: "warn" }, "not set"),
      el("span", {}, "Model"), el("span", { class: "mono" }, c.model || "—")),
    st.keyFor === c.name ? keyForm(c) : el("div", { class: "row" },
      // One primary action per card: the key while it's missing, then using it.
      !c.key && c.kind !== "local" ? button("Set key", "btn-primary", () => { st.keyFor = c.name; redraw(); }) : null,
      !c.active ? button("Use it", c.key || c.kind === "local" ? "btn-primary" : "btn-secondary", () => act({ do: "use", connection: c.name })) : null,
      button("Choose model", "btn-secondary", () => { st.q = ""; act({ do: "models", connection: c.name }); }),
      c.key && c.kind !== "local" ? button("Replace key", "btn-ghost", () => { st.keyFor = c.name; redraw(); }) : null,
      c.key ? button("Check key", "btn-ghost", () => act({ do: "verify", connection: c.name })) : null,
      el("span", { class: "fill" }),
      c.key && c.key.includes("keys/") ? button("Forget key", "btn-ghost-danger", async () => { if (await confirmBox(`Forget the key for ${c.name}?`, "Its file in ~/.reeve/keys is deleted.", "Forget", true)) act({ do: "forget_key", connection: c.name }); }) : null),
    // Its address, and removing it: the TUI's /settings → Connections.
    st.addrFor === c.name ? addressForm(c, a.form) : el("div", { class: "row" },
      button("Edit address", "btn-ghost btn-sm", () => { st.addrFor = c.name; redraw(); }),
      !c.active ? button("Remove", "btn-ghost-danger btn-sm", () => { st.last = "connections"; act({ do: "remove_connection", connection: c.name }); }, { "aria-label": `Remove ${c.name}` }) : null)));
  focusSection(a.focus);
  const jump = (id) => () => showSection(id);
  const form = a.form;
  const isConn = (f) => f.key.startsWith("connection:");
  // The sections: the page's own, then any the form adds (Appearance).
  const nav = [["connections", "Connections"], ["observer", "Observer"], ["privacy", "Privacy"], ["approvals", "Approvals"], ["spend", "Spend"], ["appearance", "Appearance"]];
  for (const [id, title] of form ? form.sections : []) if (!nav.some(([n]) => n === id)) nav.push([id, title]);
  if (!nav.some(([n]) => n === "updates")) nav.push(["updates", "Updates"]);
  const extra = (form ? form.sections : []).filter(([id]) => !["connections", "observer", "privacy", "approvals", "spend", "appearance", "updates"].includes(id));
  return el("div", { class: "area" },
    head("Settings", "Model connections, reeved and the drafter, privacy, approvals, what Reeve may spend, and updates.",
      el("div", { class: "seg", role: "navigation", "aria-label": "Settings sections" },
        nav.map(([id, text]) =>
          el("button", { type: "button", class: "seg-btn", onclick: jump(id) }, text)))),
    el("h3", { class: "section", id: "sec-connections" }, "Connections"),
    a.models ? modelPicker(a.models) : null,
    // Removing a connection asks here, above the cards.
    form && form.confirm && form.confirm.kind === "remove" ? settingConfirm(form.confirm) : null,
    el("div", { class: "stack" }, conns),
    addForm(a.kinds),
    settingsCard(form && Object.assign({}, form, { confirm: null }), "connections", isConn),
    el("h3", { class: "section", id: "sec-observer" }, "Observer: reeved, the drafter and notifications"),
    a.observer ? observerSection(s, a.observer, a.drafter_models) : null,
    settingsCard(form, "observer"),
    a.privacy ? el("h3", { class: "section", id: "sec-privacy" }, "Privacy") : null,
    a.privacy ? privacySection(a.privacy) : null,
    settingsCard(form, "privacy"),
    el("h3", { class: "section", id: "sec-approvals" }, "Approvals"),
    el("div", { class: "card" },
      el("div", { class: "card-head" }, toggle(a.yolo, () => act({ do: "yolo" }), "YOLO"), el("strong", {}, "YOLO: approve without asking"), el("span", { class: "fill" }), a.yolo ? el("span", { class: "pill pill-warn" }, "on") : null),
      el("p", { class: "muted" }, "For this session only, and never saved. T0–T2 steps run without asking; the safeguard floor (T3) still asks, every step still gets a receipt, and snapshots are still taken.")),
    settingsCard(form, "approvals"),
    el("h3", { class: "section", id: "sec-spend" }, "Spend"),
    el("div", { class: "card" }, el("div", { class: "muted" }, `Today ${usd(s.spend.today_usd)}${s.spend.daily_cap ? " of " + usd(s.spend.daily_cap) : " (no daily cap)"} · this month ${usd(s.spend.month_usd)}${s.spend.monthly_cap ? " of " + usd(s.spend.monthly_cap) : " (no monthly cap)"}. Lowering a cap saves at once; raising one asks first.`)),
    settingsCard(form, "spend"),
    el("h3", { class: "section", id: "sec-appearance" }, "Appearance"),
    appearanceSection(a.appearance),
    settingsCard(form, "appearance"),
    ...extra.flatMap(([id, title]) => [el("h3", { class: "section", id: "sec-" + id }, title), settingsCard(form, id)]),
    el("h3", { class: "section", id: "sec-updates" }, "Updates"),
    settingsCard(form, "updates"),
    form ? el("div", { class: "muted small" }, "Saved in ~/.reeve/settings.toml, over ~/.reeve/config.toml (which Reeve never rewrites). The terminal's /settings changes the same values.") : null);
}

// ── what a message is about ───────────────────────────────────────────────

// The item picked on the open area, in words, for the composer's chip.
function currentContext(s) {
  if (!s || !s.area) return null;
  const a = s.area;
  if (a.kind === "activity") {
    const r = activitySelected(a);
    return r ? `receipt #${r.seq} (${r.tool} ${r.target})`.trim() : null;
  }
  if (a.kind === "findings") {
    const f = a.items.find((x) => x.id === ui.findings.sel);
    return f ? `the finding "${f.title}"` : null;
  }
  if (a.kind === "system") return a.changed ? `what changed on this machine in the last ${a.days} day(s)` : "this machine's health";
  if (a.kind === "spend") return `spending this ${a.range}`;
  return null;
}

// ── dispatch ──────────────────────────────────────────────────────────────

function drawArea(s) {
  const a = s.area;
  if (!a) return null;
  if (a.kind !== "settings") settingsFocus = "connections";
  switch (a.kind) {
    case "needs": return drawNeeds(s, a);
    case "activity": return drawActivity(s, a);
    case "findings": return drawFindings(s, a);
    case "orders": return drawOrders(s, a);
    case "memory": return drawMemory(s, a);
    case "system": return drawSystem(s, a);
    case "spend": return drawSpend(s, a);
    case "settings": return drawSettings(s, a);
    default: return null;
  }
}

// ── search (the TUI's ⌃K) ─────────────────────────────────────────────────

// Each query is numbered; its results come back with the number. Rows on
// screen are picked from only while they're the newest query's (typing
// makes them stale), and each set at most once: Enter typed right after
// the last key waits for the whole query's results, so the chat never gets
// the half question the old rows' "ask" held.
let searchTimer = null;
let searchRound = 0; // the newest query sent
let shownRound = null; // the query whose rows are on screen and can be picked
let enterRound = null; // Enter pressed before this query's results came
function wireSearch() {
  const box = $("search");
  const results = $("search-results");
  const stale = () => { shownRound = null; results.classList.add("stale"); results.setAttribute("aria-busy", "true"); };
  const run = () => {
    clearTimeout(searchTimer);
    searchTimer = null;
    searchRound += 1;
    stale();
    call("search", { query: box.value, round: searchRound });
  };
  const pick = (round, index) => {
    if (round !== shownRound || round !== searchRound || searchTimer !== null) return;
    shownRound = null;
    enterRound = null;
    results.hidden = true;
    results.replaceChildren();
    box.value = "";
    call("pick", { index, round });
  };
  box.addEventListener("input", () => {
    enterRound = null;
    stale();
    clearTimeout(searchTimer);
    searchTimer = setTimeout(run, 120);
  });
  box.addEventListener("focus", run);
  box.addEventListener("keydown", (ev) => {
    if (ev.isComposing) return;
    const ready = shownRound !== null && shownRound === searchRound && searchTimer === null;
    const rows = ready ? [...results.querySelectorAll(".search-row")] : [];
    if (ev.key === "ArrowDown" && rows.length) { ev.preventDefault(); rows[0].focus(); }
    if (ev.key === "Enter") {
      ev.preventDefault();
      if (ready) { if (rows.length) pick(shownRound, 0); }
      else {
        // The rows shown aren't this query's: ask now, pick when it answers.
        if (searchTimer !== null) run();
        enterRound = searchRound;
      }
    }
    if (ev.key === "Escape") { enterRound = null; box.blur(); results.hidden = true; }
  });
  results.addEventListener("keydown", (ev) => {
    const rows = [...results.querySelectorAll(".search-row")];
    const at = rows.indexOf(document.activeElement);
    if (ev.key === "ArrowDown") { ev.preventDefault(); (rows[at + 1] || rows[at]).focus(); }
    if (ev.key === "ArrowUp") { ev.preventDefault(); at <= 0 ? box.focus() : rows[at - 1].focus(); }
    if (ev.key === "Escape") { enterRound = null; results.hidden = true; box.blur(); }
  });
  document.addEventListener("mousedown", (ev) => { if (!ev.target.closest(".search")) { enterRound = null; results.hidden = true; } });
  tauri.event.listen("search", (e) => {
    const { round, hits: found } = e.payload;
    // An answer to an older query than the newest sent: never shown.
    if (round !== searchRound) return;
    shownRound = round;
    results.classList.remove("stale");
    results.removeAttribute("aria-busy");
    results.replaceChildren(...found.map((h, i) => el("button", {
      type: "button", class: "search-row",
      onclick: () => pick(round, i),
    }, el("span", { class: "search-group" }, h.group),
      el("span", { class: "search-text" }, el("span", { class: "search-title" }, h.title), h.detail ? el("span", { class: "search-detail" }, h.detail) : null),
      // Where it opens, without the TUI's F-key: shortcuts live in the ? sheet.
      el("span", { class: "search-place" }, String(h.place || "").replace(/^F\d+\s+/, "")))));
    results.hidden = document.activeElement !== box && !results.contains(document.activeElement) || !found.length;
    if (enterRound === round) {
      enterRound = null;
      if (found.length) pick(round, 0);
    }
  });
  tauri.event.listen("reveal", (e) => reveal(e.payload));
}

// Memory and orders have no selection of their own: a search hit's mark
// is dropped once the window shows anything but that page (another area,
// the chat or the board), so coming back from the nav finds it unmarked.
function forgetReveals(s) {
  const shown = s.open !== "chat" && s.open !== "board" && s.area ? s.area.kind : null;
  if (shown !== "orders") ui.orders.sel = null;
  if (shown !== "memory") ui.memory.sel = null;
}

// A search pick opened an area on one item: select it there, past the
// page's own filter or tab if they hid it, and scroll to it. Only once:
// later clicks are the person's.
const REVEAL_AREA = { receipt: "activity", finding: "findings", order: "orders", note: "memory" };
function reveal(r) {
  const a = state && state.area;
  if (!r || !a || a.kind !== REVEAL_AREA[r.kind]) return;
  let key;
  if (r.kind === "receipt") {
    const it = a.receipts.find((x) => x.seq === r.seq);
    if (!it) return;
    const st = ui.activity;
    if (!receiptShown(st, it)) { st.filter = "all"; st.q = ""; }
    st.sel = it.seq;
    key = `receipt:${it.seq}`;
  } else if (r.kind === "finding") {
    const it = a.items.find((x) => x.id === r.id);
    if (!it) return;
    const st = ui.findings;
    if (!findingShown(st, it)) { st.filter = "all"; st.q = ""; }
    st.sel = it.id;
    key = `finding:${it.id}`;
  } else if (r.kind === "order") {
    if (a.form || !a.items.some((x) => x.id === r.id)) return;
    ui.orders.sel = r.id;
    key = `order:${r.id}`;
  } else if (r.kind === "note") {
    const layer = a.layers.find((l) => l.layer === r.layer);
    if (!layer || !layer.notes.some((n) => n.id === r.id)) return;
    ui.memory.tab = r.layer;
    ui.memory.sel = `${r.layer}/${r.id}`;
    ui.memory.open = ui.memory.sel;
    key = `note:${r.layer}/${r.id}`;
  } else return;
  try { redraw(); } finally { ui.memory.open = null; }
  const node = [...$("content").querySelectorAll("[data-reveal]")].find((n) => n.dataset.reveal === key);
  if (node) node.scrollIntoView({ block: "nearest" });
}
