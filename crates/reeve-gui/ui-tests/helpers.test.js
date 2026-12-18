// The window page's pure helpers, in Node with no packages and no browser:
//
//   node --test crates/reeve-gui/ui-tests/helpers.test.js
//
// ui/app.js and ui/areas.js load as the page loads them (classic scripts
// sharing one global scope) into a vm context with a few stand-ins: Tauri's
// bridge recording calls, and a tiny document whose elements keep a tag,
// attributes and children, enough for `el` and what's built with it. What
// needs layout, events or real WebKit is tests.js's (run.sh).
"use strict";
const { test } = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const UI = path.join(__dirname, "..", "ui");

class Node {
  constructor(type) { this.nodeType = type; this.childNodes = []; this.parentNode = null; }
  append(...kids) {
    for (const k of kids) {
      const n = typeof k === "string" ? new Text(k) : k;
      n.parentNode = this;
      this.childNodes.push(n);
    }
  }
  get textContent() { return this.childNodes.map((c) => c.textContent).join(""); }
  set textContent(t) { this.childNodes = []; if (t !== "") this.append(String(t)); }
  addEventListener() {}
  removeEventListener() {}
}
Node.ELEMENT_NODE = 1;
Node.TEXT_NODE = 3;
class Text extends Node {
  constructor(data) { super(Node.TEXT_NODE); this.data = data; this.nodeName = "#text"; }
  get textContent() { return this.data; }
}
class Element extends Node {
  constructor(tag) { super(Node.ELEMENT_NODE); this.tagName = tag.toUpperCase(); this.nodeName = this.tagName; this.attrs = {}; this.className = ""; }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return k in this.attrs ? this.attrs[k] : null; }
  hasAttribute(k) { return k in this.attrs; }
  get children() { return this.childNodes.filter((c) => c.nodeType === Node.ELEMENT_NODE); }
}

/** A fresh page: app.js then areas.js, as index.html loads them. */
function page() {
  const calls = [];
  const document = {
    createElement: (t) => new Element(t),
    createElementNS: (_ns, t) => new Element(t),
    createTextNode: (t) => new Text(t),
    getElementById: () => null,
    addEventListener() {},
    removeEventListener() {},
  };
  const window = {
    __TAURI__: {
      core: { invoke: (cmd, args) => { calls.push({ cmd, args }); return Promise.resolve(); } },
      event: { listen: () => Promise.resolve(() => {}) },
      window: { getCurrentWindow: () => ({}) },
    },
    devicePixelRatio: 1,
    innerWidth: 1440,
    innerHeight: 900,
  };
  const ctx = vm.createContext({ window, document, Node, console, setTimeout, clearTimeout });
  for (const f of ["app.js", "areas.js"]) {
    vm.runInContext(fs.readFileSync(path.join(UI, f), "utf8"), ctx, { filename: path.join(UI, f) });
  }
  const get = (expr) => vm.runInContext(expr, ctx);
  return { get, calls };
}

test("money, sizes, shares and uptime read as the TUI writes them", () => {
  const { get } = page();
  const usd = get("usd"), gib = get("gib"), pct = get("pct"), uptime = get("uptime");
  assert.equal(usd(0), "$0.00");
  assert.equal(usd(9.996), "$10.00");
  assert.equal(usd(12.4), "$12");
  assert.equal(gib(1073741824 * 1.5), "1.5 GiB");
  assert.equal(pct(0.274), "27%");
  assert.equal(uptime(59), "0m");
  assert.equal(uptime(3 * 3600 + 7 * 60), "3h 7m");
  assert.equal(uptime(5 * 86400 + 14 * 3600 + 59), "5d 14h");
});

test("the resize band is Tauri's 5 px times the whole display scale", () => {
  const band = page().get("resizeBand");
  assert.equal(band(1), 5);
  assert.equal(band(2), 10);
  assert.equal(band(1.5), 10, "rounds");
  assert.equal(band(1.25), 5);
  assert.equal(band(0.5), 5, "never below 1");
  assert.equal(band(undefined), 5);
  assert.equal(band("nonsense"), 5);
});

test("a refused send says the controller's words", () => {
  const refusal = page().get("refusal");
  assert.equal(refusal({ message: "Reeve is busy.", busy: true }), "Reeve is busy.");
  assert.equal(refusal("plain"), "plain");
  assert.equal(refusal(null), "null");
});

