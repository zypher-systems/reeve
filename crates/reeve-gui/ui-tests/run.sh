#!/bin/sh
# The window page's tests (tests.js) against the real ui/*.js in WebKitGTK.
#
#   cargo build -p reeve-gui --example wkharness
#   crates/reeve-gui/ui-tests/run.sh target/debug/examples/wkharness [UI_DIR]
#
# It needs a display: with none, it starts Xvfb on :99 (and stops it).
# EXPECT_RATIO=2 (run with GDK_SCALE=2) also checks the page sees that
# display scale. Prints the results; exits non-zero on any failure.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
harness=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
ui=$(cd "${2:-$here/../ui}" && pwd)
out=$(mktemp -d)
xvfb=
cleanup() { [ -n "$xvfb" ] && kill "$xvfb" 2>/dev/null; rm -rf "$out"; }
trap cleanup EXIT
if [ -z "${DISPLAY:-}" ]; then
  Xvfb :99 -screen 0 1280x900x24 >/dev/null 2>&1 &
  xvfb=$!
  export DISPLAY=:99
  sleep 1
fi
export WEBKIT_DISABLE_DMABUF_RENDERER=1
python3 "$here/mkpage.py" "$ui" "$out/page.html"
result=$("$harness" "file://$out/page.html#ratio=${EXPECT_RATIO:-}" 2>&1 | grep -E '^(DONE|TIMEOUT)' || true)
echo "$result" | sed 's/ || /\n  /g'
case "$result" in
  "DONE 0 "*) exit 0 ;;
  *) exit 1 ;;
esac
