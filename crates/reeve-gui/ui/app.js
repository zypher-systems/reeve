// Reeve's window. It draws the state the controller sends ("state" events)
// and asks the controller for things through commands; it holds no Reeve
// logic of its own. Everything shown is set as text, never as HTML.
"use strict";

const tauri = window.__TAURI__;
const invoke = tauri.core.invoke;

// ── small DOM helpers ─────────────────────────────────────────────────────

function el(tag, attrs, ...kids) {
  const n = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === null || v === undefined || v === false) continue;
    if (k === "class") n.className = v;
    else if (k.startsWith("on")) on(n, k.slice(2), v);
    else n.setAttribute(k, v === true ? "" : v);
  }
  for (const k of kids.flat()) {
    if (k === null || k === undefined || k === false) continue;
    n.append(k instanceof Node ? k : document.createTextNode(String(k)));
  }
  return n;
}

// A handler set through `el` is kept on the node and called through one
// listener, so `morph` can hand an old node the new page's handler.
function on(n, type, fn) {
  if (!n._on) n._on = {};
  if (!(type in n._on)) n.addEventListener(type, (ev) => { const f = n._on[type]; if (f) f(ev); });
  n._on[type] = fn;
}

// Make the page already shown look like a freshly built one, changing only
// what differs. The node under the mouse stays the same node, so it keeps
// its hover colour and a click that straddles an update still lands. Only
// for pages built entirely with `el`/`svg`: a listener added any other way
// is lost.
function morph(from, to) {
  if (from.nodeType !== to.nodeType || from.nodeName !== to.nodeName || (from.nodeType !== Node.ELEMENT_NODE && from.nodeType !== Node.TEXT_NODE)) {
    from.replaceWith(to);
    return;
  }
  if (from.nodeType === Node.TEXT_NODE) {
    if (from.data !== to.data) from.data = to.data;
    return;
  }
  for (const a of [...from.attributes]) if (!to.hasAttribute(a.name)) from.removeAttribute(a.name);
  for (const a of to.attributes) if (from.getAttribute(a.name) !== a.value) from.setAttribute(a.name, a.value);
  if (from._on) for (const t of Object.keys(from._on)) if (!(to._on && t in to._on)) from._on[t] = null;
  if (to._on) for (const [t, f] of Object.entries(to._on)) on(from, t, f);
  morphKids(from, [...to.childNodes]);
}

function morphKids(parent, kids) {
  const had = [...parent.childNodes];
  kids.forEach((k, i) => (had[i] ? morph(had[i], k) : parent.append(k)));
  for (let i = kids.length; i < had.length; i++) had[i].remove();
}

// Set text only when it changed.
function setText(node, text) {
  if (node.textContent !== text) node.textContent = text;
}

const SVG_NS = "http://www.w3.org/2000/svg";
function svg(tag, attrs, ...kids) {
  const n = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs || {})) n.setAttribute(k, v);
  for (const k of kids) n.append(k);
  return n;
}

const $ = (id) => document.getElementById(id);
// The frameless window's resize band in CSS px: Tauri's 5 times the
// display's integer scale (#70). A fractional or missing ratio rounds, never
// below 1.
const resizeBand = (ratio) => 5 * Math.max(1, Math.round(Number(ratio) || 1));

// Line icons, 24×24, drawn with the text color.
const ICONS = {
  chat: "M4 5h16v11H8l-4 4z",
  board: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
  needs: "M12 3l9 16H3zM12 10v4M12 17v.5",
  health: "M3 12h4l2-5 4 10 2-5h6",
  findings: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l5 5",
  activity: "M6 3h12v18l-3-2-3 2-3-2-3 2zM9 8h6M9 12h6",
  spend: "M12 3v18M16 7H10a3 3 0 0 0 0 6h4a3 3 0 0 1 0 6H8",
  changed: "M4 7h13l-3-3M20 17H7l3 3",
  orders: "M12 7v5l3 2M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z",
  memory: "M7 4h10l2 4v12H5V8zM5 8h14M10 12h4",
};

function icon(id) {
  return svg(
    "svg",
    { viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", "stroke-width": "1.8", "stroke-linecap": "round", "stroke-linejoin": "round", "aria-hidden": "true" },
    svg("path", { d: ICONS[id] || ICONS.board }),
  );
}

// ── formatting ────────────────────────────────────────────────────────────

const usd = (v) => "$" + (v < 10 ? v.toFixed(2) : v.toFixed(0));
const gib = (b) => (b / 1073741824).toFixed(1) + " GiB";
const pct = (x) => Math.round(x * 100) + "%";
function uptime(s) {
  const d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600), m = Math.floor((s % 3600) / 60);
  return d > 0 ? `${d}d ${h}h` : h > 0 ? `${h}h ${m}m` : `${m}m`;
}

// A small, safe Markdown subset for Reeve's replies: paragraphs, headings,
// bullet and numbered lists, fenced code, `code`, **bold** and *italic*.
function inline(text) {
  const out = [];
  const re = /(`[^`]+`|\*\*[^*]+\*\*|\*[^*\s][^*]*\*)/g;
  let last = 0;
  for (const m of text.matchAll(re)) {
    if (m.index > last) out.push(text.slice(last, m.index));
    const t = m[0];
    if (t.startsWith("`")) out.push(el("code", {}, t.slice(1, -1)));
    else if (t.startsWith("**")) out.push(el("strong", {}, t.slice(2, -2)));
    else out.push(el("em", {}, t.slice(1, -1)));
    last = m.index + t.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

// A GitHub-style table: a `|` header row, a delimiter row as wide (`|--|`,
// `|:-|-:|`: one dash is enough, colons align), then `|` rows. Parsed as
// reeve-app's markdown::table parses it for the terminal; one set of
// fixtures (crates/reeve-app/tests/fixtures/md_tables.json) holds both.
// Cells split on pipes that aren't escaped (`\|`) or inside a code span.
function tableCells(line) {
  const ch = [...line.trim()];
  const cells = [];
  let cur = "", first = -1, last = -1;
  const closing = (from, n) => {
    for (let i = from; i < ch.length;) {
      if (ch[i] !== "`") { i++; continue; }
      let run = 0;
      while (ch[i + run] === "`") run++;
      if (run === n) return i;
      i += run;
    }
    return -1;
  };
  for (let i = 0; i < ch.length;) {
    const c = ch[i];
    if (c === "\\" && ch[i + 1] === "|") { cur += "|"; i += 2; continue; }
    if (c === "`") {
      let run = 0;
      while (ch[i + run] === "`") run++;
      const end = closing(i + run, run);
      if (end >= 0) {
        for (let j = i; j < end + run;) {
          if (ch[j] === "\\" && ch[j + 1] === "|" && j + 1 < end) { cur += "|"; j += 2; } else { cur += ch[j]; j++; }
        }
        i = end + run;
      } else {
        cur += ch.slice(i, i + run).join("");
        i += run;
      }
      continue;
    }
    if (c === "|") {
      if (first < 0) first = i;
      last = i;
      cells.push(cur);
      cur = "";
    } else cur += c;
    i++;
  }
  cells.push(cur);
  if (ch.length && last === ch.length - 1 && cells.length > 1) cells.pop();
  if (first === 0 && cells.length > 1) cells.shift();
  return cells.map((x) => x.trim());
}
// A delimiter row's alignments ("left", "right", "center" or null), or
// null when the line isn't one.
function tableRule(line) {
  const l = line.trim();
  if (!l || l.includes("\\") || l.includes("`")) return null;
  const out = [];
  for (const c of tableCells(l)) {
    const left = c.startsWith(":"), right = c.length > 1 && c.endsWith(":");
    const dashes = c.replace(/^:+/, "").replace(/:+$/, "");
    if (!/^-+$/.test(dashes)) return null;
    out.push(left && right ? "center" : left ? "left" : right ? "right" : null);
  }
  return out;
}
const TABLE_NUM = /^[\s$~≈<>+−-]*[0-9.,]+\s*[%A-Za-z/]{0,4}$/;
// The table starting at lines[at]: {head, align, rows, numeric, next}, or
// null. Rows are padded or cut to the header's width.
function parseTable(lines, at) {
  const headLine = lines[at];
  if (headLine === undefined || !headLine.trimStart().startsWith("|") || lines[at + 1] === undefined) return null;
  const head = tableCells(headLine);
  const align = tableRule(lines[at + 1]);
  if (!align || align.length !== head.length) return null;
  const rows = [];
  let i = at + 2;
  for (; i < lines.length && lines[i].trimStart().startsWith("|"); i++) {
    const r = tableCells(lines[i]).slice(0, head.length);
    while (r.length < head.length) r.push("");
    rows.push(r);
  }
  const numeric = head.map((_, c) => rows.length > 0 && rows.every((r) => TABLE_NUM.test(r[c])));
  return { head, align, rows, numeric, next: i };
}
// Cells line up as the delimiter says; where it says nothing, numbers and
// sizes go right.
function mdTable(t) {
  const side = t.head.map((_, c) => t.align[c] || (t.numeric[c] ? "right" : null));
  const cls = { right: "num", center: "mid", left: null };
  const cell = (tag, text, c) => el(tag, { class: side[c] ? cls[side[c]] : null }, inline(text || ""));
  return el("div", { class: "md-table" }, el("table", {},
    el("thead", {}, el("tr", {}, t.head.map((h, c) => cell("th", h, c)))),
    el("tbody", {}, t.rows.map((r) => el("tr", {}, r.map((x, c) => cell("td", x, c)))))));
}

function markdown(src) {
  const root = el("div", { class: "md" });
  const lines = src.replace(/\r/g, "").split("\n");
  let para = [], list = null;
  const flushPara = () => {
    if (para.length) root.append(el("p", {}, inline(para.join(" "))));
    para = [];
  };
  const flushList = () => { if (list) root.append(list); list = null; };
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const table = parseTable(lines, i);
    if (table) {
      flushPara(); flushList();
      root.append(mdTable(table));
      i = table.next - 1;
      continue;
    }
    if (line.startsWith("```")) {
      flushPara(); flushList();
      const code = [];
      for (i++; i < lines.length && !lines[i].startsWith("```"); i++) code.push(lines[i]);
      root.append(el("pre", {}, el("code", {}, code.join("\n"))));
      continue;
    }
    const h = line.match(/^(#{1,4})\s+(.*)$/);
    const ul = line.match(/^\s*[-*•]\s+(.*)$/);
    const ol = line.match(/^\s*\d+[.)]\s+(.*)$/);
    if (h) {
      flushPara(); flushList();
      root.append(el("h4", {}, inline(h[2])));
    } else if (ul || ol) {
      flushPara();
      const tag = ul ? "ul" : "ol";
      if (!list || list.tagName.toLowerCase() !== tag) { flushList(); list = el(tag); }
      list.append(el("li", {}, inline((ul || ol)[1])));
    } else if (!line.trim()) {
      flushPara(); flushList();
    } else {
      flushList();
      para.push(line.trim());
    }
  }
  flushPara(); flushList();
  return root;
}

// ── actions ───────────────────────────────────────────────────────────────

function call(cmd, args) {
  return invoke(cmd, args || {}).catch((e) => toast(String(e)));
}
// Why a send was refused, as a line to show (`send` answers `{message, busy}`).
const refusal = (e) => (e && typeof e.message === "string" ? e.message : String(e));
// Typing in the order form that's still waiting goes first.
const open = (id) => (typeof flushForm === "function" ? flushForm() : Promise.resolve()).then(() => call("open", { id }));

let toastTimer = null;
function toast(text) {
  const t = $("toast");
  t.textContent = text;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { t.hidden = true; }, 5000);
}

