// The window page's tests, run against the real ui/*.js in WebKitGTK by
// run.sh, with Tauri's bridge stubbed (stub.js). The page's title reports
// the results: "DONE <failures> name -> ok || ...".
"use strict";
const results = [];
const clone = (x) => JSON.parse(JSON.stringify(x));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
function eq(a, b, what) { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: got ${JSON.stringify(a)}, want ${JSON.stringify(b)}`); }
function ok(c, what) { if (!c) throw new Error(what); }
function chatState(o) { const s = clone(BASE); s.open = "chat"; s.area = null; return Object.assign(s, o || {}); }
function approval(id) {
  return { id, tool: "pkg_install", summary: "install htop", tier: "T2", tier_means: "changes the system", reasons: ["installs a package"], sudo: true, why: null, command: "dnf install htop", paths: [], preview: null, details: [], undoable: true, verified: null, rollback: { kind: "copy_kept", safe: true, text: "a copy is kept: you can undo this from its receipt" }, floor: false, allow_change: null, allow_turn: true, allow_session: "" };
}
const sys = (text, no_model) => ({ who: "system", text, at: "10:00", tool: null, usd: null, no_model: !!no_model });
// The keys the controller sends for a T1/T2 card, and for the floor.
const CARD_KEYS = [{ key: "y", decision: "approve", label: "approve" }, { key: "a", decision: "allow_turn", label: "yes to the rest of this request" }, { key: "n", decision: "deny", label: "deny" }, { key: "Escape", decision: "deny", label: "deny" }];
const FLOOR_KEYS = [{ key: "Escape", decision: "deny", label: "deny" }];
const press = (node, key, o) => node.dispatchEvent(new KeyboardEvent("keydown", Object.assign({ key, bubbles: true, cancelable: true }, o || {})));
const answers = () => __calls.filter((c) => c.cmd === "answer").map((c) => c.args);
let nextN = 0;
const entry = (o) => Object.assign({ n: nextN++, who: "reeve", text: "x", at: "10:00", tool: null, usd: null, round: null, mark: null, no_model: false }, o);
const toolOf = (o) => Object.assign({ call: "c1", tool: "fs_read", tier: "T0", summary: "read", status: "ok", result: "out", cut: false, diff: null, seq: null, undoable: false, approved_by: null }, o);

// On screen: WebKit still gives a closed <details>' content a box, so
// checkVisibility (which knows it's not rendered) has the last word.
const shown = (n) => { if (!n) return false; const r = n.getBoundingClientRect(); return r.width > 0 && r.height > 0 && n.checkVisibility({ visibilityProperty: true }); };
const CHECKS5 = ["app-com.getmailspring.service (user) is active", "~/.config/Mailspring is writable", "mailsync answers on its socket", "no new core dump for 60 s", "the inbox syncs once"];
function txnApproval(id, checks) {
  return Object.assign(approval(id), {
    tool: "fs_move", summary: "move ~/.config/Mailspring/cache → cache.bak", tier: "T1", sudo: false, command: null,
    verified: { label: "Verified change", checks_label: "checks", goal: "stop mailsync crashing", checks },
    rollback: { kind: "automatic", safe: true, text: "rolled back automatically if a check fails" },
    allow_change: "stop mailsync crashing", allow_turn: false, allow_session: null,
  });
}
function aurApproval(id) {
  const pkgbuild = ["pkgname=pipes.sh", "pkgver=1.3.0", "pkgrel=1", "pkgdesc='Animated pipes terminal screensaver'", "arch=('any')", "depends=('bash' 'ncurses')"];
  for (let i = 0; i < 50; i++) pkgbuild.push(`  install -Dm755 pipes.sh "$pkgdir/usr/bin/pipes.sh"  # line ${i}`);
  return Object.assign(approval(id), {
    summary: "yay -S --needed pipes.sh", command: "yay -S --needed --noconfirm pipes.sh", sudo: false,
    reasons: ["changes installed packages", "may build from the AUR"],
    details: [
      { code: false, text: "AUR: built here from PKGBUILDs anyone can submit. Arch doesn't review them; read them before you say yes." },
      { code: false, text: "── PKGBUILD: pipes.sh ──" },
      { code: true, text: pkgbuild.join("\n") },
    ],
  });
}

// The pager as the controller sends it: `top` and the 500 rows from there.
function pagerState(top, o) {
  const rows = [];
  for (let i = top; i < Math.min(top + 500, 2000); i++) rows.push({ at: i, kind: "add", line: i + 1, text: "row " + i });
  return Object.assign({ title: "rewrite ~/big.txt · 2,000 rows", about: "approval", back: "Back to the request", total: 2000, top, rows, position: `rows ${top + 1}–${top + rows.length} of 2,000`, query: "", hit: null, note: null }, o || {});
}
function bigApproval(id) {
  const a = approval(id);
  a.tool = "fs_write"; a.command = null; a.summary = "rewrite ~/big.txt"; a.tier = "T1";
  a.preview = { added: 2000, removed: 0, truncated: true, total: 2000, lines: Array.from({ length: 400 }, (_, i) => ({ kind: "Add", line: i + 1, text: "row " + i })) };
  a.see_all = "See all 2,000 rows"; a.rows_note = "400 of 2,000 rows";
  return a;
}
const answered = () => __calls.filter((c) => c.cmd === "answer" || c.cmd === "stop");
const pagerCalls = () => __calls.filter((c) => c.cmd === "act" && /^pager_/.test(c.args.action.do)).map((c) => c.args.action);