test("crumbs name areas by the sidebar's labels, and Settings", () => {
  const label = page().get("label");
  const s = { nav: [{ id: "needs", label: "Needs you" }] };
  assert.equal(label(s, "needs"), "Needs you");
  assert.equal(label(s, "settings"), "Settings");
  assert.equal(label(s, "elsewhere"), "elsewhere");
});

// The Markdown table fixtures reeve-app's parser passes too
// (crates/reeve-app/tests/md_tables.rs): the two parsers can't drift.
const TABLES = JSON.parse(fs.readFileSync(path.join(__dirname, "..", "..", "reeve-app", "tests", "fixtures", "md_tables.json"), "utf8"));
const plain = (x) => JSON.parse(JSON.stringify(x));

test("markdown table rows split as the shared fixtures say", () => {
  const cells = page().get("tableCells");
  assert.ok(TABLES.cells.length >= 10);
  for (const c of TABLES.cells) assert.deepEqual(plain(cells(c.line)), c.cells, c.line);
});

test("markdown tables parse as the shared fixtures say", () => {
  const parse = page().get("parseTable");
  for (const c of TABLES.tables) {
    const got = parse(c.markdown.split("\n"), 0);
    if (c.table === null) { assert.equal(got, null, c.name); continue; }
    assert.ok(got, c.name + ": no table");
    const { head, align, rows, numeric, next } = plain(got);
    assert.deepEqual({ head, align, rows, numeric }, c.table, c.name);
    assert.equal(next, c.next, c.name);
  }
});

test("markdown tables: short delimiters, alignment, numbers to the right", () => {
  const { get } = page();
  const rule = get("tableRule");
  assert.deepEqual(plain(rule("|-|:-:|-:|")), [null, "center", "right"]);
  assert.equal(rule("| a | b |"), null);
  const tds = (row) => row.children.map((c) => [c.textContent, c.className]);
  let md = get("markdown")("| disk | used |\n|--|--|\n| / | 23% |\n| /home | 1.8 TB |");
  let table = md.children[0];
  assert.equal(table.className, "md-table");
  let [thead, tbody] = table.children[0].children;
  assert.deepEqual(tds(thead.children[0]), [["disk", ""], ["used", "num"]]);
  assert.deepEqual(tbody.children.map(tds), [[["/", ""], ["23%", "num"]], [["/home", ""], ["1.8 TB", "num"]]]);
  // The delimiter's colons win over the guess; a code span keeps its pipe.
  md = get("markdown")("| n | cmd | mid |\n|:-|-:|:-:|\n| 12 | `a | b` | x |\nafter");
  [thead, tbody] = md.children[0].children[0].children;
  assert.deepEqual(tds(tbody.children[0]), [["12", ""], ["a | b", "num"], ["x", "mid"]]);
  assert.equal(md.children[1].textContent, "after");
});

test("markdown: headings, lists, code, and inline marks, all as text", () => {
  const md = page().get("markdown")("# Disk\nsome **bold** and `code` and *it*\n\n- one\n- two\n1. first\n```\n<b>raw</b>\n```");
  const tags = md.children.map((c) => c.tagName);
  assert.deepEqual(tags, ["H4", "P", "UL", "OL", "PRE"]);
  const p = md.children[1];
  assert.deepEqual(p.children.map((c) => [c.tagName, c.textContent]), [["STRONG", "bold"], ["CODE", "code"], ["EM", "it"]]);
  assert.equal(md.children[2].children.length, 2);
  assert.equal(md.children[4].textContent, "<b>raw</b>", "code is text, never HTML");
});

test("notes from the controller say where the window's buttons are", () => {
  const noteLine = page().get("noteLine");
  assert.equal(noteLine(null), null);
  const n = noteLine({ text: "restarted cups · u undoes it", ok: true });
  assert.equal(n.textContent, "restarted cups · undo it from Activity");
  assert.equal(n.className, "area-note ok");
  assert.equal(noteLine({ text: "reeved isn't running (/observer)", ok: false }).textContent, "reeved isn't running (Start reeved)");
});

const receipt = (seq, o) => Object.assign({ seq, tool: "svc_control", target: "cups", summary: "restart", tier: "T1", status: "ok", undoable: true, undoes: null }, o);