// ── the frame: sidebar, title bar, banner ─────────────────────────────────

// The sidebar, crumbs and spend chip are drawn on every update (each
// second while the CPU moves), so they're patched in place, not rebuilt.
function drawNav(s) {
  const kids = [];
  s.nav.forEach((item, i) => {
    if (i === 2) kids.push(el("div", { class: "nav-sep", role: "separator" }));
    kids.push(
      el(
        "button",
        {
          type: "button",
          class: "nav-item",
          "aria-current": item.id === s.open ? "page" : null,
          onclick: () => open(item.id),
        },
        icon(item.id),
        el("span", { class: "nav-label" }, item.label),
        item.badge ? el("span", { class: "badge" + (item.alert ? " badge-alert" : "") }, item.badge) : null,
      ),
    );
  });
  morphKids($("nav"), kids);
}

const label = (s, id) => (id === "settings" ? "Settings" : (s.nav.find((n) => n.id === id) || { label: id }).label);

function drawCrumbs(s) {
  morphKids($("crumbs"), s.open === "board"
    ? [el("span", { class: "here" }, "Board")]
    : [
      el("button", { type: "button", title: "Back to the board", onclick: () => open("board") }, "Board"),
      el("span", { class: "sep", "aria-hidden": "true" }, "/"),
      el("span", { class: "here" }, label(s, s.open)),
    ]);
}

function drawFrame(s) {
  setText($("host-name"), s.host.name || "this machine");
  $("conn-dot").className = "dot " + (s.ready ? "dot-good" : "dot-warn");
  setText($("conn-text"), s.ready ? `${s.connection} · ${s.model}` : "no model connected");
  setText($("observer"), s.observer_alive ? "reeved is watching" : "reeved isn't running");
  // Narrow windows drop the "today" half (CSS); the tooltip keeps both.
  morphKids($("spend-chip"), [
    el("span", { class: "chip-today" }, `${usd(s.spend.today_usd)} today · `),
    el("span", {}, `${usd(s.spend.month_usd)} month`)]);
  $("spend-chip").title = `Spent ${usd(s.spend.today_usd)} today and ${usd(s.spend.month_usd)} this month: open Spend`;
  $("yolo-pill").hidden = !s.yolo;
  // The TUI's update badge; a click says what to do (its /update).
  $("update-chip").hidden = !s.update;
  setText($("update-chip"), s.update || "");
  // The battery, as the TUI's header shows it (its ⚡ and ▮ drawn, since
  // a desktop font may not have them), with the TUI's words as its tooltip.
  const bat = $("battery-chip");
  bat.hidden = !s.battery;
  bat.title = s.battery ? s.battery.long : "";
  bat.setAttribute("aria-label", bat.title);
  bat.classList.toggle("low", !!s.battery && !s.battery.charging && s.battery.pct <= 15);
  morphKids(bat, s.battery ? [batteryIcon(s.battery), el("span", {}, `${s.battery.pct}%`)] : []);
  $("settings-btn").setAttribute("aria-current", s.open === "settings" ? "page" : "false");
  setText($("composer-model"), s.ready ? s.model : "");
  $("composer-model").hidden = !s.ready;
  drawAbout();

  // An approval waiting while you're elsewhere.
  const b = $("needs-banner");
  if (s.approval && s.open !== "chat") {
    $("needs-tier").textContent = s.approval.tier;
    $("needs-text").textContent = "Reeve is asking: " + s.approval.summary;
    b.hidden = false;
  } else {
    b.hidden = true;
  }
}

// A battery outline filled to its level, with a bolt while charging.
function batteryIcon(b) {
  const w = Math.max(0, Math.min(100, b.pct)) / 100 * 13;
  return svg("svg", { class: "battery-icon", viewBox: "0 0 20 12", "aria-hidden": "true" },
    svg("rect", { x: "0.75", y: "0.75", width: "16.5", height: "10.5", rx: "2", class: "battery-case" }),
    svg("rect", { x: "18", y: "4", width: "1.6", height: "4", rx: "0.6", class: "battery-tip" }),
    svg("rect", { x: "2.5", y: "2.5", width: w.toFixed(1), height: "7", rx: "1", class: "battery-level" }),
    ...(b.charging ? [svg("path", { d: "M10 1.5L6 6.6h3l-1 3.9 4-5.1H9z", class: "battery-bolt" })] : []));
}

// ── the composer ──────────────────────────────────────────────────────────

function drawComposer(s) {
  $("stop").hidden = !s.busy;
  $("send").disabled = s.busy || !s.ready;
  const idle = s.ready && !s.busy;
  setText($("composer-hint"), !s.ready
    ? "Connect a model in Settings to send"
    : s.busy && s.busy_hinted
      // Sent mid-turn and refused: the text waits in the box (the TUI's
      // "⏎ again when Reeve is done").
      ? "Send again when Reeve is done · Stop ends this turn"
      : s.busy
      ? (s.approval ? "Waiting for your answer above" : "Reeve is working… Stop ends this turn")
      : "Enter sends · Shift+Enter for a new line");
  // The keys hint is the first thing a narrow window lets go of.
  $("composer-hint").classList.toggle("hint-keys", idle);
}

// A send waiting for the controller's answer. Enter again does nothing
// until it comes, so a double Enter sends once.
let sending = false;
function sendInput() {
  if (sending) return;
  const box = $("input");
  const text = box.value;
  if (!text.trim()) return;
  // One word after a slash may be a command (`/observer`), which works
  // without a model and mid-turn, as in the TUI; Reeve says if it isn't.
  const command = /^\/\S+$/.test(text.trim());
  // On an area with something picked, the message is about it, as the
  // TUI's `?` on a tile asks: "About receipt #12: …".
  const about = command ? null : aboutNow();
  sending = true;
  // The controller decides, not the state this page last drew (it may be
  // stale): the box clears only once the message is taken (`Ok`, which
  // includes a question held through New session). Refused, the text and
  // the cursor stay; mid-turn, the composer says to send again when done.
  invoke("send", { text: command ? text.trim() : about ? `About ${about}: ${text}` : text, composer: true })
    .then(
      () => {
        // What was sent leaves the box; anything typed since stays.
        if (box.value.startsWith(text)) {
          box.value = box.value.slice(text.length);
          autosize();
        }
        if (!command) aboutDropped = null;
      },
      (e) => { if (!(e && e.busy)) toast(refusal(e)); },
    )
    .finally(() => { sending = false; });
}

// What a message typed now would be about (none on the board or chat, or
// once the chip was dismissed for that item).
let aboutDropped = null;
function aboutNow() {
  const c = typeof currentContext === "function" ? currentContext(state) : null;
  return c && c !== aboutDropped ? c : null;
}
function drawAbout() {
  const c = aboutNow();
  $("about-chip").hidden = !c;
  setText($("about-text"), c ? "About " + c : "");
}

