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