test("the Activity filters and typed filter", () => {
  const shown = page().get("receiptShown");
  const st = (filter, q) => ({ filter, q: q || "" });
  const read = receipt(1, { tier: "T0", undoable: false, tool: "logs_query" });
  const failed = receipt(2, { status: "error", undoable: false });
  const change = receipt(3);
  const pick = (f, q) => [read, failed, change].filter((r) => shown(st(f, q), r)).map((r) => r.seq);
  assert.deepEqual(pick("all"), [1, 2, 3]);
  assert.deepEqual(pick("undoable"), [3]);
  assert.deepEqual(pick("changes"), [2, 3]);
  assert.deepEqual(pick("failed"), [2]);
  assert.deepEqual(pick("all", "LOGS"), [1], "case-insensitive");
  assert.deepEqual(pick("all", "3 svc"), [3], "matches the number too");
});

test("the Activity pick moves off a hidden receipt, never onto its undo", () => {
  const { get } = page();
  const settle = get("settleActivity"), ui = get("ui");
  ui.activity.sel = 5;
  settle([receipt(6, { undoes: 5 }), receipt(4)]);
  assert.equal(ui.activity.sel, 4);
  settle([receipt(4), receipt(2)]);
  assert.equal(ui.activity.sel, 4, "still shown: stays");
  ui.activity.sel = 9;
  settle([]);
  assert.equal(ui.activity.sel, 9, "nothing shown: stays put");
  ui.activity.sel = null;
  settle([receipt(7)]);
  assert.equal(ui.activity.sel, 7);
});

test("what a message is about follows the open area's pick", () => {
  const { get } = page();
  const ctx = get("currentContext"), ui = get("ui");
  assert.equal(ctx(null), null);
  assert.equal(ctx({ area: null }), null);
  ui.activity.sel = 3;
  ui.activity.filter = "all";
  ui.activity.q = "";
  assert.equal(ctx({ area: { kind: "activity", receipts: [receipt(3)] } }), "receipt #3 (svc_control cups)");
  ui.activity.filter = "failed";
  assert.equal(ctx({ area: { kind: "activity", receipts: [receipt(3)] } }), null, "a hidden pick is nobody's context");
  ui.findings.sel = "f1";
  assert.equal(ctx({ area: { kind: "findings", items: [{ id: "f1", title: "disk filling" }] } }), 'the finding "disk filling"');
  assert.equal(ctx({ area: { kind: "system", changed: true, days: 7 } }), "what changed on this machine in the last 7 day(s)");
  assert.equal(ctx({ area: { kind: "system", changed: false } }), "this machine's health");
  assert.equal(ctx({ area: { kind: "spend", range: "week" } }), "spending this week");
  assert.equal(ctx({ area: { kind: "memory" } }), null);
});

test("the health chart's middle mark", () => {
  const mid = page().get("midAgo");
  assert.equal(mid(1), "12 h ago");
  assert.equal(mid(7), "3½ days ago");
  assert.equal(mid(30), "15 days ago");
});

test("remembered filters and pane widths come back; nonsense is skipped", () => {
  const { get } = page();
  const apply = get("applyRemembered"), ui = get("ui"), panes = get("paneWidths");
  apply({ filters: { activity: "failed", findings: "resolved" }, panes: { activity: 480, findings: 333 } });
  assert.equal(ui.activity.filter, "failed");
  assert.equal(ui.findings.filter, "resolved");
  assert.equal(panes.activity, 480);
  assert.equal(panes.findings, 333);
  // Names another page's filter, a page with no filter, widths out of
  // bounds or not numbers: all left as they were.
  apply({ filters: { activity: "live", memory: "all", findings: "" }, panes: { activity: 5, findings: "wide", chat: 500 } });
  assert.equal(ui.activity.filter, "failed");
  assert.equal(ui.findings.filter, "resolved");
  assert.equal(panes.activity, 480);
  assert.equal(panes.findings, 333);
  assert.equal(panes.chat, undefined);
  for (const nothing of [null, undefined, "x", {}]) apply(nothing);
  assert.equal(ui.activity.filter, "failed");
});

test("nothing remembered: each page opens on its own default", () => {
  const { get } = page();
  get("applyRemembered")({ filters: {}, panes: {} });
  assert.equal(get("ui").activity.filter, "all");
  assert.equal(get("ui").findings.filter, "live");
});

