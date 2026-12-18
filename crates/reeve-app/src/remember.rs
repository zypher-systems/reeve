//! What the front ends remember between starts: each list's filter (both
//! front ends) and the window's size, position and pane widths (the window
//! only: the terminal fills whatever it's given). Kept in `settings.toml`'s
//! `[ui.filters]` and `[ui.window]` (`reeve_core::settings::UiSettings`),
//! never in `config.toml`.
//!
//! Each value has one check here that both front ends use, on the way in
//! and on the way out: a value written by hand that makes no sense is
//! ignored, never a reason not to start. Saves wait for a quiet moment
//! ([`QUIET`]), so dragging a window's edge writes the file once, not once
//! per step, and go through [`Settings::modify`] (under `lockfile::hold`),
//! so they never drop another writer's change.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use reeve_core::settings::{Settings, UiSettings, WindowState};

use crate::overlay::{FINDING_FILTERS, Overlay, RECEIPT_FILTERS};

/// How long nothing has to change before a save is written.
pub const QUIET: Duration = Duration::from_millis(500);

/// The screens whose filter is remembered, with their filters' names as
/// both front ends name them.
pub const FILTER_SCREENS: &[(&str, &[&str])] =
    &[("activity", RECEIPT_FILTERS), ("findings", FINDING_FILTERS)];

/// The window's two-pane pages, whose list width is remembered.
pub const PANES: &[&str] = &["activity", "findings"];

/// The narrowest and widest list a pane can be remembered at (CSS pixels).
/// The page keeps a list at least 260 wide while dragging.
pub const PANE_MIN: u32 = 200;
pub const PANE_MAX: u32 = 4000;

/// The smallest and largest window size remembered, in pixels.
pub const SIZE_MIN: u32 = 200;
pub const SIZE_MAX: u32 = 32_768;

/// The furthest a window's corner can be from the origin and be remembered.
const POS_MAX: i32 = 1 << 20;

/// How much of the window's top edge (its title bar: the window draws its
/// own) has to be on a monitor for the saved position to be used: this tall
/// and at least this wide, so it can always be grabbed and moved.
const TITLE_H: u32 = 40;
const GRAB_W: u32 = 120;

/// `name` is one of `screen`'s filters: its index in that screen's list.
pub fn valid_filter(screen: &str, name: &str) -> Result<usize, String> {
    let (_, names) = FILTER_SCREENS
        .iter()
        .find(|(s, _)| *s == screen)
        .ok_or_else(|| format!("no list to filter on {screen:?}"))?;
    names
        .iter()
        .position(|n| *n == name)
        .ok_or_else(|| format!("{screen} has no filter {name:?}"))
}

/// A pane's list width that can be remembered.
pub fn valid_pane(page: &str, width: u32) -> Result<(), String> {
    if !PANES.contains(&page) {
        return Err(format!("no panes on {page:?}"));
    }
    if !(PANE_MIN..=PANE_MAX).contains(&width) {
        return Err(format!(
            "a list {width} wide is outside {PANE_MIN}–{PANE_MAX}"
        ));
    }
    Ok(())
}

/// The window's size and corner, as the window system reports them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    /// `None` where the window system doesn't say (Wayland).
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub maximized: bool,
}

/// A window geometry that can be remembered.
pub fn valid_window(g: &Geometry) -> Result<(), String> {
    for (what, n) in [("width", g.width), ("height", g.height)] {
        if !(SIZE_MIN..=SIZE_MAX).contains(&n) {
            return Err(format!(
                "a window {n} in {what} is outside {SIZE_MIN}–{SIZE_MAX}"
            ));
        }
    }
    if g.x.is_some() != g.y.is_some() {
        return Err("a window's corner needs both x and y".into());
    }
    for n in [g.x, g.y].into_iter().flatten() {
        if n.unsigned_abs() > POS_MAX as u32 {
            return Err(format!("a window at {n} is off any screen"));
        }
    }
    Ok(())
}

/// A monitor's area, in the same pixels as [`Geometry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    fn right(&self) -> i64 {
        i64::from(self.x) + i64::from(self.width)
    }
    fn bottom(&self) -> i64 {
        i64::from(self.y) + i64::from(self.height)
    }
}

/// Where the window opens, worked out by [`place`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Placement {
    /// `None`: the window's own default size.
    pub size: Option<(u32, u32)>,
    /// `None`: wherever the window system puts it.
    pub at: Option<(i32, i32)>,
    pub maximized: bool,
}