function autosize() {
  const box = $("input");
  box.style.height = "auto";
  box.style.height = Math.min(box.scrollHeight, 200) + "px";
}

// ── the chat ──────────────────────────────────────────────────────────────

const WHO = { user: "You", reeve: "Reeve", system: "Reeve", error: "Error", reeved: "reeved", drafter: "Drafter" };

// One row of a diff, or of a tool's output (kind "text", no sign).
// `hit`: the pager's search found it.
function diffRow(l, hit) {
  const kind = String(l.kind).toLowerCase();
  const sign = kind === "add" ? "+" : kind === "remove" ? "−" : kind === "gap" ? "⋯" : kind === "text" ? "" : " ";
  return el(
    "div",
    { class: "diff-row diff-" + (kind === "text" ? "out" : kind) + (hit ? " pager-hit" : "") },
    el("span", { class: "diff-num" }, l.line === null || l.line === undefined || kind === "gap" ? "" : String(l.line)),
    el("span", { class: "diff-sign" }, sign),
    el("span", { class: "diff-text" }, kind === "gap" ? "" : l.text),
  );
}

// `cut`: "400 of 2,000 rows", when the card holds only part of it.
function diffView(d, cut) {
  if (!d || !d.lines || !d.lines.length) return null;
  return el(
    "div",
    { class: "diff" },
    el("div", { class: "diff-head" }, el("span", { class: "add" }, `+${d.added}`), " ", el("span", { class: "del" }, `−${d.removed}`), cut ? "  · " + cut : d.truncated ? "  (more not shown)" : ""),
    d.lines.map((l) => diffRow(l)),
  );
}

// The pager's way in: "See all 2,000 rows", "Show full output". It only
// reads; the card it's on stays as it was.
function pagerButton(label, on) {
  return el("button", { type: "button", class: "btn btn-secondary btn-sm pager-open", onclick: (ev) => { ev.stopPropagation(); call("act", { action: Object.assign({ do: "pager_open" }, on) }); } }, label);
}

function tierPill(tier, title) {
  return el("span", { class: "pill tier tier-" + tier.toLowerCase(), title: title || null }, tier);
}

const STATUS = { ok: ["done", "good"], error: ["failed", "bad"], denied: ["you said no", "warn"], refused: ["refused", "bad"] };

// `waiting`: this step is the one the approval card below is asking about.
// `n`: its chat entry, for "Show all" on output cut for the window.
function toolCard(t, waiting, n) {
  const [word, tone] = t.status ? STATUS[t.status] : waiting ? ["waiting for you", "warn"] : ["running…", "run"];
  const details = el("details", { class: "tool" });
  details.append(
    el(
      "summary",
      {},
      tierPill(t.tier),
      el("span", { class: "tool-name mono" }, t.tool),
      el("span", { class: "tool-summary mono" }, t.summary),
      el("span", { class: "tool-status " + tone }, word),
      t.seq ? el("span", { class: "tool-seq mono", title: t.undoable ? "Its receipt; Reeve can undo it" : "Its receipt" }, `#${t.seq}`) : null,
      t.undoable && t.status === "ok" ? el("span", { class: "badge badge-undo", title: "Reeve kept what it needs to undo this" }, "undoable") : null,
    ),
  );
  const body = el("div", { class: "tool-body" });
  if (t.approved_by) body.append(el("div", { class: "tool-meta" }, `approved by ${t.approved_by}`));
  const d = diffView(t.diff, t.rows_note);
  if (d) body.append(d);
  if (t.result) {
    const pre = el("pre", { class: "tool-result" }, t.result);
    body.append(pre);
    if (t.cut) {
      const all = el("button", { type: "button", class: "btn btn-ghost btn-sm show-all", title: "The window was sent the start of this output" }, "Show all");
      all.addEventListener("click", () => showAll(n, t.call, pre, all));
      body.append(all);
    }
  }
  if (t.more) body.append(el("div", { class: "row" }, pagerButton(t.more, { tool: t.call })));
  details.append(body);
  if (t.diff && t.diff.lines && t.diff.lines.length && t.diff.lines.length <= 40) details.open = true;
  return details;
}

// The whole output of a tool call, fetched when asked for: the window is
// sent only the start of a long one.
function showAll(n, callId, pre, button) {
  button.disabled = true;
  setText(button, "Loading…");
  return invoke("full_result", { n, call: callId }).then(
    (text) => { pre.textContent = text; pre.classList.add("tool-result-all"); button.remove(); },
    (e) => { button.disabled = false; setText(button, "Show all"); toast(String(e)); },
  );
}

// A round's money, in the TUI's words: its tokens, its cost, and the
// session's running total (or "own budget" for reeved and the drafter).
function roundBits(r) {
  if (!r) return null;
  return el("span", { class: "round", title: "This round's tokens and cost, and the session's total after it" },
    r.tokens ? el("span", { class: "round-tokens" }, r.tokens) : null,
    el("span", { class: "round-cost" }, r.cost),
    el("span", { class: "round-session" }, r.session === "own budget" ? "own budget" : "session " + r.session));
}

// The opening and closing lines of a verified change.
function changeLine(e) {
  const m = e.mark;
  if (m.kind === "begin") {
    return el("div", { class: "entry change-begin" },
      el("div", { class: "change-head" }, el("span", { class: "change-word" }, "verified change"), el("span", { class: "change-goal" }, m.goal), roundBits(e.round)),
      m.checks.length ? el("div", { class: "change-checks" }, "checks  " + m.checks.join(" · ")) : null);
  }
  return el("div", { class: "entry change-end " + (m.ok ? "ok" : "bad") },
    el("div", { class: "change-head" }, el("span", { class: "change-word" }, m.word), m.rest ? el("span", { class: "change-rest" }, m.rest) : null,
      m.seq !== null && m.seq !== undefined ? el("span", { class: "tool-seq mono" }, `#${m.seq}`) : null, roundBits(e.round)));
}

function chatEntry(e, waiting) {
  if (e.mark && (e.mark.kind === "begin" || e.mark.kind === "end")) return changeLine(e);
  const inChange = e.mark && e.mark.kind === "inside" ? " in-change" : "";
  if (e.who === "tool" && e.tool) {
    return el("div", { class: "entry entry-tool" + (waiting ? " entry-waiting" : "") + inChange },
      e.round ? el("div", { class: "entry-round" }, roundBits(e.round)) : null,
      toolCard(e.tool, waiting, e.n));
  }
  const body = e.who === "reeve" || e.who === "drafter" ? markdown(e.text) : el("div", { class: "plain" }, e.text);
  return el(
    "div",
    { class: "entry entry-" + e.who + inChange },
    el(
      "div",
      { class: "entry-head" },
      el("span", { class: "entry-who" }, WHO[e.who] || e.who),
      el("span", { class: "entry-at" }, e.at),
      e.round ? roundBits(e.round) : e.usd !== null && e.usd !== undefined ? el("span", { class: "entry-cost mono" }, usd(e.usd)) : null,
    ),
    body,
  );
}

// The words for the keys a focused approval card answers, from the shared
// table: "y approve · a yes to the rest of this request · n or Esc deny".
function cardKeyHints(keys) {
  const byLabel = [];
  for (const k of keys || []) {
    const name = k.key === "Escape" ? "Esc" : k.key;
    const had = byLabel.find((x) => x.label === k.label);
    if (had) had.keys.push(name);
    else byLabel.push({ label: k.label, keys: [name] });
  }
  return byLabel;
}

// What a key pressed on the focused card answers: a decision, or null.
// Keys typed into the card's fields are the fields', and a modifier means
// some other shortcut.
function cardKey(a, ev) {
  if (ev.ctrlKey || ev.altKey || ev.metaKey) return null;
  const t = ev.target;
  if (t && t.closest && t.closest("input, textarea, select")) return null;
  const k = (a.keys || []).find((x) => x.key === ev.key);
  return k ? k.decision : null;
}

// The chat is redrawn entry by entry: only entries that changed are
// rebuilt, so a streaming reply doesn't redraw the whole conversation and
// an open tool card stays open.
const chatView = { root: null, earlier: null, list: null, keys: [], firstN: null, approvalKey: null, approval: null, working: null, setupKey: null };

// An approval's details: sentences as a list, code (an AUR package's
// PKGBUILD) as a code block, cut and scrolled, never reflowed.
function detailBlocks(blocks) {
  return el("div", { class: "approval-details" }, blocks.map((b) => b.code
    ? el("pre", { class: "approval-code" }, b.text)
    : el("div", { class: "approval-detail" }, b.text)));
}

// How many checks show before they fold up.
const CHECKS_SHOWN = 3;

// The verified change this step belongs to (the TUI card's "✓ verified
// change" lines), and what a failure does to the step. The goal and the
// rollback line always show; past three lines, the checks fold.
// The TUI's ✓ and ↶, drawn rather than typed: not every font has them.
function glyph(kind) {
  const d = kind === "check" ? "M2.5 6.5l2.5 2.5 4.5-5.5" : "M4.5 2.5L2 5l2.5 2.5M2 5h5a3 3 0 010 6H5";
  return svg("svg", { viewBox: "0 0 12 12", class: "mark-icon", "aria-hidden": "true" }, svg("path", { d }));
}