test("a filter picked is remembered through the controller; so is a pane after a drag", async () => {
  const { get, calls } = page();
  get("pickFilter")("findings", "dismissed");
  get("rememberPane")("activity", 431.6);
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(get("ui").findings.filter, "dismissed");
  assert.deepEqual(plain(calls), [
    { cmd: "act", args: { action: { do: "remember_filter", screen: "findings", filter: "dismissed" } } },
    { cmd: "act", args: { action: { do: "remember_pane", page: "activity", width: 432 } } },
  ]);
});

test("the page's filters are the ones the controller remembers", () => {
  // reeve-app's RECEIPT_FILTERS and FINDING_FILTERS (overlay.rs).
  const src = fs.readFileSync(path.join(__dirname, "..", "..", "reeve-app", "src", "overlay.rs"), "utf8");
  const names = (c) => JSON.parse("[" + src.match(new RegExp(`pub const ${c}: &\\[&str\\] = &\\[([^\\]]*)\\]`))[1] + "]");
  const { get } = page();
  const mine = (c) => plain(get(c).map(([v]) => v).sort());
  assert.deepEqual(mine("ACTIVITY_FILTERS"), names("RECEIPT_FILTERS").sort());
  assert.deepEqual(mine("FINDING_FILTERS"), names("FINDING_FILTERS").sort());
});

test("loading the page asks nothing of the controller", () => {
  const { calls } = page();
  assert.deepEqual(calls, [], "commands wait for the page to load (DOMContentLoaded)");
});

// Find every element under `n` (itself too) whose class list has `cls`.
const byClass = (n, cls) => [
  ...(n.className && n.className.split(" ").includes(cls) ? [n] : []),
  ...(n.children || []).flatMap((c) => byClass(c, cls)),
];
const byTag = (n, tag) => [...(n.tagName === tag ? [n] : []), ...(n.children || []).flatMap((c) => byTag(c, tag))];
const SAFE = { kind: "automatic", safe: true, text: "rolled back automatically if a check fails" };

test("the verified change: goal, checks and the rollback line, as the TUI says them", () => {
  const block = page().get("verifiedBlock");
  const v = { label: "Verified change", checks_label: "checks", goal: "get htop working", checks: ["htop --version exits 0"] };
  const b = block(v, SAFE);
  assert.equal(byClass(b, "verified-goal")[0].textContent, "get htop working");
  assert.equal(byClass(b, "verified-head")[0].textContent, "Verified changeget htop working");
  assert.equal(byTag(byClass(b, "verified-mark")[0], "SVG").length, 1, "the ✓ is drawn");
  assert.deepEqual(byTag(b, "LI").map((l) => l.textContent), ["htop --version exits 0"]);
  assert.equal(byTag(b, "DETAILS").length, 0, "three or fewer: not folded");
  const line = byClass(b, "approval-rollback")[0];
  assert.equal(line.textContent, "rolled back automatically if a check fails");
  assert.equal(byTag(byClass(line, "rollback-mark")[0], "SVG").length, 1, "the ↶ is drawn");
  assert.ok(line.className.includes("rollback-safe"));
  // A step on its own: only the line, as a warning when it can't be undone.
  const alone = block(null, { kind: "cant_undo", safe: false, text: "Reeve can't undo this; the receipt records what ran" });
  assert.equal(alone.textContent, "!Reeve can't undo this; the receipt records what ran");
  assert.ok(alone.className.includes("rollback-warn"));
});

test("past three checks they fold, and the goal and rollback line stay out", () => {
  const block = page().get("verifiedBlock");
  const checks = ["a is active", "b is active", "c answers", "d exits 0", "e is mounted"];
  const b = block({ label: "Verified change", checks_label: "checks", goal: "g", checks }, SAFE);
  const fold = byTag(b, "DETAILS");
  assert.equal(fold.length, 1);
  assert.equal(byTag(fold[0], "SUMMARY")[0].textContent, "checks (5)");
  assert.deepEqual(byTag(fold[0], "LI").map((l) => l.textContent), checks);
  assert.equal(byTag(fold[0], "DETAILS")[0].getAttribute("open"), null, "closed");
  assert.equal(byClass(fold[0], "verified-goal").length, 0, "the goal isn't folded");
  assert.equal(byClass(fold[0], "approval-rollback").length, 0, "nor the rollback line");
  assert.equal(byClass(b, "approval-rollback").length, 1);
});

