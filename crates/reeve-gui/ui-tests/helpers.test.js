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

test("loading the page asks nothing of the controller", () => {
  const { calls } = page();
  assert.deepEqual(calls, [], "commands wait for the page to load (DOMContentLoaded)");
});
