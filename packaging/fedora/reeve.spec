# Build from source, offline, from the two tarballs each release ships: the
# source (reeve-<version>.tar.gz, which unpacks as reeve-<version>/) and the
# vendored crates (reeve-<version>-vendor.tar.xz). Works with rpmbuild, mock,
# and COPR.
#
#   spectool -g -R reeve.spec && rpmbuild -ba reeve.spec
#
# The copy attached to each release has the two sources' checksums filled in
# below, so a downstream build pins them; in the repository they're empty and
# the check is skipped. The release also ships a prebuilt RPM (static
# binary) for quick installs.

%global source0_sha256 %{nil}
%global source1_sha256 %{nil}

# The window (reeve-gui) is a subpackage that needs webkit2gtk to build;
# `--without gui` builds reeve alone.
%bcond_without gui

# Rust attributes (`#![deny(...)]`) in vendored sources look like shebangs
# to the checker that scans the debug sources.
%global __brp_mangle_shebangs_exclude_from ^/usr/src/debug/.*$

Name:           reeve
Version:        0.18.5
Release:        1%{?dist}
Summary:        An operator agent that manages this computer, with receipts

License:        Apache-2.0
URL:            https://codevault.sh/zypher-systems/Reeve
Source0:        %{url}/releases/download/v%{version}/%{name}-%{version}.tar.gz
Source1:        %{url}/releases/download/v%{version}/%{name}-%{version}-vendor.tar.xz

BuildRequires:  cargo >= 1.88
BuildRequires:  rust >= 1.88
BuildRequires:  gcc
BuildRequires:  systemd-rpm-macros
%if %{with gui}
BuildRequires:  pkgconfig(webkit2gtk-4.1)
BuildRequires:  pkgconfig(gtk+-3.0)
BuildRequires:  pkgconfig(libsoup-3.0)
BuildRequires:  pkgconfig(javascriptcoregtk-4.1)
BuildRequires:  desktop-file-utils
%endif

Requires:       bash
Requires:       sudo
Requires:       util-linux
Requires:       systemd
Recommends:     libnotify
Recommends:     snapper

%description
Reeve is an operator harness: an agent that runs on your computer and
manages it. It installs and removes packages, fixes services, reads logs,
tidies disks, and edits configuration across the whole filesystem. Every
action is classified by risk and approved by you where it should be, and
each one leaves a hash-chained receipt. File, package, and service changes
can be undone. The reeved user service watches the machine, learns what
normal looks like, and tells you when something needs a look.

%if %{with gui}
%package gui
Summary:        Reeve in a desktop window
Requires:       %{name} = %{version}-%{release}
Requires:       webkit2gtk4.1
Requires:       gtk3

%description gui
Reeve's desktop window: the board, the chat with its approval cards, sudo's
password in a dialog of Reeve's own, and every area the terminal interface
has, made for the mouse. It runs the same agent, policy and receipts as the
reeve command.
%endif

%prep
if [ -n "%{source0_sha256}" ]; then echo "%{source0_sha256}  %{SOURCE0}" | sha256sum --check --quiet; fi
if [ -n "%{source1_sha256}" ]; then echo "%{source1_sha256}  %{SOURCE1}" | sha256sum --check --quiet; fi
%autosetup -n %{name}-%{version}
tar -xJf %{SOURCE1}
mkdir -p .cargo
cat > .cargo/config.toml <<'CARGO'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CARGO
# rust-toolchain.toml pins the developers' toolchain; build with Fedora's.
rm -f rust-toolchain.toml

%build
cargo build --release --locked --offline -p reeve-cli
%if %{with gui}
cargo build --release --locked --offline -p reeve-gui
%endif

%install
install -Dpm 0755 target/release/reeve %{buildroot}%{_bindir}/reeve
install -Dpm 0644 packaging/systemd/reeved.service %{buildroot}%{_userunitdir}/reeved.service
%if %{with gui}
install -Dpm 0755 target/release/reeve-gui %{buildroot}%{_bindir}/reeve-gui
install -Dpm 0644 packaging/desktop/systems.zypher.reeve.desktop %{buildroot}%{_datadir}/applications/systems.zypher.reeve.desktop
install -Dpm 0644 packaging/desktop/systems.zypher.reeve.png %{buildroot}%{_datadir}/icons/hicolor/512x512/apps/systems.zypher.reeve.png
install -Dpm 0644 packaging/systemd/reeve-tray.service %{buildroot}%{_userunitdir}/reeve-tray.service
install -Dpm 0644 packaging/systemd/reeved.service.d/tray.conf %{buildroot}%{_userunitdir}/reeved.service.d/tray.conf
%endif