test("an AUR card's PKGBUILD is a code block; the warning is words", () => {
  const blocks = page().get("detailBlocks");
  const d = blocks([
    { code: false, text: "AUR: built here from PKGBUILDs anyone can submit." },
    { code: false, text: "── PKGBUILD: yay ──" },
    { code: true, text: "pkgname=yay\npkgver=12" },
  ]);
  assert.deepEqual(d.children.map((c) => [c.tagName, c.className]), [["DIV", "approval-detail"], ["DIV", "approval-detail"], ["PRE", "approval-code"]]);
  assert.equal(d.children[2].textContent, "pkgname=yay\npkgver=12", "code is text, never HTML");
});

test("a receipt shows its change, snapper range, and folded hashes and args", () => {
  const detail = page().get("receiptDetail");
  const r = receipt(7, { at: "10:00", approved_by: "user", why: null, undone: false, session: "s1", snapshot: "snapper root #12..#13", snapshot_failed: null, txn: "tx-9", risk: "changes installed packages · as root", prev: "0123456789abcdef", hash: "fedcba9876543210", args: '{"packages":["htop"]}' });
  const d = detail(r);
  const t = d.textContent;
  for (const want of ["Change", "tx-9", "snapper root #12..#13", "Risk", "changes installed packages · as root"]) assert.ok(t.includes(want), want);
  const fold = byClass(d, "receipt-chain")[0];
  assert.equal(fold.tagName, "DETAILS");
  assert.equal(fold.getAttribute("open"), null, "folded");
  assert.equal(byTag(fold, "SUMMARY")[0].textContent, "Hashes and arguments");
  assert.ok(fold.textContent.includes("prev 0123456789abcdef"));
  assert.ok(fold.textContent.includes("this fedcba9876543210"));
  assert.equal(byClass(fold, "receipt-args")[0].textContent, '{"packages":["htop"]}');
  // A failed snapshot says so in the TUI's words; none says none.
  const failed = detail(Object.assign({}, r, { snapshot: null, snapshot_failed: "snapshot failed: snapper gave no reason", txn: null, risk: null }));
  assert.ok(failed.textContent.includes("snapshot failed: snapper gave no reason"));
  assert.ok(!failed.textContent.includes("Change"), "no change row without one");
  assert.ok(detail(Object.assign({}, r, { snapshot: null })).textContent.includes("Snapshotnone"));
});

test("a receipt's hashes fold stays as left across rebuilds, for that receipt only", () => {
  const { get } = page();
  const detail = get("receiptDetail"), ui = get("ui");
  const r = receipt(7, { at: "10:00", approved_by: "user", why: null, undone: false, session: "s1", snapshot: null, snapshot_failed: null, txn: null, risk: null, prev: "a", hash: "b", args: "{}" });
  const fold = (x) => byClass(detail(x), "receipt-chain")[0];
  const first = fold(r);
  assert.equal(first.getAttribute("open"), null, "starts folded");
  // Opening it is remembered: the rebuilt page draws it open.
  first._on.toggle({ target: { open: true } });
  assert.equal(ui.activity.chain, 7);
  const again = fold(r);
  assert.notEqual(again.getAttribute("open"), null, "open after a rebuild");
  // Another receipt starts folded, and closing a fold that isn't the
  // remembered one leaves the memory alone.
  const other = fold(receipt(8, Object.assign({}, r, { seq: 8 })));
  assert.equal(other.getAttribute("open"), null, "another receipt starts folded");
  other._on.toggle({ target: { open: false } });
  assert.equal(ui.activity.chain, 7);
  // Closing it is remembered too.
  again._on.toggle({ target: { open: false } });
  assert.equal(ui.activity.chain, null);
  assert.equal(fold(r).getAttribute("open"), null, "folded again after a rebuild");
});

test("a finding with no draft says why; one with a draft shows the draft", () => {
  const detail = page().get("findingDetail");
  const f = { id: "f1", severity: "warning", title: "t", detail: "", evidence: [], first_seen: "", last_seen: "", count: 1, status: "open", live: true, plan: null, draft_note: "no draft: today's drafting budget is spent" };
  const d = detail(f);
  assert.equal(byClass(d, "draft-note")[0].textContent, "no draft: today's drafting budget is spent");
  const drafted = detail(Object.assign({}, f, { plan: "restart it", draft_note: null }));
  assert.equal(byClass(drafted, "draft-note").length, 0);
  assert.ok(drafted.textContent.includes("The drafted fix"));
});