const tests = {
  async a_verified_change_card_shows_its_goal_and_rollback_and_folds_long_checks() {
    draw(chatState({ approval: txnApproval(201, CHECKS5.slice(0, 2)) }));
    const card = () => document.querySelector(".chat-approval .approval");
    let v = card().querySelector(".verified");
    ok(shown(v), "the block shows");
    eq(v.querySelector(".verified-goal").textContent, "stop mailsync crashing", "goal");
    eq(v.querySelector(".verified-head .verified-label").textContent, "Verified change", "label");
    eq([...v.querySelectorAll(".verified-checks li")].map((l) => l.textContent), CHECKS5.slice(0, 2), "checks");
    ok([...v.querySelectorAll(".verified-checks li")].every(shown), "two checks show unfolded");
    ok(!v.querySelector("details"), "no fold for two");
    const line = v.querySelector(".approval-rollback");
    ok(shown(line), "rollback line shows");
    eq(line.querySelector(".rollback-text").textContent, "rolled back automatically if a check fails", "rollback words");
    ok(shown(line.querySelector(".rollback-mark svg")), "the ↶ is drawn");
    ok(shown(v.querySelector(".verified-mark svg")), "the ✓ is drawn");
    // Five checks: folded, the goal and the rollback line still in view.
    draw(chatState({ approval: txnApproval(202, CHECKS5) }));
    v = card().querySelector(".verified");
    const fold = v.querySelector("details.verified-fold");
    ok(fold && !fold.open, "folded");
    eq(fold.querySelector("summary").textContent, "checks (5)", "fold summary");
    ok(![...fold.querySelectorAll("li")].some(shown), "folded checks hidden");
    ok(shown(v.querySelector(".verified-goal")), "goal still shows");
    ok(shown(v.querySelector(".approval-rollback")), "rollback still shows");
    fold.querySelector("summary").click();
    ok(fold.open && [...fold.querySelectorAll("li")].every(shown), "a click opens the checks");
    // A step that can't be put back: the warning.
    const a = txnApproval(203, CHECKS5.slice(0, 1));
    a.rollback = { kind: "not_this_step", safe: false, text: "this step can't be rolled back if a check fails; the rest can" };
    draw(chatState({ approval: a }));
    const warn = card().querySelector(".approval-rollback");
    ok(warn.classList.contains("rollback-warn"), "a warning");
    eq(getComputedStyle(warn.querySelector(".rollback-mark")).color, "rgb(251, 191, 36)", "in the warning colour");
    draw(chatState());
  },

  async an_aur_card_shows_the_pkgbuild_as_a_scrolling_code_block() {
    draw(chatState({ approval: aurApproval(301) }));
    const card = document.querySelector(".chat-approval .approval");
    const pre = card.querySelector("pre.approval-code");
    ok(shown(pre), "the code block shows");
    ok(pre.textContent.startsWith("pkgname=pipes.sh\npkgver=1.3.0"), "lines kept, in order");
    const cs = getComputedStyle(pre);
    eq(cs.whiteSpace, "pre", "never reflowed");
    ok(/mono|Mono|monospace/.test(cs.fontFamily), "monospace: " + cs.fontFamily);
    ok(pre.scrollHeight > pre.clientHeight && pre.clientHeight <= 320, `scrolls inside the card: ${pre.scrollHeight} > ${pre.clientHeight}`);
    const words = [...card.querySelectorAll(".approval-detail")].map((d) => d.textContent);
    ok(words[0].startsWith("AUR: built here"), "the warning is words");
    ok(!card.textContent.includes("│ "), "no code marker leaks");
    const approve = [...card.querySelectorAll("button")].find((b) => b.textContent.trim() === "Approve");
    ok(shown(approve), "Approve still on the card");
    ok(shown(card.querySelector(".approval-rollback")), "the undo line shows without a verified change");
    draw(chatState());
  },

  async a_receipt_shows_its_change_snapper_range_and_folded_chain() {
    $("content").replaceChildren();
    chatView.root = null;
    const r = { seq: 7, at: "10:00", tool: "pkg_install", target: "htop", tier: "T2", status: "ok", summary: "installed htop", approved_by: "user", why: null, undoable: false, undone: false, undoes: null, snapshot: "snapper root #12..#13", snapshot_failed: null, txn: "tx-20261217-1", risk: "changes installed packages · as root", prev: "0123456789abcdef0123", hash: "fedcba9876543210fedc", args: '{"packages":["htop"]}', session: "s1" };
    const s = clone(BASE);
    s.open = "activity";
    s.area = { kind: "activity", receipts: [r], note: null };
    ui.activity.sel = 7;
    draw(s);
    const d = $("content").querySelector(".detail");
    ok(d, "the detail shows");
    const t = d.textContent;
    for (const want of ["snapper root #12..#13", "tx-20261217-1", "changes installed packages · as root"]) ok(t.includes(want), want + " in " + t);
    const fold = d.querySelector("details.receipt-chain");
    ok(fold && !fold.open, "hashes folded");
    ok(!shown(fold.querySelector(".receipt-args")), "args hidden while folded");
    fold.querySelector("summary").click();
    ok(shown(fold.querySelector(".receipt-args")), "args show once opened");
    ok(fold.textContent.includes("prev 0123456789abcdef0123") && fold.textContent.includes("this fedcba9876543210fedc"), "full hashes");
    // The area rebuilds (typing in the filter, a new receipt arriving): the
    // fold stays open, and shut once shut.
    await sleep(20);
    const filter = $("content").querySelector("input.filter");
    filter.value = "htop";
    filter.dispatchEvent(new Event("input", { bubbles: true }));
    await sleep(20);
    const r2 = Object.assign({}, r, { seq: 8, target: "htop-extra", prev: r.hash, hash: "99" });
    const s2 = clone(s);
    s2.area.receipts = [r2, r];
    draw(s2);
    let now = $("content").querySelector(".detail details.receipt-chain");
    ok(now && now !== fold, "the area was rebuilt");
    ok(now.open && shown(now.querySelector(".receipt-args")), "still open after rebuilds");
    now.querySelector("summary").click();
    await sleep(20);
    draw(s2);
    now = $("content").querySelector(".detail details.receipt-chain");
    ok(!now.open, "shut stays shut after a rebuild");
    ui.activity.q = "";
    ui.activity.chain = null;
  },

  // #34: the filter picked comes back at the next start (the controller
  // keeps it, for the terminal too), and so does a pane's width after a
  // drag; a drag sends one width, when it ends, not one per step.
  async a_picked_filter_and_a_dragged_pane_are_remembered() {
    $("content").replaceChildren();
    chatView.root = null;
    const rec = (seq, status) => ({ seq, at: "10:00", tool: "svc_control", target: "cups", tier: "T1", status, summary: "restart", approved_by: "user", why: null, undoable: false, undone: false, undoes: null, snapshot: null, snapshot_failed: null, txn: null, risk: null, prev: null, hash: null, args: "{}", session: "s1" });
    const s = clone(BASE);
    s.open = "activity";
    s.area = { kind: "activity", receipts: [rec(2, "error"), rec(1, "ok")], note: null };
    const was = { filter: ui.activity.filter, pane: paneWidths.activity };
    // What the controller said was remembered, before the first draw.
    applyRemembered({ filters: { activity: "failed" }, panes: { activity: 300 } });
    draw(s);
    const c = $("content");
    eq([...c.querySelectorAll(".list-row")].length, 1, "opens on Failed: one row");
    eq(c.querySelector('.seg-btn[aria-selected="true"]').textContent, "Failed", "Failed is picked");
    eq(Math.round(c.querySelector(".pane-list").getBoundingClientRect().width), 300, "the list at its remembered width");
    __calls.length = 0;
    [...c.querySelectorAll(".seg-btn")].find((b) => b.textContent === "All").click();
    await sleep(20);
    eq([...$("content").querySelectorAll(".list-row")].length, 2, "All shows both");
    eq(__calls.filter((x) => x.cmd === "act").map((x) => x.args.action), [{ do: "remember_filter", screen: "activity", filter: "all" }], "the pick is remembered");
    // Drag the grip 80 px in ten steps: one width is sent, at the end.
    __calls.length = 0;
    const grip = $("content").querySelector(".pane-grip");
    const r = grip.getBoundingClientRect();
    const at = (x) => ({ clientX: x, clientY: r.top + 10, bubbles: true, button: 0 });
    grip.dispatchEvent(new MouseEvent("mousedown", at(r.left)));
    for (let i = 1; i <= 10; i++) document.dispatchEvent(new MouseEvent("mousemove", at(r.left + i * 8)));
    eq(__calls.length, 0, "nothing while dragging");
    document.dispatchEvent(new MouseEvent("mouseup", at(r.left + 80)));
    const sent = __calls.filter((x) => x.cmd === "act").map((x) => x.args.action);
    eq(sent, [{ do: "remember_pane", page: "activity", width: 380 }], "one width, when the drag ends");
    // A click on the grip that moves nothing sends nothing.
    __calls.length = 0;
    const g2 = $("content").querySelector(".pane-grip");
    const r2 = g2.getBoundingClientRect();
    g2.dispatchEvent(new MouseEvent("mousedown", { clientX: r2.left, clientY: r2.top + 10, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mouseup", { clientX: r2.left, clientY: r2.top + 10, bubbles: true }));
    eq(__calls.length, 0, "no width for a click");
    ui.activity.filter = was.filter;
    if (was.pane === undefined) delete paneWidths.activity; else paneWidths.activity = was.pane;
  },

  async a_finding_without_a_draft_says_why() {
    const s = clone(BASE);
    s.open = "findings";
    s.area = { kind: "findings", items: [{ id: "f1", severity: "warning", title: "mailsync keeps failing", detail: "It exited 3 times.", evidence: [], first_seen: "09:00", last_seen: "10:00", count: 3, status: "open", live: true, plan: null, draft_note: "no draft: today's drafting budget is spent" }] };
    ui.findings.sel = "f1";
    draw(s);
    const n = $("content").querySelector(".draft-note");
    ok(shown(n), "the note shows");
    eq(n.textContent, "no draft: today's drafting budget is spent", "the TUI's words");
  },

  async y_answers_a_focused_t1_card_and_a_t3_card_ignores_it() {
    __calls.length = 0;
    draw(chatState({ approval: Object.assign(approval(201), { tier: "T1", keys: CARD_KEYS }) }));
    const card = document.querySelector(".chat-approval .approval");
    card.focus();
    eq(document.activeElement, card, "the card takes the focus");
    press(card, "y");
    eq(answers(), [{ id: 201, decision: "approve" }], "y approves");
    // Typed in the card's reason field, y is text.
    __calls.length = 0;
    const why = card.querySelector("input.reason");
    why.focus();
    press(why, "y");
    eq(answers(), [], "y in the reason field answers nothing");
    // With Ctrl it's another shortcut.
    press(card, "y", { ctrlKey: true });
    eq(answers(), [], "Ctrl+y answers nothing");
    press(card, "a");
    press(card, "n");
    press(card, "Escape");
    eq(answers().map((a) => a.decision), ["allow_turn", "deny", "deny"], "a, n and Esc");
    ok(card.querySelector(".approval-keys").textContent.includes("n or Esc deny"), "the keys are named on the card");
    // The floor: single keys do nothing, and the typed field keeps its text.
    __calls.length = 0;
    draw(chatState({ approval: Object.assign(approval(202), { tier: "T3", floor: true, allow_turn: false, allow_session: null, keys: FLOOR_KEYS }) }));
    const floor = document.querySelector(".chat-approval .approval");
    floor.focus();
    for (const k of ["y", "a", "s", "n"]) press(floor, k);
    eq(answers(), [], "the floor ignores single keys");
    const typed = floor.querySelector("input.confirm");
    typed.value = "ye";
    typed.focus();
    press(typed, "Escape");
    eq(answers(), [], "Esc in the typed field is the field's");
    eq(typed.value, "ye", "the typed field keeps its text");
    ok(document.contains(typed), "the typed field stays");
    press(floor, "Escape");
    eq(answers(), [{ id: 202, decision: "deny" }], "Esc on the floor card denies");
    draw(chatState());
  },

  async keys_typed_in_the_message_box_never_answer_a_card() {
    __calls.length = 0;
    draw(chatState({ approval: Object.assign(approval(203), { keys: CARD_KEYS }) }));
    $("input").focus();
    press($("input"), "y");
    eq(answers(), [], "the box has the focus, not the card");
    draw(chatState());
  },

  async a_sheet_over_the_card_has_the_keys() {
    __calls.length = 0;
    draw(chatState({ approval: Object.assign(approval(301), { tier: "T1", keys: CARD_KEYS }) }));
    const card = document.querySelector(".chat-approval .approval");
    card.focus();
    press(card, "?");
    ok(!$("keys-modal").hidden, "? opens the shortcuts sheet");
    for (const k of ["y", "a", "n"]) press(document.activeElement, k);
    eq(answers(), [], "y, a and n answer nothing behind the sheet");
    press(document.activeElement, "Escape");
    eq({ sheetHidden: $("keys-modal").hidden, answers: answers() }, { sheetHidden: true, answers: [] }, "Esc closes the sheet and denies nothing");
    // With the sheet closed, the card has its keys again.
    press(card, "Escape");
    eq(answers(), [{ id: 301, decision: "deny" }], "then Esc denies");
    // The password box, the same.
    __calls.length = 0;
    $("pw-modal").hidden = false;
    press(card, "y");
    eq(answers(), [], "nothing behind the password box");
    $("pw-modal").hidden = true;
    draw(chatState());
  },

  async load_earlier_adds_to_the_front_and_keeps_the_rest() {
    $("content").replaceChildren();
    chatView.root = null;
    __calls.length = 0;
    const later = Array.from({ length: 5 }, (_, i) => entry({ n: 10 + i, text: "later " + i }));
    draw(chatState({ chat: later, chat_earlier: 10 }));
    const btn = $("content").querySelector(".chat-earlier button");
    ok(btn && !btn.closest("[hidden]"), "Load earlier shows");
    eq(btn.textContent, "Load earlier (10 more)", "says how many");
    const kept = $("content").querySelector(".chat-list").children[0];
    btn.click();
    eq(__calls.map((c) => c.cmd), ["chat_earlier"], "asks the controller");
    const earlier = Array.from({ length: 10 }, (_, i) => entry({ n: i, text: "earlier " + i }));
    draw(chatState({ chat: earlier.concat(later), chat_earlier: 0 }));
    const list = $("content").querySelector(".chat-list");
    eq(list.children.length, 15, "all of them");
    eq(list.children[0].textContent.includes("earlier 0"), true, "the earliest first");
    ok(list.children[10] === kept, "the entries already shown are the same nodes");
    ok($("content").querySelector(".chat-earlier").hidden, "nothing more to load");
    // Once loaded, they stay as new entries come (the controller anchors
    // at the first one loaded): the newest goes on the end.
    const firstNode = list.children[0];
    draw(chatState({ chat: earlier.concat(later, [entry({ n: 15, text: "newest" })]), chat_earlier: 0 }));
    eq(list.children.length, 16, "one on the end, none off the front");
    ok(list.children[0] === firstNode, "the earliest loaded is still first");
    ok($("content").querySelector(".chat-earlier").hidden, "no button comes back");
  },

  async before_a_load_the_front_moves_on_and_the_view_stays() {
    $("content").replaceChildren();
    chatView.root = null;
    const tall = (n) => entry({ n, text: "line " + n });
    const first = Array.from({ length: 120 }, (_, i) => tall(100 + i));
    draw(chatState({ chat: first, chat_earlier: 100 }));
    const content = $("content");
    const list = content.querySelector(".chat-list");
    // The reader is up in the middle, on the 20th entry.
    const reading = list.children[20];
    // Earlier tests' cards asked for a scroll to the bottom on the next
    // frame: let that pass first.
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    content.scrollTop += reading.getBoundingClientRect().top - content.getBoundingClientRect().top;
    ok(content.scrollHeight - content.scrollTop - content.clientHeight > 200, `well above the bottom: ${content.scrollTop} ${content.scrollHeight} ${content.clientHeight}`);
    const before = reading.getBoundingClientRect().top;
    // Two new entries: two leave the front of the tail.
    draw(chatState({ chat: first.slice(2).concat([tall(220), tall(221)]), chat_earlier: 102 }));
    ok(list.children[18] === reading, "kept, two places up");
    const after = reading.getBoundingClientRect().top;
    ok(Math.abs(after - before) < 2, `the view stays on it: ${before} then ${after}`);
  },

  async loading_earlier_keeps_the_view_on_what_was_read() {
    $("content").replaceChildren();
    chatView.root = null;
    const line = (n) => entry({ n, text: "line " + n });
    const tail = Array.from({ length: 120 }, (_, i) => line(300 + i));
    draw(chatState({ chat: tail, chat_earlier: 300 }));
    const content = $("content");
    const list = content.querySelector(".chat-list");
    const reading = list.children[20];
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    content.scrollTop += reading.getBoundingClientRect().top - content.getBoundingClientRect().top;
    const before = reading.getBoundingClientRect().top;
    const earlier = Array.from({ length: 30 }, (_, i) => line(270 + i));
    draw(chatState({ chat: earlier.concat(tail), chat_earlier: 270 }));
    ok(list.children[50] === reading, "kept, thirty places down");
    const after = reading.getBoundingClientRect().top;
    ok(Math.abs(after - before) < 2, `the view stays on it: ${before} then ${after}`);
  },

  async show_all_fetches_the_whole_output() {
    $("content").replaceChildren();
    chatView.root = null;
    __calls.length = 0;
    window.__answers = { full_result: "the whole output" };
    draw(chatState({ chat: [entry({ n: 7, who: "tool", tool: toolOf({ call: "call-7", result: "the start…", cut: true }) })] }));
    const card = $("content").querySelector("details.tool");
    card.open = true;
    const btn = [...card.querySelectorAll("button")].find((b) => b.textContent === "Show all");
    ok(btn, "Show all on a cut output");
    btn.click();
    await sleep(10);
    eq(__calls.filter((c) => c.cmd === "full_result").map((c) => c.args), [{ n: 7, call: "call-7" }], "asks for that call");
    eq(card.querySelector(".tool-result").textContent, "the whole output", "shows all of it");
    ok(![...card.querySelectorAll("button")].some((b) => b.textContent === "Show all"), "the button goes");
    window.__answers = {};
    draw(chatState({ chat: [entry({ n: 8, who: "tool", tool: toolOf({ call: "call-8" }) })] }));
    ok(![...$("content").querySelectorAll("button")].some((b) => b.textContent === "Show all"), "none on a whole output");
  },

  async a_verified_change_is_bracketed_with_the_rounds_money() {
    $("content").replaceChildren();
    chatView.root = null;
    const round = { cost: "$0.0123", tokens: "12.4k in · 310 out", session: "$1.50" };
    draw(chatState({ chat: [
      entry({ n: 0, who: "tool", tool: toolOf({ tool: "change_begin" }), mark: { kind: "begin", goal: "fix dns", checks: ["dig works", "resolv ok"] }, round }),
      entry({ n: 1, who: "tool", tool: toolOf({ tool: "fs_edit", summary: "edit resolv.conf" }), mark: { kind: "inside" } }),
      entry({ n: 2, who: "tool", tool: toolOf({ tool: "change_commit" }), mark: { kind: "end", ok: true, word: "verified · kept", rest: "2 of 2 checks", seq: 12 } }),
      entry({ n: 3, who: "reeve", text: "Done.", round: { cost: "$0.0040", tokens: "13k in · 80 out", session: "$1.54" } }),
    ] }));
    const c = $("content");
    const begin = c.querySelector(".change-begin");
    ok(begin, "the change opens");
    eq(begin.querySelector(".change-word").textContent, "verified change", "the TUI's words");
    ok(begin.textContent.includes("fix dns") && begin.textContent.includes("checks  dig works · resolv ok"), "goal and checks: " + begin.textContent);
    ok(begin.textContent.includes("12.4k in · 310 out") && begin.textContent.includes("session $1.50"), "its round");
    ok(c.querySelector(".entry-tool.in-change"), "the step inside is bracketed");
    const end = c.querySelector(".change-end.ok");
    ok(end && end.textContent.includes("verified · kept") && end.textContent.includes("#12"), "the change closes");
    const reply = c.querySelector(".entry-reeve");
    ok(!reply.classList.contains("in-change"), "after the change: outside");
    eq([...reply.querySelectorAll(".round > span")].map((x) => x.textContent), ["13k in · 80 out", "$0.0040", "session $1.54"], "tokens, cost, running total");
    eq(getComputedStyle(c.querySelector(".in-change")).boxShadow.includes("inset"), true, "a bracket down the side");
  },

  async the_header_shows_the_battery() {
    draw(chatState({ battery: { pct: 87, charging: true, short: "⚡87%", long: "Battery 87%, charging" } }));
    const b = $("battery-chip");
    ok(!b.hidden, "shown");
    eq([b.textContent, b.title], ["87%", "Battery 87%, charging"], "the level, and the TUI's words");
    ok(b.querySelector(".battery-bolt"), "a bolt while charging");
    draw(chatState({ battery: { pct: 9, charging: false, short: "▮9%", long: "Battery 9%, discharging" } }));
    ok(b.classList.contains("low"), "low and not charging");
    ok(!b.querySelector(".battery-bolt"), "no bolt");
    draw(chatState());
    ok(b.hidden, "no battery, no chip");
  },

  async health_draws_temperature_network_and_disks() {
    const s = clone(BASE);
    s.open = "health";
    const pts = (f) => Array.from({ length: 24 }, (_, i) => f(i));
    s.area = { kind: "system", changed: false, days: 1, loading: false, report: {
      headlines: [], stats: [["CPU %", 1, 2, 3]], cpu: pts((i) => i), mem: pts(() => 40), temp: pts((i) => (i % 5 ? 50 + i : null)), rx: pts((i) => i * 1000),
      temp_caption: "avg 52 · peak 81°C", net_caption: "peak 23K/s", net_top: 23000, net_top_label: "23K/s", net_mid_label: "12K/s",
      disks: [{ mount: "/home", used: 0.8, grows: "+1.0G", full_in: "20 days", soon: true }, { mount: "/", used: 0.3, grows: "—", full_in: "years", soon: false }],
      coverage: 0.9, installed: [], upgraded: [], removed: [], reboot_for: null, etc: [], etc_total: 0, units_enabled: [], units_disabled: [], receipts: 0 } };
    draw(s, true);
    const heads = [...$("content").querySelectorAll(".card-head strong")].map((x) => x.textContent);
    for (const want of ["CPU %", "Memory %", "Temperature", "Network in", "Disks"]) ok(heads.includes(want), want + " in " + heads.join(", "));
    const temp = [...$("content").querySelectorAll(".card")].find((c) => c.querySelector("strong").textContent === "Temperature");
    ok(temp.textContent.includes("avg 52 · peak 81°C"), "the caption");
    eq([...temp.querySelectorAll(".chart-y span")].map((x) => x.textContent), ["100°C", "50°C", "0°C"], "its scale");
    const net = [...$("content").querySelectorAll(".card")].find((c) => c.querySelector("strong").textContent === "Network in");
    eq([...net.querySelectorAll(".chart-y span")].map((x) => x.textContent), ["23K/s", "12K/s", "0"], "the network's scale");
    const rows = [...$("content").querySelectorAll(".disk-forecast tbody tr")].map((r) => [...r.children].map((td) => td.textContent));
    eq(rows, [["/home", "80%", "+1.0G", "20 days"], ["/", "30%", "—", "years"]], "grows/day and full in");
    ok($("content").querySelector(".disk-forecast tbody tr td:last-child").classList.contains("warn"), "soon is a warning");
    // No sensor: no temperature chart.
    s.area.report.temp_caption = "";
    draw(s, true);
    ok(![...$("content").querySelectorAll(".card-head strong")].some((x) => x.textContent === "Temperature"), "no sensor, no chart");
  },

  async a_two_thousand_row_diff_reads_to_its_end_and_the_card_waits() {
    __calls.length = 0;
    const a = bigApproval(31);
    draw(chatState({ approval: a, busy: true }));
    const card = document.querySelector(".chat-approval .approval");
    ok(card.textContent.includes("400 of 2,000 rows"), "the card says how much it shows");
    const see = [...card.querySelectorAll("button")].find((b) => b.textContent === "See all 2,000 rows");
    ok(see, "the card offers the whole diff");
    see.click();
    eq(pagerCalls(), [{ do: "pager_open", approval: 31 }], "it asks for the pager on this card");
    // The controller opens it.
    draw(chatState({ approval: a, busy: true, pager: pagerState(0) }));
    const m = $("pager-modal");
    eq(m.hidden, false, "the pager shows");
    eq($("pager-close").textContent, "Back to the request", "its way back");
    eq($("pager-start").disabled, true, "at the start");
    const list = $("pager-rows");
    eq(list.querySelectorAll(".diff-row").length, 500, "a page of rows");
    ok(list.scrollHeight > list.clientHeight, "the rows scroll");
    $("pager-next").click();
    eq(pagerCalls().pop(), { do: "pager_go", top: 500 }, "later rows");
    $("pager-end").click();
    eq(pagerCalls().pop(), { do: "pager_end" }, "the end");
    draw(chatState({ approval: a, busy: true, pager: pagerState(1500) }));
    eq(list.scrollTop, 0, "a new page starts at its top");
    list.scrollTop = list.scrollHeight;
    await sleep(20);
    const last = list.lastElementChild;
    eq(last.textContent, "2000+row 1999", "the last row");
    const r = last.getBoundingClientRect(), box = list.getBoundingClientRect();
    ok(r.bottom <= box.bottom + 1 && r.top >= box.top - 1, "the last row is on screen");
    eq($("pager-end").disabled, true, "nothing after it");
    eq($("pager-pos").textContent, "rows 1501–2000 of 2,000", "where it is");
    // Esc closes it, and neither answers the card nor stops the turn.
    $("pager-query").focus();
    document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    eq(pagerCalls().pop(), { do: "pager_close" }, "esc closes it");
    eq(answered(), [], "nothing answered, nothing stopped");
    draw(chatState({ approval: a, busy: true }));
    eq(m.hidden, true, "closed");
    ok(document.querySelector(".chat-approval .approval"), "the card is still there");
    eq(answered(), [], "still nothing answered");
    draw(chatState());
  },

  async the_pagers_search_finds_and_shows_the_hit() {
    __calls.length = 0;
    draw(chatState({ pager: pagerState(0) }));
    $("pager-query").value = "row 420";
    $("pager-query").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    eq(pagerCalls().pop(), { do: "pager_find", query: "row 420", back: false }, "enter finds the next");
    $("pager-query").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", shiftKey: true, bubbles: true, cancelable: true }));
    eq(pagerCalls().pop(), { do: "pager_find", query: "row 420", back: true }, "shift+enter the one before");
    draw(chatState({ pager: pagerState(0, { query: "row 420", hit: 420 }) }));
    const hit = $("pager-rows").querySelector(".pager-hit");
    ok(hit && hit.textContent === "421+row 420", "the hit is marked");
    const r = hit.getBoundingClientRect(), box = $("pager-rows").getBoundingClientRect();
    ok(r.top >= box.top && r.bottom <= box.bottom, "and scrolled into view");
    eq($("pager-query").value, "row 420", "the search stays");
    eq($("pager-older").hidden, true, "no steps for a card");
    draw(chatState());
  },

  async a_tool_card_shows_its_full_output() {
    __calls.length = 0;
    const tool = { tool: "shell", tier: "T0", summary: "journalctl -b", status: "ok", result: "exit 0", cut: false, diff: null, call: "call-7", more: "Show full output", rows_note: null, seq: 3, undoable: false, approved_by: null };
    draw(chatState({ chat: [{ who: "tool", text: "", at: "10:00", tool, usd: null, no_model: false }] }));
    const b = [...document.querySelectorAll(".chat-list button")].find((x) => x.textContent === "Show full output");
    ok(b, "the button");
    b.click();
    eq(pagerCalls(), [{ do: "pager_open", tool: "call-7" }], "opens the pager on that step");
    draw(chatState({ pager: { title: "journalctl -b · output", about: "tool", back: "Close", total: 2, top: 0, rows: [{ at: 0, kind: "text", line: null, text: "a" }, { at: 1, kind: "text", line: null, text: "b" }], position: "rows 1–2 of 2", query: "", hit: null, note: null } }));
    eq($("pager-older").hidden, false, "steps between results");
    eq($("pager-close").textContent, "Close");
    eq($("pager-rows").textContent, "ab");
    $("pager-older").click();
    eq(pagerCalls().pop(), { do: "pager_step", to: "older" });
    draw(chatState());
    eq($("pager-modal").hidden, true);
  },

  // The TUI wraps long rows in its pager; the window does too, and
  // nothing past the edge is lost. Clicks and the wheel land on the pager,
  // not the page under it.
  async the_pager_wraps_long_rows_and_covers_the_page() {
    __calls.length = 0;
    let json = "{";
    for (let i = 0; i < 240; i++) json += `"k${String(i).padStart(3, "0")}":"v${String(i).padStart(3, "0")}",`;
    json += '"NEEDLE":true}';
    const rows = [{ at: 0, kind: "text", line: null, text: "before" }, { at: 1, kind: "text", line: null, text: json }, { at: 2, kind: "text", line: null, text: "after" }];
    draw(chatState({ pager: { title: "cat config.json · output", about: "tool", back: "Close", total: 3, top: 0, rows, position: "rows 1–3 of 3", query: "needle", hit: 1, note: null } }));
    const list = $("pager-rows");
    eq(list.scrollWidth <= list.clientWidth + 1, true, "no row runs past the edge");
    const long = list.querySelectorAll(".diff-row")[1].querySelector(".diff-text");
    ok(long.getBoundingClientRect().height > 3 * (parseFloat(getComputedStyle(long).lineHeight) || 16), "the long row wraps over many lines");
    eq(long.textContent.endsWith('"NEEDLE":true}'), true, "to its last character");
    // A point over the page under the modal hits the modal.
    const box = $("pager-modal").getBoundingClientRect();
    const under = document.elementFromPoint(box.left + 5, box.top + 5);
    ok($("pager-modal").contains(under), "the pager takes clicks: " + (under && under.className));
    draw(chatState());
  },

  // The controller sends the rows only with a new page; a state without
  // them (the vitals ticked) keeps the rows shown, where they were.
  async the_pager_keeps_its_rows_until_a_new_page_comes() {
    __calls.length = 0;
    draw(chatState({ pager: pagerState(0, { page: 7 }) }));
    const list = $("pager-rows");
    eq(list.querySelectorAll(".diff-row").length, 500, "the page");
    list.scrollTop = 4000;
    const first = list.firstElementChild;
    draw(chatState({ pager: pagerState(0, { page: 7, rows: null }), busy: true }));
    eq(list.querySelectorAll(".diff-row").length, 500, "still the page");
    ok(list.firstElementChild === first, "not drawn again");
    ok(list.scrollTop > 0, "where it was");
    $("pager-next").click();
    eq(pagerCalls().pop(), { do: "pager_go", top: 500 }, "next counts the rows kept");
    draw(chatState({ pager: pagerState(500, { page: 8 }) }));
    eq(list.firstElementChild.textContent, "501+row 500", "the new page's rows");
    $("pager-prev").click();
    eq(pagerCalls().pop(), { do: "pager_go", top: 0 });
    draw(chatState());
  },

  // ? over the pager does nothing (the TUI's pager takes every key): no
  // sheet hidden under it, and Esc still closes the pager alone.
  async question_mark_over_the_pager_opens_no_sheet() {
    __calls.length = 0;
    keysTable = KEYS;
    draw(chatState({ pager: pagerState(0) }));
    $("pager-close").focus();
    press(document.activeElement, "?");
    eq($("keys-modal").hidden, true, "no sheet under the pager");
    press(document.activeElement, "Escape");
    eq(pagerCalls().pop(), { do: "pager_close" }, "esc closes the pager");
    draw(chatState());
    eq({ pager: $("pager-modal").hidden, sheet: $("keys-modal").hidden }, { pager: true, sheet: true }, "nothing left open");
  },

  async fifty_approval_cards_add_no_document_click_listeners() {
    draw(chatState());
    const before = window.__docClicks;
    for (let i = 1; i <= 50; i++) {
      draw(chatState({ approval: approval(i) }));
      ok(document.querySelector(".chat-approval .approval"), "card " + i + " shown");
      draw(chatState());
      ok(!document.querySelector(".chat-approval .approval"), "card " + i + " closed");
    }
    eq(window.__docClicks - before, 0, "document click listeners added over 50 cards");
  },

  async a_click_elsewhere_still_closes_the_allow_menu() {
    draw(chatState({ approval: approval(99) }));
    const toggle = [...document.querySelectorAll(".chat-approval button")].find((b) => b.textContent.trim() === "Allow");
    const menu = document.querySelector(".chat-approval .menu");
    toggle.click();
    eq(menu.hidden, false, "opened");
    document.querySelector(".chat-approval .approval-why, .chat-approval .approval-cmd").click();
    eq(menu.hidden, true, "closed by a click elsewhere");
    toggle.click();
    eq(menu.hidden, false, "opens again");
    toggle.click();
    eq(menu.hidden, true, "the toggle closes it");
    draw(chatState());
  },

  async the_edges_and_corners_resize_the_right_way() {
    draw(chatState());
    const W = window.innerWidth, H = window.innerHeight;
    const b = resizeBand(window.devicePixelRatio);
    const at = { North: [W / 2, 1], South: [W / 2, H - 2], West: [1, H / 2], East: [W - 2, H / 2], NorthWest: [1, 1], NorthEast: [W - 2, 1], SouthWest: [1, H - 2], SouthEast: [W - 2, H - 2] };
    const cursor = { North: "ns-resize", South: "ns-resize", West: "ew-resize", East: "ew-resize", NorthWest: "nwse-resize", SouthEast: "nwse-resize", NorthEast: "nesw-resize", SouthWest: "nesw-resize" };
    for (const [dir, [x, y]] of Object.entries(at)) {
      const h = document.elementFromPoint(x, y);
      ok(h && h.dataset && h.dataset.resize === dir, `${dir} at ${x},${y}: got ${h && h.outerHTML.slice(0, 80)}`);
      eq(getComputedStyle(h).cursor, cursor[dir], dir + " cursor");
      __win.length = 0;
      h.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, clientX: x, clientY: y }));
      eq(__win, [["startResizeDragging", dir]], dir + " press");
      __win.length = 0;
      h.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 2, clientX: x, clientY: y }));
      eq(__win, [], dir + " right button does nothing");
    }
    // Just inside the band is the page, not a handle.
    const inside = document.elementFromPoint(b + 1, H / 2);
    ok(!inside.closest("[data-resize]"), `${b + 1}px in is the page`);
    // Over a modal too.
    $("keys-modal").hidden = false;
    eq(document.elementFromPoint(W - 2, H / 2).dataset.resize, "East", "over a modal");
    $("keys-modal").hidden = true;
  },

  async the_band_follows_the_display_scale() {
    const want = Number((location.hash.match(/ratio=(\d+)/) || [])[1] || 0);
    if (want) eq(window.devicePixelRatio, want, "WebKitGTK's devicePixelRatio under GDK_SCALE");
    eq(getComputedStyle(document.documentElement).getPropertyValue("--rz").trim(), resizeBand(window.devicePixelRatio) + "px", "--rz");
    eq([resizeBand(1), resizeBand(2), resizeBand(1.5), resizeBand(0), resizeBand(undefined), resizeBand(3)], [5, 10, 10, 5, 5, 15], "bands");
  },

  // Tauri's GTK hook starts a resize on the press itself, from its own hit
  // test (tauri-runtime-wry undecorated_resizing.rs), before the page sees
  // it. The page's strips must say the same direction at every point, or
  // the cursor shows one way and the window pulls another (#70).
  async the_strips_match_tauris_hit_test_at_every_point_near_the_edges() {
    const W = window.innerWidth, H = window.innerHeight;
    const own = Object.getOwnPropertyDescriptor(window, "devicePixelRatio");
    for (const ratio of [1, 2]) {
      Object.defineProperty(window, "devicePixelRatio", { value: ratio, configurable: true });
      __onResized[0]({});
      await sleep(20);
      const b = 5 * ratio;
      eq(resizeBand(ratio), b, "band at " + ratio + "x");
      const tauri = (x, y) => {
        const v = (y < b ? "North" : y >= H - b ? "South" : "") + (x < b ? "West" : x >= W - b ? "East" : "");
        return v || null;
      };
      const xs = [], ys = [];
      for (let d = 0; d < 2 * b + 4; d++) { xs.push(d, W / 2, W - 1 - d); ys.push(d, H / 2, H - 1 - d); }
      for (const x of xs) {
        for (const y of ys) {
          const h = document.elementFromPoint(x, y);
          const page = h && h.closest("[data-resize]") ? h.dataset.resize : null;
          eq(page, tauri(x, y), `at ${ratio}x, point ${x},${y}`);
        }
      }
    }
    if (own) Object.defineProperty(window, "devicePixelRatio", own);
    else delete window.devicePixelRatio;
    __onResized[0]({});
    await sleep(20);
  },

  async a_maximised_window_has_no_edges() {
    ok(__onResized.length === 1, "listens for resizes: " + __onResized.length);
    window.__max = true;
    __onResized[0]({});
    await sleep(20);
    const W = window.innerWidth, H = window.innerHeight;
    ok(!document.elementFromPoint(W - 2, H / 2).closest("[data-resize]"), "no edge when maximised");
    window.__max = false;
    __onResized[0]({});
    await sleep(20);
    eq(document.elementFromPoint(W - 2, H / 2).dataset.resize, "East", "back when restored");
  },

  async the_chart_middle_is_exact_and_centred() {
    const pts = Array.from({ length: 50 }, (_, i) => i);
    for (const [days, want] of [[1, ["24 h ago", "12 h ago", "now"]], [7, ["7 days ago", "3½ days ago", "now"]], [30, ["30 days ago", "15 days ago", "now"]]]) {
      $("content").replaceChildren(el("div", { style: "width:600px" }, chartCard("CPU", pts, days)));
      const x = $("content").querySelector(".chart-x");
      eq([...x.children].map((c) => c.textContent), want, days + " days labels");
      const plot = $("content").querySelector(".chart-wrap svg").getBoundingClientRect();
      const r = x.children[1].getBoundingClientRect();
      const mid = r.left + r.width / 2, pm = plot.left + plot.width / 2;
      ok(Math.abs(mid - pm) <= 1, `${days} days: middle label at ${mid}, plot middle ${pm}`);
      const last = x.children[2].getBoundingClientRect();
      ok(Math.abs(last.right - plot.right) <= 1, `${days} days: now at the right end (${last.right} vs ${plot.right})`);
      const first = x.children[0].getBoundingClientRect();
      ok(Math.abs(first.left - plot.left) <= 1, `${days} days: start at the left end`);
    }
  },

  // The ? sheet is reeve-app's table (keys.js is what the `keys` command
  // returns): every row shows, it opens at the area's section, scrolls to
  // the end, and ? or Esc closes it.
  async the_keys_sheet_is_the_shared_table() {
    const press = (key) => document.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    keysTable = KEYS;
    draw(chatState({ open: "findings" }));
    document.activeElement.blur();
    press("?");
    eq($("keys-modal").hidden, false, "? opens it");
    const list = $("keys-list");
    const secs = [...list.querySelectorAll(".keys-section")];
    eq(secs.map((s) => s.dataset.section), KEYS.map((s) => s.id), "a section for each of the table's");
    eq(list.querySelectorAll("dt").length, KEYS.reduce((n, s) => n + s.rows.length, 0), "every row");
    eq(secs[secs.length - 1].dataset.section, "commands", "commands last");
    ok(list.textContent.includes("/providers") && list.textContent.includes("/quit"), "the commands");
    const kbds = [...secs[0].querySelectorAll("dt")[0].querySelectorAll("kbd")].map((k) => k.textContent);
    eq(kbds, ["F1–F8"], "keycaps");
    ok([...list.querySelectorAll("kbd")].some((k) => k.textContent === "Ctrl"), "Ctrl as a keycap");
    // An area with no keys of its own: the top, Everywhere marked.
    eq(list.scrollTop, 0, "at the top for an area with no keys of its own");
    ok(secs[0].classList.contains("here"), "Everywhere marked");
    // Scrolls, to the very end: the last command is in view.
    ok(list.scrollHeight > list.clientHeight, `it scrolls (${list.scrollHeight} > ${list.clientHeight})`);
    list.scrollTop = list.scrollHeight;
    const last = [...list.querySelectorAll("dd")].pop().getBoundingClientRect();
    const box = list.getBoundingClientRect();
    ok(last.bottom <= box.bottom + 1 && last.top >= box.top, "the last row in view at the end");
    const card = document.querySelector(".keys-card").getBoundingClientRect();
    ok(card.top >= 0 && card.bottom <= window.innerHeight, "the card fits the window");
    press("?");
    eq($("keys-modal").hidden, true, "? closes it");
    // From the chat: the message box's keys, scrolled to.
    draw(chatState());
    $("help-btn").click();
    eq($("keys-modal").hidden, false, "the ? button opens it");
    const here = list.querySelector(".keys-section.here");
    eq(here && here.dataset.section, "message", "the message box's section marked");
    const top = here.getBoundingClientRect().top - list.getBoundingClientRect().top;
    ok(Math.abs(top) <= 1, `scrolled to it (${top})`);
    ok(list.scrollTop > 0, "scrolled down");
    press("Escape");
    eq($("keys-modal").hidden, true, "Esc closes it");
    // Typing ? in the message box is a question mark, not the sheet.
    $("input").focus();
    press("?");
    eq($("keys-modal").hidden, true, "not from the message box");
    $("input").blur();
  },

  async the_setup_panel_keeps_other_system_lines() {
    $("content").replaceChildren();
    chatView.root = null;
    draw(chatState({ ready: false, chat: [sys("Reeve isn't connected to a model yet. Opening /providers.", true), sys("reeved couldn't start: no systemd here.")] }));
    const c = $("content");
    ok(c.querySelector(".empty-setup"), "the setup panel shows");
    const t = c.textContent;
    ok(t.includes("reeved couldn't start: no systemd here."), "the other system line shows");
    ok(!t.includes("Reeve isn't connected to a model yet. Opening"), "the no-model line doesn't");
    // A new system line arrives while still in setup: it shows too.
    draw(chatState({ ready: false, chat: [sys("a", true), sys("reeved couldn't start: no systemd here."), sys("Drawing the state of the machine (last 7 days)…")] }));
    ok(c.querySelector(".empty-setup"), "still the setup panel");
    ok(c.textContent.includes("Drawing the state of the machine"), "the newer line shows");
    eq(c.querySelectorAll(".entry-system").length, 2, "two system lines");
    // Only the no-model note: the panel alone.
    draw(chatState({ ready: false, chat: [sys("Welcome to Reeve. There's no API key", true)] }));
    eq(c.querySelectorAll(".entry-system").length, 0, "no lines");
    ok(c.querySelector(".empty-setup"), "panel");
    // Connected: the chat as usual.
    draw(chatState({ ready: true, chat: [sys("Connected: m via c.")] }));
    ok(!c.querySelector(".empty-setup"), "no panel once connected");
    eq(c.querySelectorAll(".entry-system").length, 1, "the line");
  },

  // #34: Settings' read-only cards are forms, the same fields as the
  // TUI's /settings, each sending what was typed for the controller's check.
  async settings_sections_are_forms_that_send_what_is_typed() {
    const s = clone(BASE);
    s.open = "settings";
    s.area = clone(SETTINGS_AREA);
    draw(s, true);
    const c = $("content");
    for (const id of ["connections", "privacy", "approvals", "spend", "observer", "updates"]) ok(c.querySelector("#sec-" + id), "section " + id);
    const navs = [...c.querySelectorAll('[aria-label="Settings sections"] .seg-btn')].map((b) => b.textContent);
    for (const want of ["Spend", "Updates", "Approvals"]) ok(navs.includes(want), want + " in " + navs.join(", "));
    ok(!c.textContent.includes("set in ~/.reeve/config.toml") && !c.textContent.includes("config.toml under"), "no read-only config.toml cards");
    // Each section's rows, with the controls their kinds ask for.
    const row = (key) => c.querySelector(`.setting[data-key="${CSS.escape(key)}"]`);
    for (const key of ["spend.daily_usd", "spend.warn_usd", "privacy.terms", "observer.notify", "observer.disk_warn", "disk_warn:/home", "observer.temp_warn", "approvals.undoable", "approvals.password_minutes", "snapshots.enabled", "memory.survey", "updates.check", "reasoning", "tray.enabled", "pricing:my/model"]) ok(shown(row(key)), key + " shows");
    ok(!row("connection:openai"), "a connection's address is on its card, not a row");
    eq(row("spend.daily_usd").querySelector("input").value, "5", "the cap");
    ok(row("spend.daily_usd").textContent.includes("$"), "in dollars");
    ok(row("observer.temp_warn").textContent.includes("°C"), "in degrees");
    eq(row("reasoning").querySelector("select").value, "medium", "a choice");
    ok(row("updates.check").querySelector('input[role="switch"]').checked, "a switch, on");
    // A number typed and committed is sent as typed.
    __calls.length = 0;
    const cap = row("spend.daily_usd").querySelector("input");
    cap.value = "7.5";
    cap.dispatchEvent(new Event("change"));
    const sets = () => __calls.filter((x) => x.cmd === "act" && x.args.action.do === "set").map((x) => x.args.action);
    eq(sets(), [{ do: "set", key: "spend.daily_usd", value: "7.5" }], "the cap");
    // A half-typed number is sent as typed, for the shared check to refuse,
    // never as "" (which on a mount's level means remove).
    __calls.length = 0;
    const mount = row("disk_warn:/home").querySelector("input");
    eq(mount.type, "text", "typed as text");
    for (const bad of ["9e", "-"]) {
      mount.value = bad;
      press(mount, "Enter");
    }
    eq(sets(), [{ do: "set", key: "disk_warn:/home", value: "9e" }, { do: "set", key: "disk_warn:/home", value: "-" }], "as typed");
    // A switch sends on or off; a choice its value.
    __calls.length = 0;
    row("updates.check").querySelector("input").click();
    const sel = row("reasoning").querySelector("select");
    sel.value = "high";
    sel.dispatchEvent(new Event("change"));
    eq(sets(), [{ do: "set", key: "updates.check", value: "off" }, { do: "set", key: "reasoning", value: "high" }], "switch and choice");
    // Words to mask: text, sent on Enter.
    __calls.length = 0;
    const terms = row("privacy.terms").querySelector("input");
    terms.value = "acme, project-x";
    press(terms, "Enter");
    eq(sets(), [{ do: "set", key: "privacy.terms", value: "acme, project-x" }], "terms");
    // A mount's level and a price are added, and taken away.
    __calls.length = 0;
    const addMount = row("disk_warn:+").querySelector("input");
    addMount.value = "/var 85";
    row("disk_warn:+").querySelector("button").click();
    row("pricing:my/model").querySelector(".btn-ghost-danger").click();
    eq(sets(), [{ do: "set", key: "disk_warn:+", value: "/var 85" }, { do: "set", key: "pricing:my/model", value: "" }], "add and remove");
    eq(addMount.value, "", "the add box empties");
    // A connection's address is edited on its card, and it can be removed.
    __calls.length = 0;
    const card = [...c.querySelectorAll(".card")].find((x) => x.querySelector(".card-head strong") && x.querySelector(".card-head strong").textContent === "openai");
    [...card.querySelectorAll("button")].find((b) => b.textContent === "Edit address").click();
    const addr = $("content").querySelector('[data-keep="addr-openai"]');
    ok(addr, "the address box");
    addr.value = "https://proxy.example.com/v1";
    press(addr, "Enter");
    eq(sets(), [{ do: "set", key: "connection:openai", value: "https://proxy.example.com/v1" }], "address");
    draw(s, true);
    const card2 = [...$("content").querySelectorAll(".card")].find((x) => x.querySelector(".card-head strong") && x.querySelector(".card-head strong").textContent === "openai");
    __calls.length = 0;
    card2.querySelector('[aria-label="Remove openai"]').click();
    eq(__calls.filter((x) => x.cmd === "act").map((x) => x.args.action), [{ do: "remove_connection", connection: "openai" }], "remove asks the controller, which asks you");
  },

  async settings_asks_before_a_raise_and_shows_a_refusal() {
    const s = clone(BASE);
    s.open = "settings";
    s.area = clone(SETTINGS_AREA);
    s.area.form.confirm = { kind: "raise", key: "spend.daily_usd", value: "20", question: "Raise the daily cap from $5.00 to $20.00? Spent so far: $1.25 today, $9.50 this month, $0.10 this session." };
    draw(s, true);
    const box = $("content").querySelector(".setting-confirm");
    ok(shown(box), "the question shows");
    ok(box.compareDocumentPosition($("sec-spend")) & Node.DOCUMENT_POSITION_PRECEDING, "in Spend");
    ok(box.textContent.includes("$1.25 today"), "with today's spend");
    __calls.length = 0;
    [...box.querySelectorAll("button")].find((b) => b.textContent === "Raise it").click();
    [...box.querySelectorAll("button")].find((b) => b.textContent === "Keep it").click();
    eq(__calls.filter((x) => x.cmd === "act").map((x) => x.args.action), [{ do: "set", key: "spend.daily_usd", value: "20", confirmed: true }, { do: "settings_cancel" }], "yes and no");
    // A removal asks above the connections.
    s.area.form.confirm = { kind: "remove", key: "openai", value: "", question: "Remove the connection openai? Its stored key in ~/.reeve/keys is deleted too; config.toml isn't changed." };
    draw(s, true);
    const rm = $("content").querySelector(".setting-confirm");
    ok(rm.compareDocumentPosition($("sec-observer")) & Node.DOCUMENT_POSITION_FOLLOWING, "in Connections");
    __calls.length = 0;
    [...rm.querySelectorAll("button")].find((b) => b.textContent === "Remove it").click();
    eq(__calls.filter((x) => x.cmd === "act").map((x) => x.args.action), [{ do: "remove_connection", connection: "openai", confirmed: true }], "remove");
    // A refusal shows in the section the change was made in.
    s.area.form.confirm = null;
    s.area.form.note = { ok: false, text: "the temperature warning must be between 40 and 120 °C" };
    ui.settings.last = "observer";
    draw(s, true);
    const notes = [...$("content").querySelectorAll(".area-note.err")].map((n) => n.textContent);
    eq(notes, ["the temperature warning must be between 40 and 120 °C"], "one note");
    const note = $("content").querySelector(".area-note.err");
    ok(note.compareDocumentPosition($("sec-observer")) & Node.DOCUMENT_POSITION_PRECEDING, "after Observer's heading");
    ok(note.compareDocumentPosition($("sec-privacy")) & Node.DOCUMENT_POSITION_FOLLOWING, "before Privacy's");
  },

  // #26 and #106: GitHub's short delimiters make a table, colons align
  // its columns, and a pipe inside code or escaped stays in its cell.
  async a_reply_table_takes_short_delimiters_and_lines_up() {
    $("content").replaceChildren();
    chatView.root = null;
    const text = "Three units failed.\n\n| unit | fails | last | why |\n|:-|-:|:-:|-|\n| mailsync.service | 14 | Tue | `imap | timeout` |\n| cups.service | 1 | Mon | a \\| b |\n\nmailsync is the one.";
    draw(chatState({ chat: [{ who: "reeve", text, at: "10:00", tool: null, usd: null, no_model: false }] }));
    const table = $("content").querySelector(".md-table table");
    ok(table, "a table");
    const cells = [...table.querySelectorAll("tr")].map((tr) => [...tr.children].map((c) => c.textContent));
    eq(cells, [["unit", "fails", "last", "why"], ["mailsync.service", "14", "Tue", "imap | timeout"], ["cups.service", "1", "Mon", "a | b"]], "cells");
    const align = [...table.querySelectorAll("tbody tr:first-child td")].map((c) => getComputedStyle(c).textAlign.replace("start", "left"));
    eq(align, ["left", "right", "center", "left"], "alignment");
    ok($("content").textContent.includes("mailsync is the one."), "the text after the table");
  },
};