%check
%{buildroot}%{_bindir}/reeve --version
%if %{with gui}
%{buildroot}%{_bindir}/reeve-gui --version
desktop-file-validate %{buildroot}%{_datadir}/applications/systems.zypher.reeve.desktop
%endif

%post
%systemd_user_post reeved.service

%preun
%systemd_user_preun reeved.service

%files
%license LICENSE
%doc README.md config.example.toml DECISIONS.md design.md
%{_bindir}/reeve
%{_userunitdir}/reeved.service

%if %{with gui}
%files gui
%license LICENSE
%{_bindir}/reeve-gui
%{_datadir}/applications/systems.zypher.reeve.desktop
%{_datadir}/icons/hicolor/512x512/apps/systems.zypher.reeve.png
%{_userunitdir}/reeve-tray.service
%dir %{_userunitdir}/reeved.service.d
%{_userunitdir}/reeved.service.d/tray.conf
%endif

%changelog
* Sat Dec 19 2026 Zypher Systems <zypher@zyphersystems.com> - 0.18.5-1
- Masking: grep and log lines shaped like a .pgpass entry are masked in place without becoming known secrets, where no real entry could look like them.

* Sat Dec 19 2026 Zypher Systems <zypher@zyphersystems.com> - 0.18.4-1
- CI only: the check job codevault runs on a security fix now works with no network and leaves the workspace to the runner. Reeve itself is unchanged.

* Fri Dec 18 2026 Zypher Systems <zypher@zyphersystems.com> - 0.18.3-1
- A secret Reeve has masked that is over 256 bytes stays masked when a read shows only its start, its end, or both with a cut between.
- A .pgpass password that starts with a space or a tab is masked.

* Fri Dec 18 2026 Zypher Systems <zypher@zyphersystems.com> - 0.18.2-1
- The security fix released as 0.16.1 and 0.16.2 (S-1): secrets Reeve has masked stay masked wherever they turn up again; values are masked whole; .netrc, .pgpass and Wi-Fi credentials are masked.

* Fri Dec 18 2026 Zypher Systems <zypher@zyphersystems.com> - 0.18.1-1
- CI: an offline test job for codevault Security fix runs; nothing in Reeve changes.

* Fri Dec 18 2026 Zypher Systems <zypher@zyphersystems.com> - 0.18.0-1
- Settings everywhere: every config.toml setting is editable in /settings and the window's Settings, layered in settings.toml; raising a cap asks; no YOLO default.
- Appearance: one theme list in both front ends, with new Light and High contrast themes and custom themes; animation and mouse capture toggles.
- Activity and Findings remember their filters in both front ends; the window remembers its size, position and pane widths.

* Thu Dec 17 2026 Zypher Systems <zypher@zyphersystems.com> - 0.17.0-1
- Parity: the window shows the terminal's safety facts, charts, battery, ledger detail and approval keys; the terminal draws Markdown tables, takes the mouse everywhere and copies a receipt's target.
- A pager shows any diff or step output in full in both front ends; control characters are shown, not sent.
- Help in both front ends comes from one table, scrolls, and is complete.
- CI checks both front ends on every push: TUI snapshots, page JS, WebKit page tests and a window smoke run.

* Thu Dec 17 2026 Zypher Systems <zypher@zyphersystems.com> - 0.16.4-1
- Window: edge and corner resizing that matches the window system's band; the message box keeps its text until a send is accepted; no click handler left per approval card; exact chart middle labels; the setup panel keeps other system lines.
- reeved's ExecStart and the desktop Exec lines quote the program path; a packaged unit is still enabled; install.sh falls back to the terminal for a folder the menu can't start.

* Thu Dec 17 2026 Zypher Systems <zypher@zyphersystems.com> - 0.16.3-1
- Terminal: a paste lands in the field being typed; a tile question waits out a busy turn or a missing model.
- Spend CSV quotes text cells and defuses formulas.
- REEVE_HOME is quoted in reeved's unit and the tray drop-in; quick reeved restarts no longer stop the tray icon; install.sh quotes --prefix.
- Notifications, skill notes and the order prompt use wording that fits both front ends; the why-slow skill names real tools.

* Thu Dec 17 2026 Zypher Systems <zypher@zyphersystems.com> - 0.16.2-1
- Search opens the exact receipt, finding, order or note picked (on its own memory layer), and the window never sends a half-typed query.
- Activity never offers Undo or chat context for a receipt it doesn't show, and an undo is never left selected for a second undo.
- A question sent during New session stays in the new chat; a late Stop no longer stops the next turn.
- A failed snapper snapshot is recorded on the receipt and shown in both front ends.