test("the approval card's keys: from the controller's table, never from a field", () => {
  const { get } = page();
  const cardKey = get("cardKey"), hints = get("cardKeyHints");
  const keys = [{ key: "y", decision: "approve", label: "approve" }, { key: "a", decision: "allow_change", label: "yes to the rest of this change" }, { key: "n", decision: "deny", label: "deny" }, { key: "Escape", decision: "deny", label: "deny" }];
  const card = { keys };
  const at = (tag) => ({ closest: (sel) => (sel.split(", ").includes(tag) ? {} : null) });
  const ev = (key, o) => Object.assign({ key, target: at("div") }, o || {});
  assert.equal(cardKey(card, ev("y")), "approve");
  assert.equal(cardKey(card, ev("a")), "allow_change");
  assert.equal(cardKey(card, ev("Escape")), "deny");
  assert.equal(cardKey(card, ev("s")), null, "not offered");
  assert.equal(cardKey(card, ev("y", { ctrlKey: true })), null, "a modifier is another shortcut");
  assert.equal(cardKey(card, ev("y", { target: at("input") })), null, "typed into a field");
  assert.equal(cardKey({ keys: [{ key: "Escape", decision: "deny", label: "deny" }] }, ev("y")), null, "the floor takes no single key");
  assert.deepEqual(JSON.parse(JSON.stringify(hints(keys))), [
    { label: "approve", keys: ["y"] }, { label: "yes to the rest of this change", keys: ["a"] }, { label: "deny", keys: ["n", "Esc"] }]);
});

test("a chart's scale: a percentage unless told, with its caption", () => {
  const chartCard = page().get("chartCard");
  const ys = (card) => card.children[1].children[0].children.map((s) => s.textContent);
  const pctCard = chartCard("CPU", [1, 2, null], 7);
  assert.equal(pctCard.children[0].children[0].textContent, "CPU %");
  assert.deepEqual(ys(pctCard), ["100%", "50%", "0%"]);
  const net = chartCard("Network in", [1000, null, 3000], 1, { max: 3000, labels: ["3K/s", "2K/s", "0"], unit: "", caption: "peak 3K/s" });
  assert.equal(net.children[0].children[0].textContent, "Network in");
  assert.equal(net.children[0].children[1].textContent, "peak 3K/s");
  assert.deepEqual(ys(net), ["3K/s", "2K/s", "0"]);
});

test("the disk forecast: the TUI's grows/day and full in, soon in warning", () => {
  const f = page().get("diskForecast");
  assert.equal(f([]), null);
  const card = f([{ mount: "/home", used: 0.8, grows: "+1.0G", full_in: "20 days", soon: true }]);
  const row = card.children[1].children[1].children[0];
  assert.deepEqual(row.children.map((c) => c.textContent), ["/home", "80%", "+1.0G", "20 days"]);
  assert.match(row.children[3].className, /warn/);
});

test("the pager's rows and buttons: diff rows signed, output rows bare, the hit marked", () => {
  const { get, calls } = page();
  const row = get("diffRow"), view = get("diffView"), button = get("pagerButton");
  const add = row({ at: 4, kind: "add", line: 5, text: "new" }, false);
  assert.equal(add.className, "diff-row diff-add");
  assert.equal(add.textContent, "5+new");
  const out = row({ at: 0, kind: "text", line: null, text: "exit 0" }, true);
  assert.equal(out.className, "diff-row diff-out pager-hit", "output rows aren't the text column's class");
  assert.equal(out.textContent, "exit 0");
  const gap = row({ at: 9, kind: "gap", line: null, text: "" });
  assert.equal(gap.textContent, "⋯");
  // A cut diff says how much it shows.
  const d = { added: 2000, removed: 0, truncated: true, total: 2000, lines: [{ kind: "Add", line: 1, text: "a" }] };
  assert.equal(view(d, "1 of 2,000 rows").children[0].textContent, "+2000 −0  · 1 of 2,000 rows");
  assert.equal(view(d).children[0].textContent, "+2000 −0  (more not shown)");
  // The button opens the pager on what it names, and answers nothing.
  const b = button("See all 2,000 rows", { approval: 7 });
  assert.equal(b.textContent, "See all 2,000 rows");
  b._on.click({ stopPropagation() {} });
  assert.deepEqual(JSON.parse(JSON.stringify(calls)), [{ cmd: "act", args: { action: { do: "pager_open", approval: 7 } } }]);
});

