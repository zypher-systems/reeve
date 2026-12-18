#!/bin/sh
# A smoke run of the real window: start reeve-gui on a new, empty Reeve home
# (no model, no reeved), open every area in turn the way the tray and the
# applications menu do (`reeve-gui --open <area>` hands the open window a
# `show` request), and fail on any error on the page's console, an area
# the page never showed, or a window that didn't open where its
# settings.toml remembered it (exact on the Xvfb it starts, which has no
# window manager to move it).
#
#   cargo build -p reeve-gui
#   crates/reeve-gui/ui-tests/smoke.sh target/debug/reeve-gui
#
# REEVE_GUI_SMOKE=1 has the window write its console to stdout and say when
# the page shows each area (src/smoke.rs). It needs a display: with none, it
# starts Xvfb on :98 (and stops it). Everything it writes is in a temporary
# folder, removed at the end; the window is stopped by its PID.
set -eu
gui=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
areas="board chat needs health findings activity spend changed orders memory settings"
tmp=$(mktemp -d)
log=$tmp/window.log
xvfb= pid=
cleanup() {
  [ -n "$pid" ] && kill "$pid" 2>/dev/null
  [ -n "$xvfb" ] && kill "$xvfb" 2>/dev/null
  rm -rf "$tmp"
}
trap cleanup EXIT
if [ -z "${DISPLAY:-}" ]; then
  Xvfb :98 -screen 0 1440x900x24 >/dev/null 2>&1 &
  xvfb=$!
  export DISPLAY=:98
  sleep 1
fi
mkdir -m 700 "$tmp/home" "$tmp/run"
# A window remembered from an earlier start (#34): it opens there, at that
# size, inside the 1440x900 screen.
cat >"$tmp/home/settings.toml" <<'TOML'
[ui.window]
width = 1100
height = 700
x = 120
y = 80
TOML
export REEVE_HOME="$tmp/home" XDG_RUNTIME_DIR="$tmp/run" WEBKIT_DISABLE_DMABUF_RENDERER=1
# The page's console goes to WebKit's stdout; stdbuf keeps it line by line
# (the web process inherits it), so each answer can be waited for.
REEVE_GUI_SMOKE=1 stdbuf -oL -eL "$gui" >"$log" 2>&1 &
pid=$!

fail() {
  echo "smoke: $*"
  echo "---- the window's output ----"
  cat "$log"
  exit 1
}

# The window answers `show` once Reeve has started behind it. Until then a
# second reeve-gui would open a window of its own, so nothing is asked.
i=0
until ls "$tmp/run/reeve/"window-*.sock >/dev/null 2>&1; do
  kill -0 "$pid" 2>/dev/null || fail "the window exited"
  i=$((i + 1))
  [ "$i" -le 300 ] || fail "the window never answered (30 s)"
  sleep 0.1
done

# Ask for an area and wait for the page's answer: 0 shown, 1 not.
show() {
  before=$(grep -c 'REEVE_SMOKE ' "$log" || true)
  "$gui" --open "$1" || return 1
  i=0
  while [ "$(grep -c 'REEVE_SMOKE ' "$log" || true)" -le "$before" ]; do
    kill -0 "$pid" 2>/dev/null || fail "the window exited showing $1"
    i=$((i + 1))
    [ "$i" -le 150 ] || return 1
    sleep 0.1
  done
  grep 'REEVE_SMOKE ' "$log" | tail -n 1 | grep -q "REEVE_SMOKE shown {\"want\":\"$1\",\"open\":\"$1\""
}

# The page may still be loading when the socket opens: the first area is
# asked again until the page answers.
n=0
until show board; do
  n=$((n + 1))
  [ "$n" -lt 5 ] || fail "the page never showed the board"
done
for a in $areas; do
  show "$a" || fail "the page didn't show $a"
done
sleep 1
kill -0 "$pid" 2>/dev/null || fail "the window exited"

grep 'REEVE_SMOKE shown' "$log" | sed 's/^.*REEVE_SMOKE /  /'
grep -q 'REEVE_WINDOW {"height":700,"width":1100,"x":120,"y":80}' "$log" \
  || fail "the window didn't open where settings.toml remembered it"
grep 'REEVE_WINDOW' "$log" | sed 's/^/  /'
# WebKit's console lines: "<url>:<line>:<col>: CONSOLE [<source>] <level>
# <message>". console.error has no source; an uncaught exception is JS, a
# blocked load SECURITY or NETWORK. Any error fails the run.
if grep -E 'CONSOLE ([A-Z-]+ )?ERROR ' "$log"; then
  fail "errors on the page's console"
fi
grep -q 'CONSOLE ' "$log" || fail "nothing from the page's console: is REEVE_GUI_SMOKE working?"
echo "smoke: $(echo "$areas" | wc -w) areas shown, no console errors"