* Thu Dec 17 2026 Zypher Systems <zypher@zyphersystems.com> - 0.16.1-1
- Standing orders: overlapping runs keep the latest start; a draft order survives navigation and interruptions in both front ends; the window's form takes examples and recalculated limits; pasted limits stick in the terminal.
- Editing orders, skills and notes never overwrites a change made meanwhile, in the window or through $EDITOR; saves are atomic and receipt what they replaced.
- Ids that aren't one file name are refused instead of rewritten.
- rpm-ostree, transactional-update, Nix, zypper, apk, xbps and emerge ask every time before changing the system.
- install.sh --uninstall matches the install folder as plain text.

* Fri Dec 04 2026 Zypher Systems <zypher@zyphersystems.com> - 0.16.0-1
- The terminal and the window can do the same things: reeved, the drafter and privacy in the window's Settings; deny with a reason, and Findings and Activity filters, in the terminal; the update badge, typed commands and every model in the window's pickers.
- The window no longer flashes the item under the mouse once a second, and clicks made during an update land.

* Thu Dec 03 2026 Zypher Systems <zypher@zyphersystems.com> - 0.15.1-1
- install.sh installs the window too wherever it can run (an x86_64 desktop), the terminal only elsewhere; --no-gui; --gui refuses a release without the window before downloading.

* Thu Dec 03 2026 Zypher Systems <zypher@zyphersystems.com> - 0.15.0-1
- reeve-gui: an icon in the desktop's tray while reeved runs (reeve-tray.service, part of reeved.service), opening the window or the TUI; reeve tray on|off|status.
- A second reeve-gui brings the open window forward; reeve-gui --open <area>.

* Thu Dec 03 2026 Zypher Systems <zypher@zyphersystems.com> - 0.14.1-1
- Design polish for reeve-gui: Markdown tables in chat, a clearer approval card, decisions first on the board and in Needs you, narrow windows that keep the title bar and composer on one line, a guided first run, and charts with a scale.

* Wed Dec 02 2026 Zypher Systems <zypher@zyphersystems.com> - 0.14.0-1
- What the TUI shares with the coming window (screen state, the controller, the worker) moves to a new reeve-app crate.
- One front end at a time: a second TUI or window says which one is open.
- reeve-gui, Reeve in a window (from source for now): the board, the chat, approval cards and sudo's password in a dialog of its own; every area opened in full (needs you, findings, activity with undo, health and what changed, spend, orders, memory and skills), Settings for connections, keys and models, search, the standing-order form, and an editor for notes, skills and order files.
- The reeve-gui subpackage (--without gui skips it), with its desktop entry; reeve update updates the window with reeve.

* Wed Nov 11 2026 Zypher Systems <zypher@zyphersystems.com> - 0.9.2-1
- Releases, updates and the installer come from codevault (codevault.sh/zypher-systems/Reeve); builds are for x86_64 only.

* Mon Nov 02 2026 Zypher Systems <zypher@zyphersystems.com> - 0.9.1-1
- The health tile's memory figures no longer run into the temperature; every TUI clock shares one offset read at start.
- apt installs, upgrades and removals say on their card when apt.conf empties the download cache, where an undo takes what it puts back from.
- Undoing a created file says it was removed; undo refusals lose the "io:" prefix; `command -v` is a lookup, not a run.
- The Debian package suggests snapper and libnotify-bin instead of recommending them.

* Sun Nov 01 2026 Zypher Systems <zypher@zyphersystems.com> - 0.9.0-1
- Anthropic's own API is a connection kind (kind = "anthropic"), for the chat, the drafter and standing orders.
- Claude models are priced from Anthropic's list prices; the catalog's output ceilings and capabilities shape each request.

* Sun Nov 01 2026 Zypher Systems <zypher@zyphersystems.com> - 0.8.1-1
- A change_commit stopped mid-check leaves the change open for the retry instead of losing it.
- Reflection waits at the spend cap like a turn.
- Undo refuses when a file's mode or kind changed since; an undone overwriting move can be redone.

* Sat Oct 31 2026 Zypher Systems <zypher@zyphersystems.com> - 0.8.0-1
- reeved never waits on a model call or a package query: checks and drafts run beside the loop, with deadlines.
- Releases are signed (SHA256SUMS.sig); the installer and reeve update install only a signed release.
- A .deb next to the RPM; the release ships its source tarball and this spec with checksums filled in.
- reeve update updates a package from a repository through that repository, by version.
- A runbook counts a success only when the receipts show it; settings and order state change under a lock.

