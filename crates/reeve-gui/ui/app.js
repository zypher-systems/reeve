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
    else if (k.startsWith("on")) n.addEventListener(k.slice(2), v);
    else n.setAttribute(k, v === true ? "" : v);
  }
  for (const k of kids.flat()) {
    if (k === null || k === undefined || k === false) continue;
    n.append(k instanceof Node ? k : document.createTextNode(String(k)));
  }
  return n;
}

const SVG_NS = "http://www.w3.org/2000/svg";
function svg(tag, attrs, ...kids) {
  const n = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs || {})) n.setAttribute(k, v);
  for (const k of kids) n.append(k);
  return n;
}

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
function uptime(s) {
  const d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600), m = Math.floor((s % 3600) / 60);
  return d > 0 ? `${d}d ${h}h` : h > 0 ? `${h}h ${m}m` : `${m}m`;
}

// ── actions ───────────────────────────────────────────────────────────────

function open(id) {
  invoke("open", { id }).catch((e) => console.error("open", e));
}

// ── drawing ───────────────────────────────────────────────────────────────

function drawNav(s) {
  const nav = document.getElementById("nav");
  nav.replaceChildren();
  s.nav.forEach((item, i) => {
    if (i === 2) nav.append(el("div", { class: "nav-sep", role: "separator" }));
    nav.append(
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
}

function label(s, id) {
  const item = s.nav.find((n) => n.id === id);
  return item ? item.label : id;
}

function drawCrumbs(s) {
  const c = document.getElementById("crumbs");
  c.replaceChildren();
  if (s.open === "board") {
    c.append(el("span", { class: "here" }, "Board"));
  } else {
    c.append(
      el("button", { type: "button", title: "Back to the board", onclick: () => open("board") }, "Board"),
      el("span", { "aria-hidden": "true" }, "/"),
      el("span", { class: "here" }, label(s, s.open)),
    );
  }
}

function drawFrame(s) {
  document.getElementById("host-name").textContent = s.host.name || "this machine";
  const dot = document.getElementById("conn-dot");
  dot.className = "dot " + (s.ready ? "dot-good" : "dot-warn");
  document.getElementById("conn-text").textContent = s.ready
    ? `${s.connection} · ${s.model}`
    : "no model connected";
  document.getElementById("observer").textContent = s.observer_alive
    ? "reeved is watching"
    : "reeved isn't running";
  const sp = s.spend;
  document.getElementById("spend-chip").textContent = `${usd(sp.today_usd)} today · ${usd(sp.month_usd)} month`;
  document.getElementById("spend-chip").onclick = () => open("spend");
  document.getElementById("yolo-pill").hidden = !s.yolo;
}

function spark(points) {
  const w = 240, h = 56;
  const g = svg("svg", { class: "spark", viewBox: `0 0 ${w} ${h}`, preserveAspectRatio: "none", "aria-hidden": "true" });
  if (points.length < 2) return g;
  const step = w / (points.length - 1);
  const xy = points.map((p, i) => [i * step, h - 2 - (Math.min(100, Math.max(0, p)) / 100) * (h - 4)]);
  const line = xy.map(([x, y], i) => `${i ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)}`).join("");
  g.append(svg("path", { class: "area", d: `${line}L${w},${h}L0,${h}Z` }), svg("path", { class: "line", d: line }));
  return g;
}

function meter(used, cap) {
  if (!cap) return null;
  const pct = Math.min(100, (used / cap) * 100);
  const bar = el("span", { class: pct >= 80 ? "warn" : null });
  bar.style.width = pct.toFixed(1) + "%";
  return el("div", { class: "meter", role: "meter", "aria-valuemin": "0", "aria-valuemax": String(cap), "aria-valuenow": String(used) }, bar);
}

function tile(id, title, meta, ...body) {
  return el(
    "button",
    { type: "button", class: "tile", onclick: () => open(id), title: `Open ${title}` },
    el("div", { class: "tile-head" }, el("span", { class: "tile-title" }, title), meta),
    ...body,
  );
}

function drawBoard(s) {
  const v = s.vitals;
  const cpu = v.cpu_pct === null ? "…" : Math.round(v.cpu_pct) + "%";
  const tiles = [
    tile(
      "health",
      "Health",
      el("span", { class: "tile-sub" }, "live"),
      el("div", { class: "tile-big" }, cpu, el("span", { class: "tile-sub" }, "  CPU")),
      spark(s.cpu_hist),
      el("div", { class: "tile-sub" }, `${gib(v.mem_used)} of ${gib(v.mem_total)} memory · up ${uptime(v.uptime_secs)}`),
    ),
    tile(
      "spend",
      "Spend",
      el("span", { class: "tile-sub" }, "today"),
      el("div", { class: "tile-big" }, usd(s.spend.today_usd)),
      meter(s.spend.today_usd, s.spend.daily_cap),
      el("div", { class: "tile-sub" }, `${usd(s.spend.month_usd)} this month` + (s.spend.monthly_cap ? ` of ${usd(s.spend.monthly_cap)}` : "")),
    ),
  ];
  for (const item of s.nav.slice(2)) {
    if (item.id === "health" || item.id === "spend") continue;
    tiles.push(
      tile(
        item.id,
        item.label,
        item.badge ? el("span", { class: "badge" + (item.alert ? " badge-alert" : "") }, item.badge) : null,
        el("div", { class: "tile-sub" }, item.badge ? "" : "Nothing new."),
      ),
    );
  }
  return el(
    "div",
    {},
    el("div", { class: "tile-sub machine" }, `${s.host.os} · kernel ${s.host.kernel} · ${s.host.cpus} CPUs`),
    el("div", { class: "tiles" }, tiles),
  );
}

function drawSoon(s) {
  return el(
    "div",
    { class: "soon" },
    el("h2", {}, label(s, s.open)),
    el("p", {}, "This area isn't in the window yet; it comes in the next updates. The TUI (reeve in a terminal) has it today."),
  );
}

function draw(s) {
  const blocked = document.getElementById("blocked");
  if (s.blocked) {
    document.getElementById("blocked-why").textContent = s.blocked;
    blocked.hidden = false;
    document.getElementById("app").hidden = true;
    return;
  }
  blocked.hidden = true;
  document.getElementById("app").hidden = false;
  drawNav(s);
  drawCrumbs(s);
  drawFrame(s);
  document.getElementById("content").replaceChildren(s.open === "board" ? drawBoard(s) : drawSoon(s));
}

// Listen first, then ask: the answer is a "state" event.
tauri.event.listen("state", (e) => draw(e.payload)).then(() => invoke("hello"));