test("the keys sheet: a section per table section, opened at the area's", () => {
  const { get } = page();
  const at = get("keysAt"), sheet = get("keysSheet");
  const table = [
    { id: "everywhere", title: "Everywhere", at: ["board"], rows: [{ keys: [["F1–F8"]], about: "open an area" }] },
    { id: "message", title: "The message box", at: ["chat"], rows: [{ keys: [["Shift", "Enter"], ["Alt", "Enter"]], about: "a new line" }] },
    { id: "commands", title: "Commands", at: [], rows: [{ keys: [["/help"]], about: "keys and commands" }] },
  ];
  assert.equal(at(table, "chat"), 1);
  assert.equal(at(table, "board"), 0);
  assert.equal(at(table, "findings"), 0, "an area with no section: the top");
  assert.equal(at(null, "chat"), 0);
  const secs = sheet(table, "chat");
  assert.equal(secs.length, 3);
  assert.deepEqual(secs.map((s) => s.className), ["keys-section", "keys-section here", "keys-section"]);
  assert.deepEqual(secs.map((s) => s.getAttribute("data-section")), ["everywhere", "message", "commands"]);
  const [h3, dl] = secs[1].children;
  assert.equal(h3.textContent, "The message box");
  const [dt, dd] = dl.children;
  assert.equal(dt.textContent, "Shift Enter or Alt Enter", "keycaps, alternatives with 'or' between");
  assert.deepEqual(dt.children.map((c) => c.className), ["alt", "or", "alt"], "each alternative kept whole");
  assert.equal(dt.children[0].children.filter((c) => c.tagName === "KBD").length, 2);
  assert.equal(dd.textContent, "a new line");
  assert.equal(sheet(null, "chat").length, 0);
});

test("the keys sheet's table (keys.js) is reeve-app's, with every area's id", () => {
  const src = fs.readFileSync(path.join(__dirname, "keys.js"), "utf8");
  const KEYS = vm.runInNewContext(src + "; KEYS");
  assert.equal(KEYS[0].id, "everywhere");
  assert.equal(KEYS[KEYS.length - 1].id, "commands");
  for (const s of KEYS) for (const r of s.rows) assert.ok(r.keys.length && r.keys.every((a) => a.length), `${s.id}: ${r.about}`);
});

// ── appearance ────────────────────────────────────────────────────────────

const CSS = fs.readFileSync(path.join(UI, "style.css"), "utf8");
// The shared theme list, read from reeve-app (ui::THEMES), so the page
// can't fall behind it.
const UI_RS = fs.readFileSync(path.join(__dirname, "..", "..", "reeve-app", "src", "ui.rs"), "utf8");
const SHARED = [...UI_RS.slice(UI_RS.indexOf("pub const THEMES"), UI_RS.indexOf("pub const CUSTOM")).matchAll(/id: "([^"]+)"/g)].map((m) => m[1]);
const BUILTIN = JSON.parse(UI_RS.match(/pub const BUILTIN: &\[&str\] = &(\[[^\]]*\]);/)[1]);
// A theme's variables, from its rule in style.css.
function cssVars(name) {
  const sel = name === "slate" ? ':root, [data-theme="slate"] {' : `[data-theme="${name}"] {`;
  const at = CSS.indexOf(sel);
  assert.ok(at >= 0, `style.css has no variable set for ${name}`);
  const body = CSS.slice(at + sel.length, CSS.indexOf("}", at));
  const vars = {};
  for (const m of body.matchAll(/(--[a-z-]+):\s*([^;]+);/g)) vars[m[1]] = m[2].trim();
  return vars;
}

test("every theme on the shared list has a CSS set, with every variable slate has", () => {
  assert.deepEqual(SHARED, ["auto", "slate", "ink", "brass", "light", "high-contrast", "omarchy"]);
  const want = Object.keys(cssVars("slate")).filter((v) => !["--radius", "--ui", "--mono"].includes(v));
  for (const name of BUILTIN) {
    const vars = cssVars(name);
    for (const v of want) {
      if (name !== "slate" && (v === "--shadow")) continue;
      assert.ok(v in vars, `${name} sets ${v}`);
    }
  }
  // Omarchy and custom themes: themeVars sets the same variables.
  const tv = page().get("themeVars")({ background: "#1a1b26", foreground: "#a9b1d6" });
  for (const v of want) assert.ok(v in tv, `themeVars sets ${v}`);
});

