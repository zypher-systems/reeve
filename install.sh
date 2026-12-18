#!/bin/sh
# Install Reeve (the `reeve` binary and the `reeved` observer service) from
# its releases on codevault. On an x86_64 desktop it installs Reeve's window
# (reeve-gui) and its tray icon too; anywhere else (a server, an SSH session,
# a release without the window) the terminal only, and it says why.
#
#   curl -fsSL https://codevault.sh/zypher-systems/Reeve/raw/main/install.sh | sh
#
# Options:
#   --user          install for you only: ~/.local/bin and ~/.local/share/systemd/user
#                   (default: /usr/local, using sudo to copy files)
#   --prefix DIR    install under DIR (bin/ and, for /usr/local, lib/systemd/user/)
#   --version TAG   a release like v0.1.0 (default: the latest)
#   --no-service    don't install the reeved unit
#   --no-start      install the unit, but don't enable or start it
#   --from FILE     install from a downloaded reeve-<target>.tar.gz (skips the download)
#   --gui           install the window and its tray icon even without a desktop
#                   session here (x86_64; the window needs webkit2gtk 4.1)
#   --no-gui        the terminal only, even on a desktop
#   --gui-from FILE install the window from a downloaded reeve-gui-<target>.tar.gz
#   --uninstall     stop reeved and remove what this script installed, the window
#                   too (keeps ~/.reeve)
#
# Environment: REEVE_VERSION, REEVE_DOWNLOAD_URL (a mirror of the release files).
#
# The release's SHA256SUMS must carry a signature (SHA256SUMS.sig) made with
# Reeve's release key, pinned below, and every download is checked against
# those sums before anything is installed. Releases before 0.8.0 aren't
# signed: to install one, use that release's own install.sh. The default
# system install matters: `sudo reeve root` runs the binary as root to edit
# root-owned files, so it should live somewhere only root can write.

set -eu

HOME_URL="https://codevault.sh/zypher-systems/Reeve"
MARK="Reeve observer"
# The public half of the release key (release/reeve-release.pub.pem).
RELEASE_KEY='-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEA8St8UQSfn0WcPWATAZbb+2TPahk2nDLTbqw9zFXMgMY=
-----END PUBLIC KEY-----'

say() { printf '%s\n' "$*"; }
warn() { printf 'reeve install: %s\n' "$*" >&2; }
die() { printf 'reeve install: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "needs $1"; }
# $1 as one word for sh to read back: in single quotes, each ' as '\''.
# The `.` keeps a trailing newline from `$( )`.
sh_quote() {
    _q=$(printf '%s.' "$1" | sed "s/'/'\\\\''/g")
    printf "'%s'" "${_q%.}"
}
# A line of file $1 starts with the text $2. Text, not a pattern: a bindir
# can hold . [ * and the like, which grep would read as wildcards.
line_starts() {
    while IFS= read -r l || [ -n "$l" ]; do
        case "$l" in "$2"*) return 0 ;; esac
    done < "$1"
    return 1
}

