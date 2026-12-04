#!/bin/sh
# Package a built reeve-gui: packaging/dist-gui.sh <target> [out-dir]
#
# Expects target/<target>/release/reeve-gui (a glibc build: the window links
# webkit2gtk). Writes <out>/reeve-gui-<target>.tar.gz (binary, desktop entry,
# icon, the tray icon's unit and drop-in, licence, third-party notices) and its .sha256, and leaves the notices
# in <out>/third-party-gui for the RPM and .deb built next. install.sh --gui
# installs from this archive.
set -eu

target="${1:?usage: packaging/dist-gui.sh <target> [out-dir]}"
out="${2:-dist}"
root=$(cd "$(dirname "$0")/.." && pwd)
bin="$root/target/$target/release/reeve-gui"
[ -x "$bin" ] || { echo "dist-gui: no binary at $bin (cargo build --release --locked -p reeve-gui --target $target)" >&2; exit 1; }

name="reeve-gui-$target"
stage="$out/$name"
rm -rf "$stage"
mkdir -p "$stage"
cp "$bin" "$stage/reeve-gui"
cp "$root/packaging/desktop/systems.zypher.reeve.desktop" "$root/packaging/desktop/systems.zypher.reeve.png" "$root/LICENSE" "$stage/"
# The tray icon's unit, and the drop-in that has reeved start it.
cp "$root/packaging/systemd/reeve-tray.service" "$root/packaging/systemd/reeved.service.d/tray.conf" "$stage/"
chmod 755 "$stage/reeve-gui"
(cd "$root" && python3 packaging/third_party.py "$out/third-party-gui" reeve-gui)
cp -R "$out/third-party-gui" "$stage/third-party"
tar -C "$out" -czf "$out/$name.tar.gz" "$name"
rm -rf "$stage"
cd "$out"
if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$name.tar.gz" > "$name.tar.gz.sha256"
else
    shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256"
fi
echo "dist-gui: $out/$name.tar.gz"