test("high contrast passes WCAG AAA: 7:1 for every text colour on every ground", () => {
  const contrast = page().get("contrast");
  const v = cssVars("high-contrast");
  const grounds = ["--bg", "--panel", "--raised", "--hover", "--inset"];
  const texts = ["--fg", "--muted", "--faint", "--sky", "--good", "--warn", "--bad", "--violet", "--teal", "--code"];
  for (const g of grounds) for (const t of texts) {
    const r = contrast(v[t], v[g]);
    assert.ok(r >= 7, `${t} ${v[t]} on ${g} ${v[g]}: ${r.toFixed(2)}:1`);
  }
  for (const [t, g] of [["--on-accent", "--sky"], ["--on-bad", "--bad"], ["--fg", "--add-bg"], ["--fg", "--del-bg"]]) {
    assert.ok(contrast(v[t], v[g]) >= 7, `${t} on ${g}: ${contrast(v[t], v[g]).toFixed(2)}:1`);
  }
  assert.ok(contrast(v["--border"], v["--bg"]) >= 7, "borders show");
});

test("light passes AA for its text, and every set keeps body text above AAA", () => {
  const contrast = page().get("contrast");
  const l = cssVars("light");
  for (const g of ["--bg", "--panel", "--raised", "--hover", "--inset"]) {
    for (const t of ["--fg", "--muted", "--faint", "--sky", "--good", "--warn", "--bad", "--violet", "--teal", "--code"]) {
      assert.ok(contrast(l[t], l[g]) >= 4.5, `light ${t} on ${g}: ${contrast(l[t], l[g]).toFixed(2)}:1`);
    }
  }
  assert.ok(contrast(l["--on-accent"], l["--sky"]) >= 4.5);
  for (const name of BUILTIN) {
    const v = cssVars(name);
    assert.ok(contrast(v["--fg"], v["--bg"]) >= 7, `${name} body text`);
  }
});

test("auto follows the desktop's scheme; the rest are themselves", () => {
  const eff = page().get("effectiveTheme");
  assert.equal(eff("auto", true), "light");
  assert.equal(eff("auto", false), "slate");
  assert.equal(eff("ink", true), "ink");
  assert.equal(eff("high-contrast", false), "high-contrast");
  assert.equal(eff("", false), "slate");
});

test("an Omarchy palette maps to the page's variables as the TUI maps it", () => {
  const { get } = page();
  const tv = get("themeVars"), contrast = get("contrast");
  const tokyo = { background: "#1a1b26", foreground: "#a9b1d6", accent: "#7aa2f7", selection: "#292e42", muted: "#414868", lighter_background: "#24283b", red: "#f7768e", green: "#9ece6a", yellow: "#e0af68", cyan: "#449dab", bright_cyan: "#0db9d7", magenta: "#ad8ee6" };
  const v = plain(tv(tokyo));
  assert.equal(v["--bg"], "#1a1b26");
  assert.equal(v["--panel"], "#24283b");
  assert.equal(v["--raised"], "#292e42");
  assert.equal(v["--border"], "#414868");
  assert.equal(v["--sky"], "#7aa2f7");
  assert.equal(v["--bad"], "#f7768e");
  assert.equal(v["--code"], "#0db9d7");
  assert.equal(v["color-scheme"], "dark");
  // Text on the accent is whichever of the two ends reads better.
  assert.ok(contrast(v["--on-accent"], v["--sky"]) >= contrast("#a9b1d6", "#7aa2f7"));
  // A light one, with only a few keys: the rest is mixed, and light.
  const latte = plain(tv({ background: "#eff1f5", foreground: "#4c4f69", accent: "#1e66f5" }));
  assert.equal(latte["color-scheme"], "light");
  assert.equal(latte["--good"], "#4c4f69", "no green: the foreground");
  assert.ok(get("luminance")(latte["--panel"]) > 0.6, latte["--panel"]);
  assert.equal(tv({ accent: "#ffffff" }), null, "no background and foreground: nothing");
});
