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
  return { id, tool: "pkg_install", summary: "install htop", tier: "T2", tier_means: "changes the system", reasons: ["installs a package"], sudo: true, why: null, command: "dnf install htop", paths: [], preview: null, details: [], undoable: true, floor: false, allow_change: null, allow_turn: true, allow_session: "" };
}
const sys = (text, no_model) => ({ who: "system", text, at: "10:00", tool: null, usd: null, no_model: !!no_model });

const tests = {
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
};

window.addEventListener("load", async () => {
  await sleep(100);
  for (const [name, t] of Object.entries(tests)) {
    try { await t(); results.push([name, "ok"]); }
    catch (e) { results.push([name, "FAIL " + String(e.message).replace(/\s+/g, " ")]); }
  }
  const fails = results.filter((r) => r[1] !== "ok").length;
  document.title = "DONE " + fails + " " + results.map((r) => r[0] + " -> " + r[1].slice(0, 200)).join(" || ");
});