// The Settings page as the controller sends it, at Appearance.
function settingsState(appearance, ui) {
  const s = clone(BASE);
  s.open = "settings";
  s.ui = Object.assign({ theme: "slate", palette: null, animate: true }, ui || {});
  const look = (theme) => ({ theme, palette: null, animate: true });
  s.area = {
    kind: "settings", connections: [], models: null, kinds: [["openai", "OpenAI-compatible"]], yolo: false, auto_undo: false,
    observer: null, drafter_models: null, privacy: null, focus: "appearance",
    appearance: Object.assign({
      theme: "slate", animate: true, mouse: true, fallback: null,
      choices: [["auto", "Auto"], ["slate", "Slate"], ["ink", "Ink"], ["brass", "Brass"], ["light", "Light"], ["high-contrast", "High contrast"], ["omarchy", "Omarchy"]]
        .map(([id, label]) => ({ id, label, about: "about " + id, look: look(["auto", "omarchy"].includes(id) ? "auto" : id) })),
    }, appearance || {}),
  };
  return s;
}
const rootVar = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const rgbList = (css) => (css.match(/[\d.]+/g) || []).slice(0, 3).map(Number);
function lum(rgb) {
  const [r, g, b] = rgb.map((v) => { const c = v / 255; return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05); };

Object.assign(tests, {
  // #34: each name on the shared list is a CSS set the page switches to.
  async each_theme_is_a_css_set_the_page_switches_to() {
    for (const [theme, bg] of [["slate", "#0b0e12"], ["ink", "#151412"], ["brass", "#0e1320"], ["light", "#f8fafc"], ["high-contrast", "#000000"]]) {
      draw(settingsState({ theme }, { theme }));
      eq(document.documentElement.dataset.theme, theme, "data-theme");
      eq(rootVar("--bg"), bg, theme + " --bg");
      eq(rgbList(getComputedStyle(document.body).backgroundColor), rgbList(hexToRgb(bg)), theme + " body ground");
    }
    // Auto: Slate or Light by the desktop's scheme (Xvfb's is light? either way it's one of them).
    draw(settingsState({ theme: "auto" }, { theme: "auto" }));
    const want = matchMedia("(prefers-color-scheme: light)").matches ? "light" : "slate";
    eq(document.documentElement.dataset.theme, want, "auto");
    // A warn pill's tint is mixed from the theme's colour (color-mix works here).
    const pill = el("span", { class: "pill pill-warn" }, "x");
    document.body.append(pill);
    const bgc = getComputedStyle(pill).backgroundColor;
    pill.remove();
    ok(bgc !== "rgba(0, 0, 0, 0)" && bgc !== "transparent", "tinted: " + bgc);
    draw(settingsState({}, { theme: "slate" }));
  },

  // #34: high contrast passes WCAG AAA on the page as drawn.
  async high_contrast_text_passes_aaa_as_drawn() {
    // Drawn still: a transition's first frame isn't what's seen.
    draw(settingsState({ theme: "high-contrast" }, { theme: "high-contrast", animate: false }));
    const c = $("content");
    const nodes = [...c.querySelectorAll("h1, h3, strong, .muted, .small, .btn, .area-sub")].filter(shown);
    ok(nodes.length > 10, "text to check: " + nodes.length);
    const ground = (n) => {
      for (let x = n; x; x = x.parentElement) {
        const bg = getComputedStyle(x).backgroundColor;
        if (bg && bg !== "rgba(0, 0, 0, 0)" && bg !== "transparent") return rgbList(bg);
      }
      return [0, 0, 0];
    };
    // As drawn: opacity on the node or above it blends text and ground
    // into the page's black.
    const seen = (n) => {
      let a = 1;
      for (let x = n; x; x = x.parentElement) a *= parseFloat(getComputedStyle(x).opacity);
      const mix = (c) => c.map((v) => v * a);
      return ratio(mix(rgbList(getComputedStyle(n).color)), mix(ground(n)));
    };
    for (const n of nodes) {
      const r = seen(n);
      ok(r >= 7, `"${n.textContent.slice(0, 30)}" is ${r.toFixed(2)}:1`);
    }
    // What's dimmed elsewhere: a disabled Send, a retired note, a stale
    // search row.
    const send = $("send");
    const was = send.disabled;
    send.disabled = true;
    ok(seen(send) >= 7, `disabled Send is ${seen(send).toFixed(2)}:1`);
    send.disabled = was;
    const off = el("div", { class: "card card-off" }, el("span", { class: "muted small" }, "retired"), el("span", { class: "bad" }, "x"));
    const stale = el("div", { class: "search-results stale" }, el("button", { class: "search-row" }, el("span", { class: "muted" }, "row")));
    c.append(off, stale);
    for (const n of [off.firstChild, stale.querySelector(".muted")]) ok(seen(n) >= 7, `"${n.textContent}" is ${seen(n).toFixed(2)}:1`);
    off.remove();
    stale.remove();
    // The close button's hover is the set's own red and ink.
    const hover = [...document.styleSheets].flatMap((s) => [...s.cssRules]).find((r) => r.selectorText && r.selectorText.includes("high-contrast") && r.selectorText.includes(".winbtn-close:hover"));
    ok(hover, "a high-contrast hover for close");
    const used = (prop) => {
      const m = hover.cssText.match(new RegExp("(?:^|[;{\\s])" + prop + ":\\s*var\\((--[\\w-]+)\\)"));
      ok(m, prop + " from the set: " + hover.cssText);
      const hex = getComputedStyle(document.documentElement).getPropertyValue(m[1]).trim();
      return [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    };
    ok(ratio(used("color"), used("background")) >= 7, "close on hover");
    draw(settingsState({}, { theme: "slate" }));
  },

  // The light set's disabled Send keeps AA.
  async light_disabled_send_passes_aa() {
    draw(settingsState({ theme: "light" }, { theme: "light", animate: false }));
    const send = $("send");
    const was = send.disabled;
    send.disabled = true;
    const r = ratio(rgbList(getComputedStyle(send).color), rgbList(getComputedStyle(send).backgroundColor));
    eq(getComputedStyle(send).opacity, "1", "not faded");
    ok(r >= 4.5, `disabled Send is ${r.toFixed(2)}:1`);
    send.disabled = was;
    draw(settingsState({}, { theme: "slate" }));
  },

  // #34: Omarchy's or a custom theme's colors arrive as variables.
  async a_palette_paints_the_page_and_goes_again() {
    const palette = { background: "#1a1b26", foreground: "#a9b1d6", accent: "#7aa2f7", red: "#f7768e" };
    draw(settingsState({}, { theme: "palette", palette }));
    eq(document.documentElement.dataset.theme, "palette", "data-theme");
    eq(rootVar("--bg"), "#1a1b26", "--bg");
    eq(rootVar("--sky"), "#7aa2f7", "--sky");
    draw(settingsState({}, { theme: "ink" }));
    eq(rootVar("--bg"), "#151412", "the palette's inline values are gone");
    draw(settingsState({}, { theme: "slate" }));
  },

  // #34: animate off takes away transitions and the approval pulse.
  async animate_off_stops_transitions_and_the_pulse() {
    const s = chatState({ approval: approval(41), ui: { theme: "slate", palette: null, animate: true } });
    draw(s);
    const card = $("content").querySelector(".approval");
    ok(card, "the card");
    const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
    eq(getComputedStyle(card, "::after").animationName, reduced ? "none" : "approval-pulse", "pulse on");
    const btn = document.querySelector(".nav-item");
    if (!reduced) ok(parseFloat(getComputedStyle(btn).transitionDuration) > 0, "transitions on");
    draw(chatState({ approval: approval(41), ui: { theme: "slate", palette: null, animate: false } }));
    eq(document.documentElement.dataset.animate, "off", "data-animate");
    eq(getComputedStyle($("content").querySelector(".approval"), "::after").animationName, "none", "pulse off");
    eq(parseFloat(getComputedStyle(btn).transitionDuration), 0, "transitions off");
    ok(!motionOK(), "smooth scrolling off too");
    draw(chatState({ ui: { theme: "slate", palette: null, animate: true } }));
  },

  // #34: the Appearance section: the shared list, animate, and the
  // terminal's mouse setting.
  async appearance_picks_a_theme_and_flips_the_toggles() {
    __calls.length = 0;
    draw(settingsState());
    const c = $("content");
    ok(c.querySelector("#sec-appearance"), "the section");
    const choices = [...c.querySelectorAll(".theme-choice")];
    eq(choices.map((b) => b.dataset.themeId), ["auto", "slate", "ink", "brass", "light", "high-contrast", "omarchy"], "the shared list");
    eq(choices.filter((b) => b.getAttribute("aria-checked") === "true").map((b) => b.dataset.themeId), ["slate"], "the one in use");
    // Each swatch shows its own theme.
    eq(getComputedStyle(choices[4].querySelector(".theme-swatch")).backgroundColor, "rgb(248, 250, 252)", "light's swatch");
    ok(!c.querySelector(".area-note.err"), "no fallback note");
    choices[2].click();
    eq(__calls.filter((x) => x.cmd === "act").map((x) => x.args.action), [{ do: "theme", name: "ink" }], "theme sent");
    choices[1].click();
    eq(__calls.filter((x) => x.cmd === "act").length, 1, "the one in use sends nothing");
    const [anim, mouse] = [...c.querySelectorAll('#sec-appearance ~ .stack input[role="switch"]')];
    anim.click();
    mouse.click();
    eq(__calls.filter((x) => x.cmd === "act").slice(1).map((x) => x.args.action), [{ do: "animate", on: false }, { do: "mouse", on: false }], "toggles sent");
    ok(c.textContent.includes("applies to the terminal app"), "mouse says whose it is");
  },

  // #34 review: a saved name that fell back shows Auto checked, and
  // clicking Auto saves it, so the bad name and the note go (the TUI's
  // Enter on Auto does the same).
  async a_fallen_back_theme_is_fixed_by_picking_auto() {
    __calls.length = 0;
    draw(settingsState({ theme: "auto", fallback: 'theme "neon" isn\'t one Reeve knows, so it shows as auto' }));
    const c = $("content");
    ok(c.textContent.includes('"neon"'), "the fallback is said");
    const auto = c.querySelector('.theme-choice[data-theme-id="auto"]');
    eq(auto.getAttribute("aria-checked"), "true", "Auto is checked");
    auto.click();
    eq(__calls.filter((x) => x.cmd === "act").map((x) => x.args.action), [{ do: "theme", name: "auto" }], "auto sent");
    draw(settingsState());
  },
});

function hexToRgb(h) { const n = parseInt(h.slice(1), 16); return `rgb(${n >> 16}, ${(n >> 8) & 255}, ${n & 255})`; }

window.addEventListener("load", async () => {
  await sleep(100);
  for (const [name, t] of Object.entries(tests)) {
    try { await t(); results.push([name, "ok"]); }
    catch (e) { results.push([name, "FAIL " + String(e.message).replace(/\s+/g, " ")]); }
  }
  const fails = results.filter((r) => r[1] !== "ok").length;
  // Failures first: a long title is cut, and they mustn't be.
  results.sort((a, b) => (a[1] === "ok") - (b[1] === "ok"));
  document.title = "DONE " + fails + " " + results.map((r) => r[0] + " -> " + r[1].slice(0, 200)).join(" || ");
});