function verifiedBlock(v, rb) {
  const line = el("div", { class: "approval-rollback " + (rb.safe ? "rollback-safe" : "rollback-warn") },
    el("span", { class: "rollback-mark", "aria-hidden": "true" }, rb.safe ? glyph("undo") : "!"), el("span", { class: "rollback-text" }, rb.text));
  if (!v) return line;
  const list = () => el("ul", { class: "verified-checks" }, v.checks.map((c) => el("li", {}, c)));
  let checks = null;
  if (v.checks.length > CHECKS_SHOWN) {
    checks = el("details", { class: "plan verified-fold" }, el("summary", {}, `${v.checks_label} (${v.checks.length})`), list());
  } else if (v.checks.length) {
    checks = el("div", { class: "verified-row" }, el("span", { class: "verified-label" }, v.checks_label), list());
  }
  return el("div", { class: "verified" },
    el("div", { class: "verified-head" }, el("span", { class: "verified-mark", "aria-hidden": "true" }, glyph("check")),
      el("span", { class: "verified-label" }, v.label), el("span", { class: "verified-goal" }, v.goal)),
    checks, line);
}

function approvalCard(a) {
  const card = el("div", { class: "approval" + (a.floor ? " approval-floor" : ""), tabindex: "0", "aria-label": "Reeve is asking: " + a.summary });
  // The TUI's keys, from the same table, once the card has the focus (a
  // click on it, or Tab): never while typing in the message box.
  card.addEventListener("keydown", (ev) => {
    // A sheet or dialog over the chat has the keys: Esc closes it, and
    // y/a/s/n answer nothing behind it.
    if (document.querySelector(".modal:not([hidden])")) return;
    const d = cardKey(a, ev);
    if (!d) return;
    // Esc with the Allow menu open closes the menu, as everywhere else.
    if (ev.key === "Escape" && [...card.querySelectorAll(".menu")].some((m) => !m.hidden)) return;
    ev.preventDefault();
    ev.stopPropagation();
    call("answer", { id: a.id, decision: d });
  });
  card.append(
    el(
      "div",
      { class: "approval-head" },
      tierPill(a.tier, a.tier_means),
      el("span", { class: "approval-title" }, "Reeve is asking"),
      a.sudo ? el("span", { class: "pill pill-root", title: "Runs as root through sudo" }, "root") : null,
      a.undoable ? el("span", { class: "pill pill-undo", title: "Reeve keeps what it needs to undo this" }, "can be undone") : null,
    ),
  );
  if (a.why) card.append(el("div", { class: "approval-why" }, a.why));
  // The step once: as its command when it has one, else as its summary.
  const step = el("div", { class: "approval-step" },
    el("pre", { class: "approval-cmd" }, a.command || a.summary),
    a.reasons.length ? el("div", { class: "approval-reasons", title: a.tier_means || null }, `${a.tier}: ${a.reasons.join("; ")}`) : null);
  card.append(step);
  if (a.paths.length) card.append(el("div", { class: "approval-paths mono" }, a.paths.join("\n")));
  const d = diffView(a.preview, a.rows_note);
  if (d) card.append(d);
  if (a.see_all) card.append(el("div", { class: "row" }, pagerButton(a.see_all, { approval: a.id })));
  if (a.details.length) card.append(detailBlocks(a.details));
  card.append(verifiedBlock(a.verified, a.rollback));

  const reason = el("input", { type: "text", class: "reason", placeholder: "Optional: tell Reeve why, and it reads it", "aria-label": "Why not (optional)" });
  reason.addEventListener("keydown", (ev) => { if (ev.key === "Enter") call("answer", { id: a.id, decision: "deny", reason: reason.value }); });
  const buttons = el("div", { class: "approval-buttons" });
  if (a.floor) {
    const typed = el("input", { type: "text", class: "confirm", placeholder: "type yes", "aria-label": "Type yes to approve", spellcheck: "false" });
    const yes = el("button", { type: "button", class: "btn btn-danger", disabled: true }, "Approve");
    typed.addEventListener("input", () => { yes.disabled = typed.value.trim().toLowerCase() !== "yes"; });
    typed.addEventListener("keydown", (ev) => { if (ev.key === "Enter" && !yes.disabled) yes.click(); });
    yes.addEventListener("click", () => call("answer", { id: a.id, decision: "approve", typed: typed.value }));
    buttons.append(el("span", { class: "floor-note" }, "The safeguard floor: type yes to approve this one step."), typed, yes);
  } else {
    buttons.append(el("button", { type: "button", class: "btn btn-primary", onclick: () => call("answer", { id: a.id, decision: "approve" }) }, "Approve"));
    const wider = [];
    if (a.allow_change !== null) wider.push(["allow_change", "Allow the rest of this change", a.allow_change]);
    else if (a.allow_turn) wider.push(["allow_turn", "Allow for this request", "Every other change to your own files until Reeve finishes this request"]);
    if (a.allow_session !== null) wider.push(["allow_session", "Allow for this session", a.allow_session || "The same kind of step, for the rest of this session"]);
    if (wider.length) {
      const menu = el("div", { class: "menu", hidden: true, role: "menu" });
      for (const [decision, text, sub] of wider) {
        menu.append(
          el("button", { type: "button", class: "menu-item", role: "menuitem", onclick: () => call("answer", { id: a.id, decision }) },
            el("span", {}, text), sub ? el("span", { class: "menu-sub" }, sub) : null),
        );
      }
      const chevron = svg("svg", { viewBox: "0 0 12 12", class: "chev", "aria-hidden": "true" }, svg("path", { d: "M3 4.5l3 3 3-3" }));
      const toggle = el("button", { type: "button", class: "btn btn-secondary", "aria-haspopup": "menu" }, "Allow", chevron);
      toggle.addEventListener("click", (ev) => { ev.stopPropagation(); menu.hidden = !menu.hidden; });
      buttons.append(el("div", { class: "split" }, toggle, menu));
    }
  }
  buttons.append(el("span", { class: "fill" }), el("button", { type: "button", class: "btn btn-ghost-danger", onclick: () => call("answer", { id: a.id, decision: "deny", reason: reason.value }) }, "Deny"));
  card.append(el("label", { class: "approval-reason" }, el("span", {}, "Why not?"), reason), buttons);
  const hints = cardKeyHints(a.keys).filter((h) => !a.floor || h.keys.join("") !== "Esc");
  if (hints.length) {
    const parts = [];
    hints.forEach((h, i) => {
      if (i) parts.push(" · ");
      h.keys.forEach((k, j) => { if (j) parts.push(" or "); parts.push(el("kbd", {}, k)); });
      parts.push(" " + h.label);
    });
    card.append(el("div", { class: "approval-keys" }, "With the card selected: ", parts));
  }
  return card;
}

