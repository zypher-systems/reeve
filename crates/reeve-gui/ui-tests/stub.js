// Tauri's bridge as the page uses it, with the window calls recorded, and
// document click listeners counted (added minus removed).
window.__calls = [];
window.__win = [];
window.__max = false;
window.__onResized = [];
window.__docClicks = 0;
(function () {
  const add = Document.prototype.addEventListener, rem = Document.prototype.removeEventListener;
  Document.prototype.addEventListener = function (t, f, o) { if (this === document && t === "click") window.__docClicks++; return add.call(this, t, f, o); };
  Document.prototype.removeEventListener = function (t, f, o) { if (this === document && t === "click") window.__docClicks--; return rem.call(this, t, f, o); };
})();
const __w = {
  minimize() { __win.push(["minimize"]); }, toggleMaximize() { __win.push(["toggleMaximize"]); }, close() { __win.push(["close"]); },
  startResizeDragging(d) { __win.push(["startResizeDragging", d]); return Promise.resolve(); },
  isMaximized() { return Promise.resolve(window.__max); },
  onResized(f) { window.__onResized.push(f); return Promise.resolve(() => {}); },
};
window.__TAURI__ = {
  // `__answers[cmd]`: what a command answers (else nothing).
  core: { invoke: (cmd, args) => { window.__calls.push({ cmd, args: JSON.parse(JSON.stringify(args || {})) }); return Promise.resolve((window.__answers || {})[cmd]); } },
  event: { listen: () => Promise.resolve(() => {}) },
  window: { getCurrentWindow: () => __w },
};