/// Where to open the window: the remembered size and corner, fitted to the
/// monitors there are now, so a window never opens off-screen. The corner
/// is used only when the top of the window would be on a monitor (a
/// monitor since unplugged drops it), and then the whole window is pulled
/// onto that monitor; a size bigger than the monitor shrinks to it, and
/// none goes below `min` (the window's own smallest), unless the monitor
/// is smaller still. With no monitors known, only the size is used.
pub fn place(saved: Option<&WindowState>, monitors: &[Rect], min: (u32, u32)) -> Placement {
    let Some(w) = saved else {
        return Placement::default();
    };
    let size = match (w.width, w.height) {
        (Some(width), Some(height)) => Some(Geometry {
            width,
            height,
            ..Geometry::default()
        })
        .filter(|g| valid_window(g).is_ok())
        .map(|g| (g.width, g.height)),
        _ => None,
    };
    let corner = match (w.x, w.y) {
        (Some(x), Some(y))
            if x.unsigned_abs() <= POS_MAX as u32 && y.unsigned_abs() <= POS_MAX as u32 =>
        {
            Some((x, y))
        }
        _ => None,
    };
    // Fit a size within a monitor, and at least `min` where it fits.
    let fit = |(w, h): (u32, u32), m: Option<&Rect>| match m {
        Some(m) => (
            w.max(min.0.min(m.width)).min(m.width),
            h.max(min.1.min(m.height)).min(m.height),
        ),
        None => (w.max(min.0), h.max(min.1)),
    };
    let width_now = size.map_or(min.0, |s| s.0);
    let home = corner.and_then(|(x, y)| {
        monitors
            .iter()
            .find(|m| title_on(m, x, y, width_now))
            .copied()
    });
    match home {
        Some(m) => {
            let (cw, ch) = fit(size.unwrap_or((width_now, min.1)), Some(&m));
            let (x, y) = corner.unwrap_or((m.x, m.y));
            // Pull the whole window onto its monitor.
            let x = i64::from(x).clamp(i64::from(m.x), m.right() - i64::from(cw));
            let y = i64::from(y).clamp(i64::from(m.y), m.bottom() - i64::from(ch));
            Placement {
                size: size.map(|_| (cw, ch)),
                at: Some((x as i32, y as i32)),
                maximized: w.maximized,
            }
        }
        None => {
            // No corner, or it's on no monitor now: the size alone, fitted
            // to the biggest monitor there is.
            let biggest = monitors
                .iter()
                .max_by_key(|m| u64::from(m.width) * u64::from(m.height));
            Placement {
                size: size.map(|s| fit(s, biggest)),
                at: None,
                maximized: w.maximized,
            }
        }
    }
}

/// The top strip of a window `width` wide at `(x, y)` is on `m`: all of
/// its height, and enough of its width to grab.
fn title_on(m: &Rect, x: i32, y: i32, width: u32) -> bool {
    let (x, y) = (i64::from(x), i64::from(y));
    let top_in = y >= i64::from(m.y) && y + i64::from(TITLE_H) <= m.bottom();
    let overlap = (x + i64::from(width)).min(m.right()) - x.max(i64::from(m.x));
    top_in && overlap >= i64::from(GRAB_W.min(width))
}

/// The screen and filter name a list panel shows, if it's one whose
/// filter is remembered.
pub fn filter_of(o: &Overlay) -> Option<(&'static str, &'static str)> {
    match o {
        Overlay::Receipts(p) => Some(("activity", *RECEIPT_FILTERS.get(p.list.kind)?)),
        Overlay::Findings(p) => Some(("findings", *FINDING_FILTERS.get(p.list.kind)?)),
        _ => None,
    }
}

// ── saving ──────────────────────────────────────────────────────────────────

/// What's remembered, and the saves waiting for a quiet moment. A cheap
/// handle: clones share one set of saves, so the window's events and its
/// controller can both use it. Call [`Remembered::flush`] before exiting.
#[derive(Clone)]
pub struct Remembered {
    inner: Arc<Inner>,
}

struct Inner {
    home: PathBuf,
    quiet: Duration,
    state: Mutex<State>,
    /// Held from taking the saves to writing them, so an older save never
    /// lands after a newer one.
    writing: Mutex<()>,
}