function drawChat(s, content) {
  if (!chatView.root || chatView.root.parentNode !== content) {
    chatView.list = el("div", { class: "chat-list" });
    chatView.earlier = el("div", { class: "chat-earlier", hidden: true });
    chatView.approval = el("div", { class: "chat-approval" });
    chatView.working = el("div", { class: "working", hidden: true }, el("span", { class: "spinner" }), el("span", {}, "Reeve is working…"));
    chatView.root = el("div", { class: "chat" }, chatView.earlier, chatView.list, chatView.working, chatView.approval);
    chatView.keys = [];
    chatView.firstN = null;
    chatView.approvalKey = null;
    chatView.setupKey = null;
    content.replaceChildren(chatView.root);
  }
  const nearBottom = content.scrollHeight - content.scrollTop - content.clientHeight < 80;
  const list = chatView.list;
  // With no model, the chat says so in the middle, with the way to fix it,
  // in place of the system line that says the same. Every other system
  // line still shows, under it (#26).
  const setup = !s.ready && s.chat.every((e) => e.who === "system");
  chatView.root.classList.toggle("chat-setup", setup);
  if (setup) {
    const kept = s.chat.filter((e) => !e.no_model);
    const key = "setup" + s.observer_alive + JSON.stringify(kept);
    if (chatView.setupKey !== key) {
      chatView.setupKey = key;
      chatView.keys = [];
      chatView.firstN = null;
      list.replaceChildren(el("div", { class: "empty empty-setup" },
        el("span", { class: "mark mark-lg", "aria-hidden": "true" }),
        el("h2", {}, "Connect a model to start"),
        el("p", {}, "Reeve needs a model to talk to: an API key for OpenRouter, Anthropic or OpenAI, or a model server on this machine."),
        el("div", { class: "row row-center" },
          el("button", { type: "button", class: "btn btn-primary", onclick: () => open("settings") }, "Open Settings")),
        el("p", { class: "empty-note" }, s.observer_alive ? "reeved is watching this machine." : "reeved isn't running yet. Once a model is connected, start it from Findings.")),
        ...kept.map((e) => chatEntry(e, false)));
    }
  } else {
    if (chatView.setupKey) { chatView.setupKey = null; list.replaceChildren(); chatView.keys = []; chatView.firstN = null; }
    // The step an approval is about: the last tool still without a result.
    let waitingAt = -1;
    if (s.approval) {
      for (let i = s.chat.length - 1; i >= 0; i--) {
        const e = s.chat[i];
        if (e.who === "tool" && e.tool && !e.tool.status) { waitingAt = i; break; }
      }
    }
    const keys = s.chat.map((e, i) => JSON.stringify(e) + (i === waitingAt ? "|waiting" : ""));
    // The window is sent the last few hundred entries: when the first one
    // sent moves on, entries leave the front; when earlier ones were
    // loaded, they go in at the front. Either way the view stays on the
    // entry the reader was looking at: its place on screen is noted
    // before, and the scroll put back after (whether or not the browser
    // anchors the scroll itself).
    const first = s.chat.length ? s.chat[0].n : 0;
    let anchor = null, anchorTop = 0;
    if (chatView.firstN !== null && chatView.keys.length && list.children.length === chatView.keys.length) {
      const shift = chatView.firstN - first;
      if (shift !== 0 && !nearBottom) {
        const top = content.getBoundingClientRect().top;
        for (let i = Math.max(0, -shift); i < list.children.length; i++) {
          const r = list.children[i].getBoundingClientRect();
          if (r.bottom > top) { anchor = list.children[i]; anchorTop = r.top; break; }
        }
      }
      if (shift < 0) {
        for (let i = 0; i < -shift && list.firstChild; i++) { list.firstChild.remove(); chatView.keys.shift(); }
      } else if (shift > 0 && shift <= keys.length) {
        const at = list.firstChild;
        s.chat.slice(0, shift).forEach((e, i) => list.insertBefore(chatEntry(e, i === waitingAt), at));
        chatView.keys.unshift(...keys.slice(0, shift));
      }
    }
    chatView.firstN = first;
    keys.forEach((k, i) => {
      if (chatView.keys[i] === k) return;
      const node = chatEntry(s.chat[i], i === waitingAt);
      if (list.children[i]) list.replaceChild(node, list.children[i]);
      else list.append(node);
      chatView.keys[i] = k;
    });
    while (list.children.length > keys.length) list.lastChild.remove();
    chatView.keys.length = keys.length;
    if (!s.chat.length && !list.children.length) list.append(el("div", { class: "empty" }, el("h2", {}, "What should Reeve look into?"), el("p", {}, "Ask about this machine, or ask Reeve to change something. Every change is approved by you first, receipted, and can usually be undone.")));
    if (anchor && anchor.parentNode === list) content.scrollTop += anchor.getBoundingClientRect().top - anchorTop;
  }
  // Earlier entries of this session, fetched when asked for.
  const earlier = setup ? 0 : s.chat_earlier || 0;
  chatView.earlier.hidden = !earlier;
  const ek = String(earlier);
  if (chatView.earlier.dataset.n !== ek) {
    chatView.earlier.dataset.n = ek;
    chatView.earlier.replaceChildren(earlier
      ? el("button", { type: "button", class: "btn btn-secondary btn-sm", onclick: () => call("chat_earlier") }, `Load earlier (${earlier} more)`)
      : "");
  }
  chatView.working.hidden = !(s.busy && !s.streaming && !s.approval);
  const ak = s.approval ? JSON.stringify(s.approval) : null;
  if (ak !== chatView.approvalKey) {
    chatView.approval.replaceChildren(s.approval ? approvalCard(s.approval) : "");
    chatView.approvalKey = ak;
    if (s.approval) requestAnimationFrame(() => { content.scrollTop = content.scrollHeight; });
  }
  if (nearBottom) content.scrollTop = content.scrollHeight;
}

// ── the board ─────────────────────────────────────────────────────────────

function spark(points, max) {
  const w = 240, h = 48;
  const g = svg("svg", { class: "spark", viewBox: `0 0 ${w} ${h}`, preserveAspectRatio: "none", "aria-hidden": "true" });
  if (points.length < 2) return g;
  const top = max || Math.max(...points, 0.0001);
  const step = w / (points.length - 1);
  const xy = points.map((p, i) => [i * step, h - 2 - (Math.min(top, Math.max(0, p)) / top) * (h - 4)]);
  const line = xy.map(([x, y], i) => `${i ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)}`).join("");
  g.append(svg("path", { class: "area", d: `${line}L${w},${h}L0,${h}Z` }), svg("path", { class: "line", d: line }));
  return g;
}

function bars(values) {
  const w = 240, h = 40;
  const g = svg("svg", { class: "bars", viewBox: `0 0 ${w} ${h}`, preserveAspectRatio: "none", "aria-hidden": "true" });
  const top = Math.max(...values, 0.0001);
  const bw = w / Math.max(values.length, 1);
  values.forEach((v, i) => {
    const bh = v > 0 ? Math.max(2, (v / top) * (h - 2)) : 1;
    g.append(svg("rect", { x: (i * bw + 1).toFixed(1), y: (h - bh).toFixed(1), width: (bw - 2).toFixed(1), height: bh.toFixed(1), rx: "1.5", class: v > 0 ? "bar" : "bar bar-empty" }));
  });
  return g;
}

function meter(used, cap, title) {
  const share = cap ? Math.min(1, used / cap) : 0;
  const bar = el("span", { class: share >= 0.85 ? "bad" : share >= 0.7 ? "warn" : null });
  bar.style.width = (share * 100).toFixed(1) + "%";
  return el("div", { class: "meter", title: title || null }, bar);
}

function rows(items, render, empty) {
  if (!items.length) return el("div", { class: "tile-empty" }, empty);
  return el("ul", { class: "tile-rows" }, items.map((x) => el("li", {}, render(x))));
}

const SEV = { critical: "bad", warning: "warn", info: "muted" };

function tile(id, title, meta, ...body) {
  // An approval waiting is answered in the chat, so Needs you goes there.
  const target = id === "needs" && state && state.approval ? "chat" : id;
  const alert = id === "needs" && state && (state.approval || state.board.fixes.length);
  return el(
    "button",
    { type: "button", class: "tile tile-" + id + (alert ? " tile-alert" : ""), onclick: () => open(target), title: `Open ${title}` },
    el("div", { class: "tile-head" }, icon(id), el("span", { class: "tile-title" }, title), el("span", { class: "tile-meta" }, meta || "")),
    ...body,
  );
}

function drawBoard(s) {
  const b = s.board, v = s.vitals;
  const cpu = v.cpu_pct === null ? "…" : Math.round(v.cpu_pct) + "%";
  const needsCount = (s.approval ? 1 : 0) + b.fixes.length;
  const tiles = [
    tile(
      "needs", "Needs you", "",
      needsCount ? el("div", { class: "tile-big tile-count" }, String(needsCount), el("span", { class: "unit" }, "waiting for you")) : null,
      s.approval
        ? el("div", { class: "need" }, tierPill(s.approval.tier), el("span", { class: "mono" }, s.approval.summary))
        : null,
      rows(b.fixes, ([title, sev]) => [el("span", { class: "dot-sm " + SEV[sev] }), el("span", {}, "Fix ready: " + title)], s.approval ? "" : "Nothing needs you."),
      needsCount ? el("span", { class: "tile-cta" }, s.approval ? "Answer in the chat" : "Review", " →") : null,
    ),
    tile(
      "health", "Health", "live",
      el("div", { class: "tile-big" }, cpu, el("span", { class: "unit" }, "CPU")),
      spark(s.cpu_hist, 100),
      el("div", { class: "kv" },
        el("span", {}, "Memory"), el("span", {}, `${gib(v.mem_used)} / ${gib(v.mem_total)}`),
        b.swap_total ? el("span", {}, "Swap") : null, b.swap_total ? el("span", {}, `${gib(b.swap_used)} / ${gib(b.swap_total)}`) : null,
        b.temp_c !== null ? el("span", {}, "Temp") : null, b.temp_c !== null ? el("span", {}, `${Math.round(b.temp_c)}°C`) : null,
        el("span", {}, "Up"), el("span", {}, uptime(v.uptime_secs)),
      ),
      b.failed && b.failed.length ? el("div", { class: "bad small" }, `Failed: ${b.failed.join(", ")}`) : null,
    ),
    tile(
      "findings", "Findings", b.findings.length ? `${b.findings.length} open` : "",
      !s.observer_alive && !b.findings.length
        ? el("div", { class: "tile-off" }, el("span", { class: "dot-sm warn" }), el("span", {}, el("strong", {}, "reeved isn't running"), el("br"), "Nothing is watching this machine. Start it from Findings."))
        : rows(b.findings, ([title, sev, count]) => [el("span", { class: "dot-sm " + SEV[sev] }), el("span", { class: "grow" }, title), count > 1 ? el("span", { class: "muted small" }, `×${count}`) : null], "Nothing found. reeved is watching."),
    ),
    tile(
      "activity", "Activity", "receipts",
      rows(b.receipts, (r) => [el("span", { class: "mono muted small" }, `#${r.seq}`), el("span", { class: "grow mono" }, r.title), r.undoable ? el("span", { class: "badge badge-undo", title: "Can be undone" }, "undo") : null, el("span", { class: "muted small" }, r.at)], "Nothing done yet."),
    ),
    tile(
      "spend", "Spend", "today",
      el("div", { class: "tile-big" }, usd(s.spend.today_usd), s.spend.daily_cap ? el("span", { class: "unit" }, `of ${usd(s.spend.daily_cap)}`) : null),
      s.spend.daily_cap ? meter(s.spend.today_usd, s.spend.daily_cap, "Today against the daily cap") : null,
      b.hours.length ? bars(b.hours) : null,
      el("div", { class: "muted small" }, `${usd(s.spend.month_usd)} this month` + (s.spend.monthly_cap ? ` of ${usd(s.spend.monthly_cap)}` : "")),
    ),
    tile(
      "changed", "Changed", "24h",
      rows(b.changed, (line) => el("span", {}, line), "Gathering…"),
      b.headlines.length ? rows(b.headlines, ([tone, text]) => [el("span", { class: "dot-sm " + tone }), el("span", {}, text)], "") : null,
    ),
    tile(
      "orders", "Standing orders", b.orders.length ? `${b.orders.filter((o) => o[1]).length} of ${b.orders.length} on` : "",
      rows(b.orders, ([name, on, when]) => [el("span", { class: "dot-sm " + (on ? "good" : "muted") }), el("span", { class: "grow" }, name), el("span", { class: "muted small" }, when)], "No standing orders yet."),
    ),
    tile(
      "memory", "Memory", `${b.layers[0]} facts · ${b.layers[1]} runbooks`,
      rows(b.notes, ([title, isNew]) => [el("span", { class: "grow" }, title), isNew ? el("span", { class: "badge badge-new" }, "new") : null], "Reeve hasn't learned anything yet."),
    ),
  ];
  const disks = b.disks.length
    ? el("div", { class: "disks" }, b.disks.map(([mount, share]) => el("div", { class: "disk" }, el("span", { class: "mono" }, mount), meter(share, 1, `${pct(share)} used`), el("span", { class: "muted small" }, pct(share)))))
    : null;
  return el(
    "div",
    { class: "board" },
    el("div", { class: "machine" }, el("strong", {}, s.host.name), ` · ${s.host.os} · kernel ${s.host.kernel} · ${s.host.cpus} CPUs`),
    el("div", { class: "tiles" }, tiles),
    disks,
  );
}

