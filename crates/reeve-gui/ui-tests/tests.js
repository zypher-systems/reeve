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
    const tool = { tool: "shell", tier: "T0", summary: "journalctl -b", status: "ok", result: "exit 0", diff: null, id: "call-7", more: "Show full output", rows_note: null, seq: 3, undoable: false, approved_by: null };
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