* Thu Oct 29 2026 Zypher Systems <zypher@zyphersystems.com> - 0.7.2-1
- The sudo password is asked once per five minutes, not once per root step; [approvals] password_minutes sets it.
- Standing orders count every start against runs_per_day, and "run now" requests all run, one a tick.
- A verified change fails when its journal check can't read the journal, instead of passing.
- Failure paths fail closed: exclusive temp files, no action without a receipt, private state, unreadable ledgers stop unattended spend, a broken config pauses orders.

* Mon Oct 19 2026 Zypher Systems <zypher@zyphersystems.com> - 0.7.1-1
- Critical: tool calls failed with "stream did not contain valid UTF-8" once the receipt log grew so its last 64 KiB started inside a character.

* Fri Oct 10 2026 Zypher Systems <zypher@zyphersystems.com> - 0.7.0-1
- Debian and Ubuntu: the package tools speak apt-get, and package changes are undone from dpkg's log and apt's cache.
- ctrl+n (or /new) starts a fresh session without closing Reeve, connected or not.

* Thu Oct 01 2026 Zypher Systems <zypher@zyphersystems.com> - 0.6.1-1
- Arch: a warning from sudo no longer stops a package undo from trying its other order.

* Thu Oct 01 2026 Zypher Systems <zypher@zyphersystems.com> - 0.6.0-1
- Arch: package changes undo from pacman's log and cache; AUR builds show the PKGBUILD and ask every time.
- snap-pac's snapshot pairs are recorded on receipts; reeved checks for a replaced kernel and arch-audit.
- The theme follows Omarchy's by default (auto); custom themes in ~/.reeve/themes.
- Skills: jobs done your way, by name (/id, the skills tab in F8, "save that as a skill").

* Wed Sep 30 2026 Zypher Systems <zypher@zyphersystems.com> - 0.5.0-1
- reeved checks for a newer Reeve every 12 hours; the header shows it, with no popup.
- reeve update installs it the way Reeve was installed, checked against SHA256SUMS, with a receipt and --rollback.
- install.sh, run over an existing install, says it updated and skips the first-install notes.

* Tue Sep 29 2026 Zypher Systems <zypher@zyphersystems.com> - 0.4.0-1
- Standing orders by asking: Reeve writes the order and asks once, in plain words; nothing answers for the owner.
- A form for orders (n in F7), with help under every field and a live summary of what it will do.
- Nothing done to an order is lost: saves keep comments and edits made meanwhile, and every change can be undone.
- Limits follow the schedule, so every 30m runs every 30 minutes.

* Tue Sep 29 2026 Zypher Systems <zypher@zyphersystems.com> - 0.3.2-1
- 0.3.1's changes, published; a verified change's checks refuse writes that don't need a yes.

* Tue Sep 29 2026 Zypher Systems <zypher@zyphersystems.com> - 0.3.1-1
- Asks less: reads (awk and sed that print, shell loops, builtins, --help) run at once; a scratch folder never asks.
- On an approval, a is yes to the rest of the request and s allows that kind of change for the session.
- [approvals] undoable (off by default) runs changes Reeve can undo without asking.

* Tue Sep 29 2026 Zypher Systems <zypher@zyphersystems.com> - 0.3.0-1
- A new TUI: a board of eight tiles (F1-F8); an open tile keeps the others live in a strip along the top.
- New screens: needs you, activity, and what changed. The default theme is slate.

* Mon Sep 28 2026 Zypher Systems <zypher@zyphersystems.com> - 0.2.0-1
- A new TUI: the ledger (one timeline of what Reeve did and what it cost), full-screen tabs, and ctrl+k search.
- New spend and system screens; the default theme is ink.

* Mon Sep 28 2026 Zypher Systems <zypher@zyphersystems.com> - 0.1.4-1
- reeve report and /report: the state of the machine as a page, with what changed.
- The model list hides models Reeve can't use.

* Sun Sep 27 2026 Zypher Systems <zypher@zyphersystems.com> - 0.1.3-1
- Verified changes: fixes state their checks up front and roll back if they fail.
- Privacy: secrets and identifying details are masked before anything leaves; OpenRouter no-training routing.

* Sun Sep 27 2026 Zypher Systems <zypher@zyphersystems.com> - 0.1.2-1
- The observer reports quietly; popups only when a proposed fix is ready.

* Sun Sep 27 2026 Zypher Systems <zypher@zyphersystems.com> - 0.1.1-1
- Standing orders; one finding per crashing program; paced notifications;
  the agent sees reeved's findings.

* Sun Sep 27 2026 Zypher Systems <zypher@zyphersystems.com> - 0.1.0-1
- First package: the TUI, tools, receipts, memory, and the reeved observer.