function drawSoon(s) {
  return el(
    "div",
    { class: "soon" },
    el("h2", {}, label(s, s.open)),
    el("p", {}, "This area has nothing to show right now. Its summary is on the board."),
    el("button", { type: "button", class: "btn btn-secondary", onclick: () => open("board") }, "Back to the board"),
  );
}

// ── sudo's password ───────────────────────────────────────────────────────

let pwShown = null;
function drawPassword(s) {
  const m = $("pw-modal");
  const p = s.password;
  const key = p ? JSON.stringify(p) : null;
  if (key === pwShown) return;
  pwShown = key;
  if (!p) {
    m.hidden = true;
    $("pw-input").value = "";
    return;
  }
  $("pw-action").textContent = p.action || "a root step";
  $("pw-prompt").textContent = p.prompt.replace(/:\s*$/, "") || "Password";
  $("pw-remember-row").hidden = !p.minutes;
  $("pw-remember").checked = p.minutes > 0;
  $("pw-remember-text").textContent = `Keep it for ${p.minutes} minutes, for the steps that follow`;
  $("pw-input").value = "";
  m.hidden = false;
  setTimeout(() => $("pw-input").focus(), 0);
}

// ── the pager ─────────────────────────────────────────────────────────────

// The whole diff or a tool's whole output, a page of rows at a time (the
// TUI's `v` and ctrl+o). Esc or its button closes it; the approval under
// it is never answered from here.
let pagerShown = null;
// The rows of the page shown: the controller sends them only with a new
// page (`rows` is null while the page stays), so a large page isn't
// resent and compared every time the vitals tick.
let pagerRows = [];
let pagerRowsSent = 0;
const pagerAct = (action) => call("act", { action });
function drawPager(s) {
  const m = $("pager-modal");
  const p = s.pager;
  if (p && Array.isArray(p.rows)) { pagerRows = p.rows; pagerRowsSent++; }
  // Rows sent again redraw; the same page without them doesn't.
  const key = p ? JSON.stringify(Object.assign({}, p, { rows: pagerRowsSent })) : null;
  if (key === pagerShown) return;
  const was = pagerShown ? JSON.parse(pagerShown) : null;
  pagerShown = key;
  if (!p) {
    m.hidden = true;
    $("pager-query").value = "";
    return;
  }
  $("pager-title").textContent = p.title;
  $("pager-pos").textContent = p.position;
  $("pager-close").textContent = p.back;
  $("pager-note").textContent = p.note || "";
  $("pager-note").hidden = !p.note;
  if (document.activeElement !== $("pager-query")) $("pager-query").value = p.query;
  const rows = pagerRows;
  const end = p.top + rows.length;
  $("pager-start").disabled = $("pager-prev").disabled = p.top === 0;
  $("pager-next").disabled = $("pager-end").disabled = end >= p.total;
  $("pager-older").hidden = $("pager-newer").hidden = p.about !== "tool";
  const list = $("pager-rows");
  list.replaceChildren(...rows.map((r) => diffRow(r, p.hit === r.at)));
  const opened = m.hidden;
  m.hidden = false;
  // The hit in view; a new page from its top; a redraw stays where it was.
  const hit = list.querySelector(".pager-hit");
  if (hit && (!was || was.hit !== p.hit)) hit.scrollIntoView({ block: "center" });
  else if (opened || !was || was.top !== p.top) list.scrollTop = 0;
  if (opened) setTimeout(() => $("pager-close").focus(), 0);
}

function wirePager() {
  const find = (back) => pagerAct({ do: "pager_find", query: $("pager-query").value, back: !!back });
  $("pager-search").addEventListener("submit", (ev) => { ev.preventDefault(); find(false); });
  $("pager-query").addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") { ev.preventDefault(); find(ev.shiftKey); }
  });
  $("pager-find-prev").addEventListener("click", () => find(true));
  $("pager-find-next").addEventListener("click", () => find(false));
  $("pager-close").addEventListener("click", () => pagerAct({ do: "pager_close" }));
  $("pager-start").addEventListener("click", () => pagerAct({ do: "pager_go", top: 0 }));
  $("pager-end").addEventListener("click", () => pagerAct({ do: "pager_end" }));
  const top = () => (state && state.pager ? state.pager.top : 0);
  $("pager-prev").addEventListener("click", () => pagerAct({ do: "pager_go", top: Math.max(0, top() - pagerRows.length) }));
  $("pager-next").addEventListener("click", () => pagerAct({ do: "pager_go", top: top() + pagerRows.length }));
  $("pager-older").addEventListener("click", () => pagerAct({ do: "pager_step", to: "older" }));
  $("pager-newer").addEventListener("click", () => pagerAct({ do: "pager_step", to: "newer" }));
  // Esc closes it, before anything else hears the key (it never stops a
  // turn or answers a card from here).
  document.addEventListener("keydown", (ev) => {
    if (ev.key !== "Escape" || $("pager-modal").hidden) return;
    ev.preventDefault();
    ev.stopImmediatePropagation();
    pagerAct({ do: "pager_close" });
  }, true);
}

// ── drawing it all ────────────────────────────────────────────────────────

// ── appearance ────────────────────────────────────────────────────────────