# $1 as one word of a systemd unit's ExecStart= line, the way `reeve daemon
# install` writes it: in double quotes, with % doubled so it isn't read as
# a specifier. systemd refuses a command's path holding a quote, a
# backslash or a glob character (* ? [), and no unit line can hold a
# control character, so those fail rather than write a unit that won't load.
systemd_quote() {
    case "$1" in
        *[\"\'\\*?[]* | *[[:cntrl:]]*) return 1 ;;
    esac
    printf '"%s"' "$(printf '%s.' "$1" | sed 's/%/%%/g' | sed '$ s/\.$//')"
}
# $1 as the program of a desktop entry's Exec= line: in double quotes, with
# " ` $ and \ escaped, and each \ doubled again for the entry's own string
# escapes. A % fails: GLib looks for the program before it reads %% as %,
# so no entry can run a program whose path holds one (GLib 2.90); nor can
# an entry hold a control character.
desktop_quote() {
    case "$1" in *%* | *[[:cntrl:]]*) return 1 ;; esac
    printf '"%s"' "$(printf '%s.' "$1" | sed -e 's/\\/\\\\\\\\/g' -e 's/["`$]/\\\\&/g' | sed '$ s/\.$//')"
}
# Copy file $1 to $2 with every line starting $3 replaced by the line $4.
# Text, not a sed replacement: a bindir can hold | & and the like.
replace_line() {
    while IFS= read -r l || [ -n "$l" ]; do
        case "$l" in
            "$3"*) printf '%s\n' "$4" ;;
            *) printf '%s\n' "$l" ;;
        esac
    done < "$1" > "$2"
}

mode=system
prefix=""
version="${REEVE_VERSION:-}"
service=1
start=1
from=""
prefix_flag=""
gui=""   # 1: --gui, 0: --no-gui, empty: decided below
gui_from=""
uninstall=0
while [ $# -gt 0 ]; do
    case "$1" in
        --user) mode=user ;;
        --prefix) prefix="${2:?--prefix needs a directory}"; prefix_flag=" --prefix $(sh_quote "$prefix")"; shift ;;
        --version) version="${2:?--version needs a tag}"; shift ;;
        --no-service) service=0 ;;
        --no-start) start=0 ;;
        --from) from="${2:?--from needs a file}"; shift ;;
        --gui) gui=1 ;;
        --no-gui) gui=0 ;;
        --gui-from) gui=1; gui_from="${2:?--gui-from needs a file}"; shift ;;
        --uninstall) uninstall=1 ;;
        -h | --help) sed -n '2,31p' "$0" 2>/dev/null | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "unknown option $1 (see --help)" ;;
    esac
    shift
done

[ "$(uname -s)" = Linux ] || die "Reeve manages Linux systems; this is $(uname -s)"

if [ -z "$prefix" ]; then
    if [ "$mode" = user ]; then prefix="$HOME/.local"; else prefix=/usr/local; fi
fi
bindir="$prefix/bin"
if [ "$mode" = user ]; then
    unitdir="${XDG_DATA_HOME:-$HOME/.local/share}/systemd/user"
elif [ "$prefix" = /usr/local ] || [ "$prefix" = /usr ]; then
    unitdir="$prefix/lib/systemd/user"
else
    unitdir=/etc/systemd/user
fi
# The window's desktop entry and icon, where desktops look for them.
if [ "$mode" = user ]; then
    sharedir="${XDG_DATA_HOME:-$HOME/.local/share}"
else
    sharedir="$prefix/share"
fi
appfile="$sharedir/applications/systems.zypher.reeve.desktop"
iconfile="$sharedir/icons/hicolor/512x512/apps/systems.zypher.reeve.png"

# Run as root only for the copies that need it.
as_root() {
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    elif [ "$mode" = user ]; then
        "$@"
    else
        need sudo
        sudo "$@"
    fi
}

# systemctl --user must run as the person, not root.
user_systemd() {
    [ "$(id -u)" -ne 0 ] && systemctl --user show-environment >/dev/null 2>&1
}

# The binaries as the units and the desktop entry name them; empty when no
# unit could run them from this bindir.
reeve_q=$(systemd_quote "$bindir/reeve") || reeve_q=""
gui_q=$(systemd_quote "$bindir/reeve-gui") || gui_q=""
entry_q=$(desktop_quote "$bindir/reeve-gui") || entry_q=""

if [ "$uninstall" -eq 1 ]; then
    # Stop reeved only when it runs the copy being removed: another install's
    # observer (a system one, say, during a --user uninstall) keeps running.
    if user_systemd && systemctl --user show reeved.service -p ExecStart 2>/dev/null | grep -qF "path=$bindir/reeve "; then
        systemctl --user disable --now reeved.service >/dev/null 2>&1 || true
    fi
    for d in "$unitdir" /usr/local/lib/systemd/user /etc/systemd/user "${XDG_DATA_HOME:-$HOME/.local/share}/systemd/user" "$HOME/.config/systemd/user"; do
        f="$d/reeved.service"
        # Only the unit for the copy being removed: another install's (a
        # system one during a --user uninstall, or the reverse) stays.
        if [ -f "$f" ] && grep -qF "$MARK" "$f" && { line_starts "$f" "ExecStart=$bindir/reeve " || { [ -n "$reeve_q" ] && line_starts "$f" "ExecStart=$reeve_q "; }; }; then
            case "$f" in
                "$HOME"/*) rm -f "$f" ;;
                *) as_root rm -f "$f" ;;
            esac
            say "removed $f"
        fi
    done
    # The tray icon's unit and drop-in, where they run this bindir's window.
    for d in "$unitdir" /usr/local/lib/systemd/user /etc/systemd/user "${XDG_DATA_HOME:-$HOME/.local/share}/systemd/user"; do
        f="$d/reeve-tray.service"
        if [ -f "$f" ] && { grep -qF "ExecStart=$bindir/reeve-gui tray" "$f" || { [ -n "$gui_q" ] && line_starts "$f" "ExecStart=$gui_q "; }; }; then
            user_systemd && systemctl --user stop reeve-tray.service >/dev/null 2>&1 || true
            for t in "$f" "$d/reeved.service.d/tray.conf"; do
                [ -f "$t" ] || continue
                case "$t" in "$HOME"/*) rm -f "$t" ;; *) as_root rm -f "$t" ;; esac
                say "removed $t"
            done
            case "$d" in "$HOME"/*) rmdir "$d/reeved.service.d" 2>/dev/null || true ;; *) as_root rmdir "$d/reeved.service.d" 2>/dev/null || true ;; esac
        fi
    done
    # The window, where this script put it: its entry runs this bindir's copy.
    if [ -f "$appfile" ] && { grep -qxF "Exec=$bindir/reeve-gui" "$appfile" || { [ -n "$entry_q" ] && grep -qxF "Exec=$entry_q" "$appfile"; }; }; then
        for f in "$appfile" "$iconfile"; do
            [ -f "$f" ] || continue
            case "$f" in "$HOME"/*) rm -f "$f" ;; *) as_root rm -f "$f" ;; esac
            say "removed $f"
        done
    fi
    for b in reeve-gui reeve; do
        if [ -f "$bindir/$b" ]; then
            case "$bindir" in "$HOME"/*) rm -f "$bindir/$b" ;; *) as_root rm -f "$bindir/$b" ;; esac
            say "removed $bindir/$b"
        fi
    done
    user_systemd && systemctl --user daemon-reload || true
    say "Reeve is uninstalled. Your settings, keys, receipts, and memory are still in ~/.reeve; remove that folder to forget everything."
    exit 0
fi

# A unit that can't run the binary is refused before anything is installed.
if [ "$service" -eq 1 ] && [ -z "$reeve_q" ]; then
    die "systemd can't run a command from $bindir (it refuses quotes, backslashes, * ? [ and control characters in a command's path): choose another --prefix, or install with --no-service"
fi

need tar
need mkdir
need uname
case "$(uname -m)" in
    x86_64 | amd64) cpu=x86_64 ;;
    aarch64 | arm64) cpu=aarch64 ;;
    *) die "no prebuilt binary for $(uname -m) yet; build from source: cargo install --git $HOME_URL reeve-cli" ;;
esac
target="$cpu-unknown-linux-musl"
asset="reeve-$target.tar.gz"
# Releases after 0.9.1 are built for x86_64 only; 0.9.1 is the last with an
# aarch64 build, which --version or a mirror can still reach.
if [ "$cpu" != x86_64 ] && [ -z "$from" ] && [ -z "${REEVE_DOWNLOAD_URL:-}" ] && [ -z "$version" ]; then
    die "releases are built for x86_64 only; build from source: cargo install --git $HOME_URL reeve-cli (or --version v0.9.1, the last release with an aarch64 build)"
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

# SHA256SUMS.sig is the ed25519 signature over SHA256SUMS, base64. OpenSSL
# 1.1.1 or newer knows ed25519.
check_signature() {
    need openssl
    printf '%s\n' "$RELEASE_KEY" > "$tmp/release-key.pem"
    tr -d '\r\n' < "$tmp/SHA256SUMS.sig" > "$tmp/signature.b64"
    openssl base64 -d -A -in "$tmp/signature.b64" -out "$tmp/signature.bin" 2>/dev/null \
        || die "the release's signature isn't readable; refusing to install"
    openssl pkeyutl -verify -pubin -inkey "$tmp/release-key.pem" -rawin \
        -in "$tmp/SHA256SUMS" -sigfile "$tmp/signature.bin" >/dev/null 2>&1 \
        || die "the release's signature doesn't match Reeve's release key; refusing to install"
    say "signature ok"
}

if [ -n "$from" ]; then
    [ -f "$from" ] || die "no such file $from"
    cp "$from" "$tmp/$asset"
    sums="$(dirname "$from")/SHA256SUMS"
    [ -f "$sums" ] || sums="$from.sha256"
    if [ -f "$sums" ]; then
        cp "$sums" "$tmp/SHA256SUMS"
        if [ -f "$sums.sig" ]; then
            cp "$sums.sig" "$tmp/SHA256SUMS.sig"
            check_signature
        else
            warn "no SHA256SUMS.sig next to $from; the checksums aren't signed"
        fi
    else
        warn "no SHA256SUMS next to $from; not verified"
    fi
else
    if command -v curl >/dev/null 2>&1; then
        fetch() { curl -fsSL "$1" -o "$2"; }
    elif command -v wget >/dev/null 2>&1; then
        fetch() { wget -q "$1" -O "$2"; }
    else
        die "needs curl or wget"
    fi
    if [ -n "${REEVE_DOWNLOAD_URL:-}" ]; then
        base="$REEVE_DOWNLOAD_URL"
    elif [ -n "$version" ]; then
        base="$HOME_URL/releases/download/$version"
    else
        base="$HOME_URL/releases/latest/download"
    fi
    say "downloading $asset ${version:-(latest)}"
    fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS" || die "couldn't download the checksums; refusing to install unverified"
    fetch "$base/SHA256SUMS.sig" "$tmp/SHA256SUMS.sig" || die "this release has no signature (releases before 0.8.0 aren't signed; use that release's own install.sh); refusing to install"
    check_signature
fi

# The window: asked for (--gui), refused (--no-gui), or decided here, all
# before downloading anything else (#27). What the release holds comes from
# its signed sums, or for --from from the files beside it.
gui_target="$cpu-unknown-linux-gnu"
gui_asset="reeve-gui-$gui_target.tar.gz"
# Not `$( [ … ] && printf … )`: under set -e a false test there would end
# the script.
if [ "$mode" = user ]; then user_flag=" --user"; else user_flag=""; fi
gui_cmd="curl -fsSL $HOME_URL/raw/main/install.sh | sh -s --$user_flag$prefix_flag --gui"
release_has_window() {
    if [ -n "$gui_from" ]; then
        return 0
    elif [ -n "$from" ] && [ ! -f "$tmp/SHA256SUMS" ]; then
        [ -f "$(dirname "$from")/$gui_asset" ]
    else
        [ -f "$tmp/SHA256SUMS" ] && grep -q " \*\{0,1\}$gui_asset\$" "$tmp/SHA256SUMS"
    fi
}
# The release, by its source tarball in the sums (reeve-0.9.1.tar.gz).
release_name() {
    n=""
    [ -f "$tmp/SHA256SUMS" ] && n=$(sed -n 's/.* \*\{0,1\}reeve-\([0-9][0-9.]*\)\.tar\.gz$/\1/p' "$tmp/SHA256SUMS" | head -n 1)
    if [ -n "$n" ]; then printf 'Reeve %s' "$n"; elif [ -n "$version" ]; then printf 'Reeve %s' "$version"; else printf 'this release'; fi
}
# A desktop session to show the window in.
desktop_session() {
    if [ -n "${WAYLAND_DISPLAY:-}" ] || [ -n "${DISPLAY:-}" ]; then return 0; fi
    case "${XDG_SESSION_TYPE:-}" in wayland | x11) return 0 ;; esac
    return 1
}
if [ "$gui" = 1 ]; then
    [ "$cpu" = x86_64 ] || die "Reeve's window is built for x86_64 only"
    release_has_window || die "$(release_name) has no window: it first came in Reeve 0.14.0. Run this without --gui for the terminal only, or pass --version v0.14.0 (or later) for the window."
elif [ -z "$gui" ]; then
    why=""
    if [ -x "$bindir/reeve-gui" ]; then
        # An update keeps the window it has.
        release_has_window || why="$(release_name) has no window (it came in 0.14.0); the one installed stays as it is"
    elif [ -x "$bindir/reeve" ]; then
        # An update keeps an install without the window as it is.
        why="it's an update of an install without the window"
    elif [ "$cpu" != x86_64 ]; then
        why="the window is built for x86_64 only"
    elif ! desktop_session; then
        why="there's no desktop session here (no WAYLAND_DISPLAY or DISPLAY)"
    elif ! release_has_window; then
        why="$(release_name) has no window (it came in 0.14.0)"
    fi
    # Like every other reason here, a bindir no menu entry can start falls
    # back to the terminal only; only an explicit --gui stops the install.
    if [ -z "$why" ] && [ -z "$entry_q" ]; then
        why="the applications menu can't start a program from $bindir (it can't hold a % or a control character)"
        if [ -x "$bindir/reeve-gui" ]; then why="$why; the window installed stays as it is"; fi
    fi
    if [ -z "$why" ]; then
        gui=1
    else
        gui=0
        say "installing the terminal only: $why"
        if [ "$cpu" = x86_64 ] && [ -n "$entry_q" ]; then say "  to add the window later: $gui_cmd"; fi
    fi
fi
if [ "$gui" -eq 1 ] && [ -z "$entry_q" ]; then
    die "the applications menu can't start a program from $bindir (it can't hold a % or a control character): choose another --prefix, or install with --no-gui"
fi
if [ "$gui" -eq 1 ] && command -v ldconfig >/dev/null 2>&1 && ! ldconfig -p 2>/dev/null | grep -q libwebkit2gtk-4.1; then
    warn "the window needs webkit2gtk 4.1 to start; install webkit2gtk4.1 (Fedora), libwebkit2gtk-4.1-0 (Debian, Ubuntu) or webkit2gtk-4.1 (Arch)"
fi

if [ -z "$from" ]; then
    fetch "$base/$asset" "$tmp/$asset" || die "couldn't download $base/$asset"
fi

# $tmp/<name> against the release's SHA256SUMS, when there is one.
check_sum() {
    [ -f "$tmp/SHA256SUMS" ] || return 0
    expected=$(grep " \*\{0,1\}$1\$" "$tmp/SHA256SUMS" | awk '{print $1}' | head -n 1)
    [ -n "$expected" ] || die "$1 isn't listed in SHA256SUMS"
    if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum "$tmp/$1" | awk '{print $1}')
    else
        need shasum
        actual=$(shasum -a 256 "$tmp/$1" | awk '{print $1}')
    fi
    [ "$expected" = "$actual" ] || die "checksum mismatch for $1: expected $expected, got $actual"
    say "checksum ok ($1)"
}
check_sum "$asset"

# The window's archive, checked against the same signed sums, before
# anything is installed.
if [ "$gui" -eq 1 ]; then
    if [ -n "$gui_from" ]; then
        [ -f "$gui_from" ] || die "no such file $gui_from"
        cp "$gui_from" "$tmp/$gui_asset"
        [ -f "$tmp/SHA256SUMS" ] || warn "no SHA256SUMS for $gui_from; not verified"
    elif [ -n "$from" ]; then
        g="$(dirname "$from")/$gui_asset"
        [ -f "$g" ] || die "no $gui_asset next to $from (give it with --gui-from)"
        cp "$g" "$tmp/$gui_asset"
    else
        say "downloading $gui_asset"
        fetch "$base/$gui_asset" "$tmp/$gui_asset" || die "couldn't download $base/$gui_asset"
    fi
    check_sum "$gui_asset"
fi

tar -C "$tmp" -xzf "$tmp/$asset"
src="$tmp/reeve-$target"
[ -x "$src/reeve" ] || die "the archive has no reeve binary"

# An existing copy makes this an update (`reeve update` runs this script too).
old=""
if [ -x "$bindir/reeve" ]; then
    old=$("$bindir/reeve" --version 2>/dev/null | awk '{print $NF}') || old=""
fi
as_root mkdir -p "$bindir"
as_root install -m 755 "$src/reeve" "$bindir/reeve"
new=$("$bindir/reeve" --version 2>/dev/null | awk '{print $NF}') || new="?"
if [ -n "$old" ]; then
    say "updated $bindir/reeve ($old → $new)"
else
    say "installed $bindir/reeve (reeve $new)"
fi

if [ "$service" -eq 1 ]; then
    replace_line "$src/reeved.service" "$tmp/reeved.service" "ExecStart=" "ExecStart=$reeve_q \"daemon\" \"run\""
    as_root mkdir -p "$unitdir"
    as_root install -m 644 "$tmp/reeved.service" "$unitdir/reeved.service"
    say "installed $unitdir/reeved.service"
    if [ "$start" -eq 1 ]; then
        if user_systemd; then
            systemctl --user daemon-reload
            # An update: the running observer is still the old binary.
            if systemctl --user is-active --quiet reeved.service; then
                systemctl --user restart reeved.service && say "reeved restarted on the new version"
            elif systemctl --user enable --now reeved.service >/dev/null 2>&1; then
                say "reeved is running (systemctl --user status reeved)"
            else
                warn "couldn't start reeved; check: systemctl --user status reeved"
            fi
        else
            say "start the observer as yourself (not root): systemctl --user enable --now reeved"
        fi
    fi
fi

if [ "$gui" -eq 1 ]; then
    tar -C "$tmp" -xzf "$tmp/$gui_asset"
    gsrc="$tmp/reeve-gui-$gui_target"
    [ -x "$gsrc/reeve-gui" ] || die "the window's archive has no reeve-gui binary"
    as_root install -m 755 "$gsrc/reeve-gui" "$bindir/reeve-gui"
    replace_line "$gsrc/systems.zypher.reeve.desktop" "$tmp/reeve.desktop" "Exec=" "Exec=$entry_q"
    as_root mkdir -p "$(dirname "$appfile")" "$(dirname "$iconfile")"
    as_root install -m 644 "$tmp/reeve.desktop" "$appfile"
    as_root install -m 644 "$gsrc/systems.zypher.reeve.png" "$iconfile"
    say "installed $bindir/reeve-gui, with Reeve in your applications menu"
    # The tray icon: a unit that's part of reeved's, and the drop-in that
    # has reeved start it. Older archives (before 0.15.0) have neither.
    if [ "$service" -eq 1 ] && [ -f "$gsrc/reeve-tray.service" ] && [ -f "$gsrc/tray.conf" ]; then
        replace_line "$gsrc/reeve-tray.service" "$tmp/reeve-tray.service" "ExecStart=" "ExecStart=$gui_q \"tray\""
        as_root mkdir -p "$unitdir/reeved.service.d"
        as_root install -m 644 "$tmp/reeve-tray.service" "$unitdir/reeve-tray.service"
        as_root install -m 644 "$gsrc/tray.conf" "$unitdir/reeved.service.d/tray.conf"
        say "installed $unitdir/reeve-tray.service (Reeve's tray icon, shown while reeved runs)"
        if [ "$start" -eq 1 ] && user_systemd; then
            systemctl --user daemon-reload
            if systemctl --user is-active --quiet reeved.service; then
                # A restart picks up a new binary on an update.
                # Starts of reeved count against the icon's start limit
                # too: clear it, or a few quick restarts fail this one.
                systemctl --user reset-failed reeve-tray.service >/dev/null 2>&1 || true
                systemctl --user restart reeve-tray.service >/dev/null 2>&1 || warn "couldn't start the tray icon; check: systemctl --user status reeve-tray"
            fi
        fi
    fi
fi

# The setup notes were for the first install.
[ -z "$old" ] || exit 0

case ":$PATH:" in
    *":$bindir:"*) ;;
    *) say "note: $bindir isn't on your PATH; add it, or run $bindir/reeve" ;;
esac
if [ "$mode" = user ]; then
    say "note: a --user install keeps the binary in your home. For root file edits, a system install (the default) is safer."
fi
say ""
if [ "$gui" -eq 1 ]; then
    say "Open Reeve from your applications menu (or run \`reeve-gui\`) and add your API key in Settings; \`reeve\` is the same in a terminal."
else
    say "Run \`reeve\`, then type /providers to add your API key. \`reeve doctor\` checks the install."
fi