#[derive(Default)]
struct State {
    /// What's remembered, with the saves not yet written.
    known: UiSettings,
    pending: Pending,
    /// The last change: the save waits until [`Inner::quiet`] after it.
    changed: Option<Instant>,
    /// A thread is waiting to write.
    timer: bool,
    writes: usize,
    error: Option<String>,
}

#[derive(Default)]
struct Pending {
    filters: BTreeMap<String, String>,
    /// The size, corner and maximised state as now remembered (not the
    /// panes, which are below).
    window: Option<WindowState>,
    panes: BTreeMap<String, u32>,
}

impl Pending {
    fn is_empty(&self) -> bool {
        self.filters.is_empty() && self.window.is_none() && self.panes.is_empty()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Remembered {
    /// What `home`'s `settings.toml` remembers (nothing, if it can't be
    /// read: a start never fails over it).
    pub fn open(home: &Path) -> Self {
        Self::with_quiet(home, QUIET)
    }

    /// As [`Remembered::open`], waiting `quiet` before each save.
    pub fn with_quiet(home: &Path, quiet: Duration) -> Self {
        let known = Settings::load(home).map(|s| s.ui).unwrap_or_default();
        Self {
            inner: Arc::new(Inner {
                home: home.to_path_buf(),
                quiet,
                state: Mutex::new(State {
                    known,
                    ..State::default()
                }),
                writing: Mutex::new(()),
            }),
        }
    }

    /// The remembered filter for `screen`, as an index into its filters.
    pub fn filter(&self, screen: &str) -> Option<usize> {
        let st = lock(&self.inner.state);
        valid_filter(screen, st.known.filters.get(screen)?).ok()
    }

    /// Every remembered filter that's still a filter, by screen.
    pub fn filters(&self) -> BTreeMap<String, String> {
        let st = lock(&self.inner.state);
        st.known
            .filters
            .iter()
            .filter(|(s, n)| valid_filter(s, n).is_ok())
            .map(|(s, n)| (s.clone(), n.clone()))
            .collect()
    }

    /// The remembered window, as saved (see [`place`] to open it).
    pub fn window(&self) -> Option<WindowState> {
        lock(&self.inner.state).known.window.clone()
    }

    /// Every remembered pane width that's still allowed, by page.
    pub fn panes(&self) -> BTreeMap<String, u32> {
        let st = lock(&self.inner.state);
        st.known
            .window
            .iter()
            .flat_map(|w| w.panes.iter())
            .filter(|(p, w)| valid_pane(p, **w).is_ok())
            .map(|(p, w)| (p.clone(), *w))
            .collect()
    }

    /// Remember `name` as `screen`'s filter. Nothing is written when it's
    /// already the one remembered.
    pub fn set_filter(&self, screen: &str, name: &str) -> Result<(), String> {
        valid_filter(screen, name)?;
        self.queue(|st| {
            if st.known.filters.get(screen).map(String::as_str) == Some(name) {
                return false;
            }
            st.known.filters.insert(screen.into(), name.into());
            st.pending.filters.insert(screen.into(), name.into());
            true
        });
        Ok(())
    }

    /// Remember a two-pane page's list width.
    pub fn set_pane(&self, page: &str, width: u32) -> Result<(), String> {
        valid_pane(page, width)?;
        self.queue(|st| {
            let w = st.known.window.get_or_insert_with(WindowState::default);
            if w.panes.get(page) == Some(&width) {
                return false;
            }
            w.panes.insert(page.into(), width);
            st.pending.panes.insert(page.into(), width);
            true
        });
        Ok(())
    }

    /// Remember the window's geometry. A corner the window system didn't
    /// give (`None`) leaves the remembered one as it was.
    pub fn set_window(&self, g: Geometry) -> Result<(), String> {
        valid_window(&g)?;
        self.queue(|st| {
            let w = st.known.window.get_or_insert_with(WindowState::default);
            let before = w.clone();
            apply_window(w, &g);
            if *w == before {
                return false;
            }
            let now = w.clone();
            st.pending.window = Some(now);
            true
        });
        Ok(())
    }

    /// Write what's waiting now (before exiting).
    pub fn flush(&self) {
        self.inner.write();
    }

    /// How many times the file has been written (for tests).
    pub fn writes(&self) -> usize {
        lock(&self.inner.state).writes
    }

    /// The last save that failed, if any.
    pub fn error(&self) -> Option<String> {
        lock(&self.inner.state).error.clone()
    }

    /// Change what's remembered; `f` says whether anything changed. A
    /// change starts the wait for a quiet moment, unless one is running.
    fn queue(&self, f: impl FnOnce(&mut State) -> bool) {
        let mut st = lock(&self.inner.state);
        if !f(&mut st) {
            return;
        }
        st.changed = Some(Instant::now());
        if st.timer {
            return;
        }
        st.timer = true;
        drop(st);
        let inner = self.inner.clone();
        let spawned = std::thread::Builder::new()
            .name("reeve-remember".into())
            .spawn(move || inner.wait_then_write());
        if spawned.is_err() {
            // No thread to wait in: write now instead.
            lock(&self.inner.state).timer = false;
            self.inner.write();
        }
    }
}

impl Inner {
    /// Wait until nothing has changed for `quiet`, then write.
    fn wait_then_write(&self) {
        loop {
            let wait = {
                let mut st = lock(&self.state);
                let due = st.changed.unwrap_or_else(Instant::now) + self.quiet;
                let now = Instant::now();
                if now >= due {
                    st.timer = false;
                    break;
                }
                due - now
            };
            std::thread::sleep(wait);
        }
        self.write();
    }

    /// Write the saves waiting, if any, over what's in the file now.
    fn write(&self) {
        let _w = lock(&self.writing);
        let p = std::mem::take(&mut lock(&self.state).pending);
        if p.is_empty() {
            return;
        }
        let r = Settings::modify(&self.home, |s| {
            s.ui.filters.extend(p.filters.clone());
            if p.window.is_some() || !p.panes.is_empty() {
                let w = s.ui.window.get_or_insert_with(WindowState::default);
                if let Some(g) = &p.window {
                    w.width = g.width;
                    w.height = g.height;
                    w.x = g.x;
                    w.y = g.y;
                    w.maximized = g.maximized;
                }
                w.panes.extend(p.panes.clone());
            }
        });
        let mut st = lock(&self.state);
        match r {
            Ok(_) => {
                st.writes += 1;
                st.error = None;
            }
            Err(e) => st.error = Some(e.to_string()),
        }
    }
}

impl Drop for Inner {
    /// The last handle gone with saves still waiting: write them.
    fn drop(&mut self) {
        self.write();
    }
}

/// `g` over a remembered window. While maximised only that is noted: the
/// size and corner stay those it had before, to come back to.
fn apply_window(w: &mut WindowState, g: &Geometry) {
    w.maximized = g.maximized;
    if g.maximized {
        return;
    }
    w.width = Some(g.width);
    w.height = Some(g.height);
    if let (Some(x), Some(y)) = (g.x, g.y) {
        w.x = Some(x);
        w.y = Some(y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(width: u32, height: u32, at: Option<(i32, i32)>) -> WindowState {
        WindowState {
            width: Some(width),
            height: Some(height),
            x: at.map(|a| a.0),
            y: at.map(|a| a.1),
            ..WindowState::default()
        }
    }

    const MIN: (u32, u32) = (960, 600);
    const LAPTOP: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    // A second monitor to the laptop's left.
    const LEFT: Rect = Rect {
        x: -2560,
        y: 0,
        width: 2560,
        height: 1440,
    };

    #[test]
    fn filters_are_the_names_both_front_ends_show() {
        assert_eq!(valid_filter("activity", "failed"), Ok(3));
        assert_eq!(valid_filter("findings", "live"), Ok(1));
        assert!(valid_filter("findings", "failed").is_err());
        assert!(valid_filter("memory", "all").is_err());
        assert!(valid_filter("activity", "").is_err());
    }

    #[test]
    fn panes_and_windows_have_bounds() {
        assert!(valid_pane("activity", 420).is_ok());
        assert!(valid_pane("activity", 10).is_err());
        assert!(valid_pane("activity", 99_999).is_err());
        assert!(valid_pane("chat", 420).is_err());
        let g = Geometry {
            width: 1200,
            height: 800,
            x: Some(-2000),
            y: Some(10),
            maximized: false,
        };
        assert!(valid_window(&g).is_ok());
        assert!(valid_window(&Geometry { width: 0, ..g }).is_err());
        assert!(
            valid_window(&Geometry {
                height: 100_000,
                ..g
            })
            .is_err()
        );
        assert!(
            valid_window(&Geometry { x: None, ..g }).is_err(),
            "half a corner"
        );
        assert!(
            valid_window(&Geometry {
                x: Some(i32::MIN),
                ..g
            })
            .is_err()
        );
    }

    #[test]
    fn a_window_comes_back_where_it_was() {
        let p = place(Some(&saved(1200, 800, Some((100, 50)))), &[LAPTOP], MIN);
        assert_eq!(p.size, Some((1200, 800)));
        assert_eq!(p.at, Some((100, 50)));
        // On the monitor to the left too.
        let p = place(
            Some(&saved(1200, 800, Some((-2400, 100)))),
            &[LAPTOP, LEFT],
            MIN,
        );
        assert_eq!(p.at, Some((-2400, 100)));
    }

    #[test]
    fn a_window_on_a_monitor_since_unplugged_opens_on_one_still_there() {
        let p = place(Some(&saved(2400, 1300, Some((-2400, 100)))), &[LAPTOP], MIN);
        assert_eq!(p.at, None, "the window system places it");
        assert_eq!(p.size, Some((1920, 1080)), "and it fits the laptop");
    }

    #[test]
    fn a_window_half_off_the_edge_is_pulled_on() {
        // The top strip is on the laptop, the rest past its right edge.
        let p = place(Some(&saved(1200, 800, Some((1700, 500)))), &[LAPTOP], MIN);
        assert_eq!(p.at, Some((720, 280)));
        // A title bar above the top of every monitor can't be grabbed.
        let p = place(Some(&saved(1200, 800, Some((100, -20)))), &[LAPTOP], MIN);
        assert_eq!(p.at, None);
        // Only a sliver of the top strip on screen: not enough to grab.
        let p = place(Some(&saved(1200, 800, Some((1880, 100)))), &[LAPTOP], MIN);
        assert_eq!(p.at, None);
    }

    #[test]
    fn sizes_fit_between_the_smallest_and_the_monitor() {
        let p = place(Some(&saved(400, 300, Some((0, 0)))), &[LAPTOP], MIN);
        assert_eq!(p.size, Some(MIN));
        let small = Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        let p = place(Some(&saved(1200, 800, Some((0, 0)))), &[small], MIN);
        assert_eq!(
            p.size,
            Some((800, 600)),
            "a monitor smaller than the minimum"
        );
        // Nothing known about the monitors: the size alone.
        let p = place(Some(&saved(1200, 800, Some((0, 0)))), &[], MIN);
        assert_eq!((p.size, p.at), (Some((1200, 800)), None));
    }

    #[test]
    fn nonsense_from_a_hand_edit_is_ignored() {
        let p = place(Some(&saved(0, 800, Some((0, 0)))), &[LAPTOP], MIN);
        assert_eq!(p.size, None);
        assert_eq!(place(None, &[LAPTOP], MIN), Placement::default());
        let w = WindowState {
            maximized: true,
            ..WindowState::default()
        };
        let p = place(Some(&w), &[LAPTOP], MIN);
        assert_eq!((p.size, p.at, p.maximized), (None, None, true));
    }

    #[test]
    fn saves_wait_for_a_quiet_moment_and_write_once() {
        let home = tempfile::tempdir().unwrap();
        let r = Remembered::with_quiet(home.path(), Duration::from_millis(150));
        // A drag: many steps, close together.
        for i in 0..40 {
            r.set_window(Geometry {
                width: 1000 + i,
                height: 700,
                x: Some(10),
                y: Some(20),
                maximized: false,
            })
            .unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(r.writes(), 0, "nothing while it's still moving");
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(r.writes(), 1);
        let w = Settings::load(home.path()).unwrap().ui.window.unwrap();
        assert_eq!(
            (w.width, w.height, w.x, w.y),
            (Some(1039), Some(700), Some(10), Some(20))
        );
    }

    #[test]
    fn the_same_filter_twice_writes_nothing_new_and_flush_writes_now() {
        let home = tempfile::tempdir().unwrap();
        let r = Remembered::with_quiet(home.path(), Duration::from_secs(60));
        r.set_filter("activity", "failed").unwrap();
        r.set_pane("findings", 380).unwrap();
        assert!(r.set_filter("activity", "nope").is_err());
        assert!(r.set_pane("chat", 380).is_err());
        r.flush();
        assert_eq!(r.writes(), 1);
        r.set_filter("activity", "failed").unwrap();
        r.flush();
        assert_eq!(r.writes(), 1, "unchanged: nothing written");
        // The next start reads them back.
        let again = Remembered::open(home.path());
        assert_eq!(again.filter("activity"), Some(3));
        assert_eq!(again.filter("findings"), None);
        assert_eq!(again.panes().get("findings"), Some(&380));
    }

    #[test]
    fn a_save_keeps_what_others_wrote_meanwhile() {
        let home = tempfile::tempdir().unwrap();
        let r = Remembered::with_quiet(home.path(), Duration::from_secs(60));
        r.set_filter("findings", "dismissed").unwrap();
        // Another writer (the tray, a settings form) changes the file after
        // this one read it.
        Settings::modify(home.path(), |s| {
            s.tray = Some(false);
            s.ui.filters.insert("activity".into(), "undoable".into());
        })
        .unwrap();
        r.flush();
        let s = Settings::load(home.path()).unwrap();
        assert_eq!(s.tray, Some(false));
        assert_eq!(
            s.ui.filters.get("activity").map(String::as_str),
            Some("undoable")
        );
        assert_eq!(
            s.ui.filters.get("findings").map(String::as_str),
            Some("dismissed")
        );
    }

    #[test]
    fn maximised_keeps_the_size_to_come_back_to() {
        let home = tempfile::tempdir().unwrap();
        let r = Remembered::with_quiet(home.path(), Duration::from_secs(60));
        let g = Geometry {
            width: 1200,
            height: 800,
            x: Some(30),
            y: Some(40),
            maximized: false,
        };
        r.set_window(g).unwrap();
        r.set_window(Geometry {
            width: 1920,
            height: 1080,
            x: Some(0),
            y: Some(0),
            maximized: true,
        })
        .unwrap();
        // Wayland gives no corner: the one remembered stays.
        r.set_window(Geometry {
            width: 1300,
            x: None,
            y: None,
            ..g
        })
        .unwrap();
        r.flush();
        let w = Settings::load(home.path()).unwrap().ui.window.unwrap();
        assert_eq!(
            (w.width, w.height, w.x, w.y),
            (Some(1300), Some(800), Some(30), Some(40))
        );
        assert!(!w.maximized);
    }

    #[test]
    fn a_filter_written_by_hand_that_isnt_one_is_ignored() {
        let home = tempfile::tempdir().unwrap();
        Settings::modify(home.path(), |s| {
            s.ui.filters.insert("activity".into(), "bogus".into());
            s.ui.filters.insert("findings".into(), "resolved".into());
        })
        .unwrap();
        let r = Remembered::open(home.path());
        assert_eq!(r.filter("activity"), None);
        assert_eq!(r.filter("findings"), Some(4));
        assert_eq!(r.filters().len(), 1);
    }

    #[test]
    fn a_wrong_type_by_hand_loses_only_that_value() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            Settings::path(home.path()),
            "[ui.window]\nwidth = -5\nheight = 800\n[ui.filters]\nactivity = 3\nfindings = \"live\"\n",
        )
        .unwrap();
        let r = Remembered::open(home.path());
        assert_eq!(r.filter("activity"), None);
        assert!(r.filter("findings").is_some());
        // A start still reads the rest of the file.
        assert!(reeve_core::config::load_at(home.path()).is_ok());
    }

    #[test]
    fn a_save_keeps_keys_from_a_newer_version() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            Settings::path(home.path()),
            "[ui]\ntheme = \"ink\"\nsidebar = true\n[ui.filters]\nactivity = \"failed\"\n",
        )
        .unwrap();
        let r = Remembered::with_quiet(home.path(), Duration::from_secs(60));
        r.set_filter("findings", "live").unwrap();
        r.flush();
        let s = Settings::load(home.path()).unwrap();
        // Appearance's theme, beside the remembered state, stays as set.
        assert_eq!(s.ui.theme.as_deref(), Some("ink"));
        // And a key from a newer version.
        assert_eq!(
            s.kept["ui"].get("sidebar").and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(
            s.ui.filters.get("activity").map(String::as_str),
            Some("failed")
        );
        assert_eq!(
            s.ui.filters.get("findings").map(String::as_str),
            Some("live")
        );
    }

    #[test]
    fn dropping_the_last_handle_writes_what_waits() {
        let home = tempfile::tempdir().unwrap();
        let r = Remembered::with_quiet(home.path(), Duration::from_millis(50));
        r.set_filter("findings", "live").unwrap();
        drop(r);
        // The timer thread holds the last handle: it writes when done.
        std::thread::sleep(Duration::from_millis(300));
        let s = Settings::load(home.path()).unwrap();
        assert_eq!(
            s.ui.filters.get("findings").map(String::as_str),
            Some("live")
        );
    }
}