// Colors as [r, g, b] 0–255, from "#rrggbb".
const rgbOf = (hex) => [1, 3, 5].map((i) => parseInt(String(hex).slice(i, i + 2), 16));
const hexOf = (c) => "#" + c.map((v) => Math.round(Math.max(0, Math.min(255, v))).toString(16).padStart(2, "0")).join("");
// `a` blended toward `b` by `t` (0–1).
function mixHex(a, b, t) {
  const x = rgbOf(a), y = rgbOf(b);
  return hexOf(x.map((v, i) => v + (y[i] - v) * t));
}
// WCAG relative luminance and contrast ratio.
function luminance(hex) {
  const [r, g, b] = rgbOf(hex).map((v) => { const c = v / 255; return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function contrast(a, b) {
  const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
}

// The CSS variables an Omarchy colors.toml (or a custom theme, same keys)
// sets: the TUI's Theme::from_palette, for the page. Missing keys are
// mixed from the background and foreground.
const PALETTE_VARS = ["--bg", "--panel", "--raised", "--hover", "--inset", "--border", "--fg", "--muted", "--faint", "--sky", "--sky-strong", "--sky-hover", "--sky-soft", "--on-accent", "--good", "--warn", "--bad", "--bad-hover", "--on-bad", "--violet", "--teal", "--code", "--add-bg", "--del-bg", "--backdrop", "--shadow", "color-scheme"];
function themeVars(p) {
  if (!p || !p.background || !p.foreground) return null;
  const bg = p.background, fg = p.foreground;
  const accent = p.accent || p.blue || fg;
  const light = luminance(bg) > 0.5;
  const on = (c) => (contrast(c, bg) >= contrast(c, fg) ? bg : fg);
  const raised = p.selection || mixHex(bg, fg, 0.12);
  const bad = p.red || fg;
  const v = {
    "--bg": bg,
    "--panel": p.lighter_background || mixHex(bg, fg, 0.06),
    "--raised": raised,
    "--hover": mixHex(raised, fg, 0.08),
    "--inset": p.dark_background || p.darker_background || mixHex(bg, fg, 0.03),
    "--border": p.muted || mixHex(bg, fg, 0.2),
    "--fg": fg,
    "--muted": mixHex(fg, bg, 0.25),
    "--faint": mixHex(fg, bg, 0.42),
    "--sky": accent,
    "--sky-strong": accent,
    "--sky-hover": mixHex(accent, fg, 0.2),
    "--sky-soft": `color-mix(in srgb, ${accent} 14%, transparent)`,
    "--on-accent": on(accent),
    "--good": p.green || fg,
    "--warn": p.yellow || fg,
    "--bad": bad,
    "--bad-hover": mixHex(bad, fg, 0.2),
    "--on-bad": on(bad),
    "--violet": p.magenta || accent,
    "--teal": p.cyan || accent,
    "--code": p.bright_cyan || p.cyan || accent,
    "--add-bg": mixHex(bg, p.green || fg, 0.16),
    "--del-bg": mixHex(bg, bad, 0.16),
    "--backdrop": `color-mix(in srgb, ${bg} 80%, transparent)`,
    "--shadow": light ? "rgba(0, 0, 0, 0.14)" : "rgba(0, 0, 0, 0.4)",
    "color-scheme": light ? "light" : "dark",
  };
  return v;
}

// The variable set a theme name draws with: `auto` with no Omarchy is
// Slate or Light, as the desktop prefers (the TUI can't ask, so it's Slate
// there).
function effectiveTheme(theme, prefersLight) {
  if (theme === "auto") return prefersLight ? "light" : "slate";
  return theme || "slate";
}
const prefersLight = () => !!(window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches);
// Transitions and smooth scrolling: off with [ui] animate = false, and
// with the desktop's reduced motion.
const motionOK = () => document.documentElement.dataset.animate !== "off" && !(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);

// Put a theme's variables on `node` (the page's root, or a swatch).
function paintTheme(node, look) {
  const vars = look.theme === "palette" ? themeVars(look.palette) : null;
  node.setAttribute("data-theme", vars ? "palette" : effectiveTheme(look.theme, prefersLight()));
  for (const name of PALETTE_VARS) {
    if (vars) node.style.setProperty(name, vars[name]);
    else node.style.removeProperty(name);
  }
}

let uiShown = null;
function applyUi(ui, force) {
  ui = ui || { theme: "auto", palette: null, animate: true };
  const key = JSON.stringify([ui, prefersLight()]);
  if (key === uiShown && !force) return;
  uiShown = key;
  const root = document.documentElement;
  paintTheme(root, ui);
  root.setAttribute("data-animate", ui.animate === false ? "off" : "on");
}

let state = null;
let boardKey = null;

function draw(s, force) {
  state = s;
  applyUi(s.ui);
  // Typing still waiting to be sent goes before its form leaves the page.
  const form = s.area && s.area.kind === "orders" ? s.area.form : null;
  if (typeof flushForm === "function" && (!form || (formShown && form.editing !== formShown.editing))) flushForm();
  if (typeof forgetReveals === "function") forgetReveals(s);
  if (s.blocked) {
    $("blocked-why").textContent = s.blocked;
    $("blocked").hidden = false;
    $("app").hidden = true;
    return;
  }
  $("blocked").hidden = true;
  $("app").hidden = false;
  drawNav(s);
  drawCrumbs(s);
  drawFrame(s);
  drawComposer(s);
  drawPassword(s);
  drawPager(s);
  const content = $("content");
  content.classList.toggle("content-chat", s.open === "chat");
  if (s.open === "chat") {
    boardKey = null;
    drawChat(s, content);
    return;
  }
  if (chatView.root) content.scrollTop = 0;
  chatView.root = null;
  // The board changes every second (CPU); an area when its panel does.
  // Rebuild only then (or when the person changed something on the page).
  const key = s.open === "board"
    ? "board" + JSON.stringify([s.board, s.vitals, s.cpu_hist, s.spend, s.approval && s.approval.summary, s.observer_alive])
    : s.open + JSON.stringify([s.area, s.observer_alive, s.ready, s.busy, !!s.approval, s.spend]);
  if (key === boardKey && !force) return;
  boardKey = key;
  if (s.open === "board") {
    // The board is patched in place: rebuilding it every second made the
    // tile under the mouse flash and could swallow a click.
    const page = drawBoard(s);
    const shown = content.firstElementChild;
    if (content.childNodes.length === 1 && shown && shown.classList.contains("board")) morph(shown, page);
    else content.replaceChildren(page);
    return;
  }
  replaceKeeping(content, drawArea(s) || drawSoon(s));
}

// Swap the page, keeping what was typed into fields marked `data-keep`
// and where the cursor was, so a redraw mid-typing loses nothing.
//
// Only typing is kept: a field still holding what the last page drew in
// it takes the new page's value. And where the new page brings a value of
// its own for a field (an example picked, limits a new schedule brought),
// that wins over what was typed there, unless it's only the typing coming
// back (what was last sent from the field, `__sent`).
function replaceKeeping(content, page) {
  const kept = {}, sent = {};
  let focused = null, caret = null;
  content.querySelectorAll("[data-keep]").forEach((f) => {
    const k = f.dataset.keep;
    if (f.__sent !== undefined) sent[k] = f.__sent;
    // Drawn some other way: keep it, as before.
    if (f.__drawn === undefined || f.value !== f.__drawn) kept[k] = { value: f.value, drawn: f.__drawn };
  });
  const a = document.activeElement;
  if (a && content.contains(a) && a.dataset && a.dataset.keep) {
    focused = a.dataset.keep;
    try { caret = [a.selectionStart, a.selectionEnd]; } catch (_) { caret = null; }
  }
  const scroll = content.scrollTop;
  const panes = [...content.querySelectorAll(".pane-list, .pane-detail, .picker-list")].map((p) => p.scrollTop);
  content.replaceChildren(page);
  content.querySelectorAll("[data-keep]").forEach((f) => {
    const k = f.dataset.keep, was = kept[k], now = f.value;
    f.__drawn = now;
    if (sent[k] !== undefined) f.__sent = sent[k];
    if (!was) return;
    const unchanged = was.drawn === undefined || now === was.drawn || now === sent[k];
    if (unchanged) f.value = was.value;
  });
  if (focused) {
    const f = content.querySelector(`[data-keep="${CSS.escape(focused)}"]`);
    if (f) { f.focus(); if (caret) { try { f.setSelectionRange(caret[0], caret[1]); } catch (_) { /* not a text field */ } } }
  }
  content.scrollTop = scroll;
  [...content.querySelectorAll(".pane-list, .pane-detail, .picker-list")].forEach((p, i) => { if (panes[i] !== undefined) p.scrollTop = panes[i]; });
}

// ── the keyboard-shortcuts sheet ──────────────────────────────────────────

// reeve-app's table of keys and commands, as the window has them (the
// `keys` command): [{id, title, at, rows: [{keys, about}]}], `keys` each
// alternative's keycaps. The TUI's /help draws the same table.
let keysTable = null;

function loadKeys() {
  return Promise.resolve(invoke("keys")).then((t) => { if (Array.isArray(t)) keysTable = t; return keysTable; }, () => keysTable);
}

// The section the sheet opens at for an area: the first that names it,
// else the first.
function keysAt(table, area) {
  const i = (table || []).findIndex((s) => (s.at || []).includes(area));
  return i < 0 ? 0 : i;
}

// The sheet's sections, built from the table; the one for `area` marked.
function keysSheet(table, area) {
  const here = keysAt(table, area);
  return (table || []).map((s, i) => el("section", { class: "keys-section" + (i === here ? " here" : ""), "data-section": s.id },
    el("h3", {}, s.title),
    el("dl", { class: "keys" }, s.rows.flatMap((r) => [
      el("dt", {}, r.keys.flatMap((alt, j) => [j ? el("span", { class: "or" }, " or ") : null, el("span", { class: "alt" }, alt.flatMap((cap, n) => [n ? " " : null, el("kbd", {}, cap)]))])),
      el("dd", {}, r.about),
    ])),
  ));
}

// Open the sheet at the current area's keys.
function openKeys() {
  const show = (table) => {
    const list = $("keys-list");
    const area = state ? state.open : null;
    list.replaceChildren(...(table ? keysSheet(table, area) : [el("p", { class: "modal-note" }, "The keys are on their way…")]));
    $("keys-modal").hidden = false;
    list.scrollTop = 0;
    const at = table && keysAt(table, area) > 0 ? list.children[keysAt(table, area)] : null;
    if (at) list.scrollTop = at.getBoundingClientRect().top - list.getBoundingClientRect().top;
    list.focus();
  };
  show(keysTable);
  if (!keysTable) loadKeys().then((t) => { if (t && !$("keys-modal").hidden) show(t); });
}

// Redraw after something changed on the page itself (a filter, a tab).
function redraw() { if (state) draw(state, true); }

// ── wiring ────────────────────────────────────────────────────────────────

function wire() {
  // `auto` follows the desktop's light or dark preference as it changes.
  if (window.matchMedia) {
    window.matchMedia("(prefers-color-scheme: light)").addEventListener("change", () => { if (state) { applyUi(state.ui, true); redraw(); } });
  }
  const box = $("input");
  box.addEventListener("input", autosize);
  box.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" && !ev.shiftKey && !ev.altKey && !ev.isComposing) {
      ev.preventDefault();
      sendInput();
    }
  });
  $("composer").addEventListener("submit", (ev) => { ev.preventDefault(); sendInput(); });
  $("stop").addEventListener("click", () => call("stop"));
  $("about-chip").addEventListener("click", () => { aboutDropped = currentContext(state); drawAbout(); $("input").focus(); });
  $("composer-model").addEventListener("click", () => {
    open("settings");
    call("act", { action: { do: "models", connection: state.connection } });
  });
  $("plus").addEventListener("click", (ev) => {
    ev.stopPropagation();
    const m = $("plus-menu");
    if (!m.hidden) { m.hidden = true; return; }
    const item = (text, sub, fn) => el("button", { type: "button", class: "menu-item", role: "menuitem", onclick: () => { m.hidden = true; fn(); } }, el("span", {}, text), sub ? el("span", { class: "menu-sub" }, sub) : null);
    m.replaceChildren(
      item("New session", "Start fresh; this one is kept in the ledger", () => call("new_session")),
      ...(state.skills || []).map(([id, desc]) => item("/" + id, desc, () => prefill("/" + id + " "))),
      item("New skill…", "Describe a how-to; Reeve writes it and asks before saving", () => prefill("Save a skill that ")),
    );
    m.hidden = false;
  });
  // A click anywhere else closes the composer's menu and the approval's
  // Allow menu. One handler for every approval card: one per card piled
  // up over a session (#70).
  document.addEventListener("click", () => {
    $("plus-menu").hidden = true;
    for (const m of document.querySelectorAll(".chat-approval .menu")) m.hidden = true;
  });
  $("spend-chip").addEventListener("click", () => open("spend"));
  $("update-chip").addEventListener("click", () => call("act", { action: { do: "update_note" } }));
  $("settings-btn").addEventListener("click", () => open("settings"));
  $("help-btn").addEventListener("click", () => openKeys());
  $("keys-close").addEventListener("click", () => { $("keys-modal").hidden = true; });
  wireSearch();
  wirePager();

  // Shortcuts, for those who like them: the TUI's F-keys and a few more.
  const AREAS = ["needs", "health", "findings", "activity", "spend", "changed", "orders", "memory"];
  document.addEventListener("keydown", (ev) => {
    const fk = ev.key.match(/^F([1-8])$/);
    if (fk && !ev.ctrlKey && !ev.altKey) { ev.preventDefault(); open(AREAS[Number(fk[1]) - 1]); return; }
    const mod = ev.ctrlKey || ev.metaKey;
    if (mod && ev.key.toLowerCase() === "k") { ev.preventDefault(); $("search").focus(); $("search").select(); return; }
    if (mod && ev.key === ",") { ev.preventDefault(); open("settings"); return; }
    if (mod && ev.key.toLowerCase() === "n") { ev.preventDefault(); call("new_session"); return; }
    if (mod && ev.key.toLowerCase() === "l") { ev.preventDefault(); open("chat"); $("input").focus(); return; }
    if (mod && ev.key.toLowerCase() === "b") { ev.preventDefault(); open("board"); return; }
    // ? opens the sheet and closes it again, as in the TUI. Not over the
    // pager, which takes every key as the TUI's does (the sheet would open
    // under it, and esc would close the pager instead).
    if (ev.key === "?" && !/^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement.tagName) && $("pager-modal").hidden) {
      if ($("keys-modal").hidden) openKeys(); else $("keys-modal").hidden = true;
      return;
    }
    if (ev.key === "Escape" && !$("keys-modal").hidden) { $("keys-modal").hidden = true; }
  });
  $("needs-open").addEventListener("click", () => open("chat"));

  $("pw-form").addEventListener("submit", (ev) => {
    ev.preventDefault();
    const secret = $("pw-input").value;
    $("pw-input").value = "";
    call("password", { secret, remember: $("pw-remember").checked });
  });
  $("pw-cancel").addEventListener("click", () => {
    $("pw-input").value = "";
    call("password", { secret: null, remember: false });
  });

  const win = tauri.window.getCurrentWindow();
  $("win-min").addEventListener("click", () => win.minimize());
  $("win-max").addEventListener("click", () => win.toggleMaximize());
  $("win-close").addEventListener("click", () => win.close());
  $("blocked-close").addEventListener("click", () => win.close());
  // The window has no frame, so its edges are the page's: a press on one
  // asks the window manager to resize from that side (#70). Only the left
  // button, and not when maximised (the strips are hidden then).
  for (const h of document.querySelectorAll("[data-resize]")) {
    h.addEventListener("mousedown", (ev) => {
      if (ev.button !== 0) return;
      ev.preventDefault();
      ev.stopPropagation();
      win.startResizeDragging(h.dataset.resize);
    });
  }
  // Tauri's GTK hook takes BORDERLESS_RESIZE_INSET (5) times GDK's integer
  // scale as the edge, in the same logical pixels the page has; WebKitGTK's
  // devicePixelRatio is that scale. The strips match it exactly.
  const syncBand = () => document.documentElement.style.setProperty("--rz", resizeBand(window.devicePixelRatio) + "px");
  syncBand();
  // Moving to a display of another scale changes the ratio without a resize.
  const watchScale = () => {
    const q = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    if (q.addEventListener) q.addEventListener("change", () => { syncBand(); watchScale(); }, { once: true });
  };
  watchScale();
  const syncMaximized = () => {
    syncBand();
    return win.isMaximized().then((m) => { document.body.classList.toggle("maximized", m); }, () => {});
  };
  syncMaximized();
  win.onResized(syncMaximized);
  // Double-clicking the title bar maximises, as window managers do. Tauri
  // already does it on the drag regions themselves; toggling there too
  // undid it, so only the bits between them (the crumbs' text) come here.
  document.querySelector(".titlebar").addEventListener("dblclick", (ev) => {
    if (ev.target.closest("button, input, .search, [data-tauri-drag-region]")) return;
    win.toggleMaximize();
  });

  // Esc closes an open menu. Only in the message box does it stop a
  // running turn: anywhere else a stray Esc would end the turn unasked.
  document.addEventListener("keydown", (ev) => {
    if (ev.key !== "Escape") return;
    const menus = [...document.querySelectorAll(".menu")].filter((m) => !m.hidden);
    if (menus.length) {
      menus.forEach((m) => { m.hidden = true; });
      return;
    }
    if (document.activeElement === $("input") && state && state.busy && $("pw-modal").hidden) call("stop");
  });
}

// Start once every script has loaded (areas.js comes after this one).
document.addEventListener("DOMContentLoaded", () => {
  wire();
  tauri.event.listen("notice", (e) => toast(String(e.payload)));
  loadKeys();
  // The TUI's /help, from search or typed: the shortcuts sheet.
  tauri.event.listen("help", () => openKeys());
  // A file to edit, where the TUI would open $EDITOR.
  // It stays open, with its text, until the controller says the save
  // went through ("edit-saved"): a file changed or deleted since it was
  // opened, or a write that fails, leaves the draft here to save again.
  const editIdle = (label) => {
    $("edit-ok").disabled = false;
    $("edit-ok").textContent = label || "Save";
  };
  tauri.event.listen("edit", (e) => {
    $("edit-title").textContent = "Edit " + e.payload.title;
    $("edit-path").textContent = e.payload.path;
    $("edit-text").value = e.payload.text;
    $("edit-error").hidden = true;
    $("edit-error").textContent = "";
    editIdle();
    $("edit-modal").hidden = false;
    $("edit-text").focus();
  });
  tauri.event.listen("edit-saved", (e) => {
    const r = e.payload || {};
    if (r.ok) {
      $("edit-modal").hidden = true;
      editIdle();
      return;
    }
    $("edit-error").textContent = r.message || "Nothing was saved.";
    $("edit-error").hidden = false;
    editIdle(r.conflict ? "Save over it" : "Save");
  });
  $("edit-ok").addEventListener("click", () => {
    if ($("edit-ok").disabled) return;
    // One save at a time: a second click can't write over a conflict
    // before its message is read.
    $("edit-ok").disabled = true;
    $("edit-ok").textContent = "Saving…";
    invoke("edit_save", { text: $("edit-text").value }).catch((err) => {
      $("edit-error").textContent = "Nothing was saved: " + String(err);
      $("edit-error").hidden = false;
      editIdle();
    });
  });
  $("edit-cancel").addEventListener("click", () => {
    $("edit-modal").hidden = true;
    editIdle();
    call("edit_save", { text: null });
  });
  // What was remembered (the lists' filters, the panes' widths) first, so
  // the first draw has it; then listen, then ask: the answer is a "state"
  // event. Nothing remembered, or no answer, starts as before.
  Promise.resolve()
    .then(() => invoke("remembered"))
    .then((r) => applyRemembered(r))
    .catch(() => {})
    .then(() => tauri.event.listen("state", (e) => draw(e.payload)))
    .then(() => invoke("hello"));
});
