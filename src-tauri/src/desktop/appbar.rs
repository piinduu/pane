use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_TOP, ABM_ACTIVATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS,
    ABM_WINDOWPOSCHANGED, ABN_FULLSCREENAPP, ABN_POSCHANGED, APPBARDATA, DefSubclassProc,
    RemoveWindowSubclass, SHAppBarMessage, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::{
    RegisterWindowMessageW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    WINDOWPOS, WM_ACTIVATE, WM_APP, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_NCDESTROY,
    WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING,
};
use windows::core::w;

use super::monitor;

pub const CALLBACK_MESSAGE: u32 = WM_APP + 1;
const SUBCLASS_ID: usize = 1;

#[derive(Clone, Copy)]
pub struct Events {
    pub fullscreen: fn(),
    pub display: fn(),
    /// The shell moved the bar on its own, for example to make room for another app bar.
    pub moved: fn(),
    /// Explorer created the taskbar again, usually after a restart.
    pub shell_restarted: fn(),
}

#[derive(Clone, Copy)]
struct AppBar {
    events: Events,
    dock: Option<Dock>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
}

/// Where a bar sits on its monitor: a band `thickness` pixels deep along `edge`, reserved for
/// it. Its window covers the whole band, or with `width` only that many pixels in the middle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub edge: Edge,
    pub thickness: i32,
    pub width: Option<i32>,
}

impl Placement {
    fn shell_edge(self) -> u32 {
        match self.edge {
            Edge::Top => ABE_TOP,
            Edge::Bottom => ABE_BOTTOM,
        }
    }

    /// The band along the edge of `monitor`.
    fn band(self, monitor: RECT) -> RECT {
        let mut band = monitor;
        self.fit(&mut band);
        band
    }

    /// Gives `band` the bar's thickness again from the edge side, after the shell has moved that
    /// side to make room for other bars.
    fn fit(self, band: &mut RECT) {
        match self.edge {
            Edge::Top => band.bottom = band.top + self.thickness,
            Edge::Bottom => band.top = band.bottom - self.thickness,
        }
    }

    fn window(self, band: RECT) -> RECT {
        let Some(width) = self.width else {
            return band;
        };
        let width = width.min(band.right - band.left);
        let left = band.left + (band.right - band.left - width) / 2;
        RECT {
            left,
            right: left + width,
            ..band
        }
    }
}

#[derive(Clone, Copy)]
struct Dock {
    placement: Placement,
    requested: RECT,
    window: RECT,
}

thread_local! {
    static APPBARS: RefCell<HashMap<usize, AppBar>> = RefCell::new(HashMap::new());
}

pub fn register(hwnd: HWND, events: Events) -> bool {
    let announced = announce(hwnd);
    if !unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0) }.as_bool() {
        if announced {
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(hwnd)) };
        }
        return false;
    }

    let bar = AppBar { events, dock: None };
    APPBARS.with_borrow_mut(|bars| bars.insert(key(hwnd), bar));
    announced
}

/// Reserves the bar's band on `monitor` and moves its window there.
pub fn place(hwnd: HWND, monitor: RECT, placement: Placement) -> windows::core::Result<()> {
    apply_dock(hwnd, monitor, placement, true)
}

// Skipping an unchanged rect stops the loop where our ABM_SETPOS makes the shell send
// ABN_POSCHANGED again. Display changes still force it, because the shell recalculates work
// areas then even if our rect stays the same.
fn apply_dock(
    hwnd: HWND,
    monitor: RECT,
    placement: Placement,
    force: bool,
) -> windows::core::Result<()> {
    let mut abd = APPBARDATA {
        uEdge: placement.shell_edge(),
        rc: placement.band(monitor),
        ..data(hwnd)
    };

    unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut abd) };
    placement.fit(&mut abd.rc);
    let requested = abd.rc;
    if !force
        && dock(hwnd).is_some_and(|dock| dock.placement == placement && dock.requested == requested)
    {
        return Ok(());
    }

    set_dock(
        hwnd,
        Some(Dock {
            placement,
            requested,
            window: placement.window(requested),
        }),
    );
    unsafe { SHAppBarMessage(ABM_SETPOS, &mut abd) };
    let window = placement.window(abd.rc);
    set_dock(
        hwnd,
        Some(Dock {
            placement,
            requested,
            window,
        }),
    );

    unsafe {
        SetWindowPos(
            hwnd,
            None,
            window.left,
            window.top,
            window.right - window.left,
            window.bottom - window.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
}

pub fn remove(hwnd: HWND) {
    APPBARS.with_borrow_mut(|bars| bars.remove(&key(hwnd)));
    unsafe {
        let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
        SHAppBarMessage(ABM_REMOVE, &mut data(hwnd));
    }
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_WINDOWPOSCHANGING => {
            if let Some(dock) = dock(hwnd) {
                let rect = dock.window;
                let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
                if !pos.flags.contains(SWP_NOMOVE) {
                    pos.x = rect.left;
                    pos.y = rect.top;
                }
                if !pos.flags.contains(SWP_NOSIZE) {
                    pos.cx = rect.right - rect.left;
                    pos.cy = rect.bottom - rect.top;
                }
            }
        }
        WM_WINDOWPOSCHANGED => {
            unsafe { SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut data(hwnd)) };
        }
        WM_ACTIVATE => {
            unsafe { SHAppBarMessage(ABM_ACTIVATE, &mut data(hwnd)) };
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            if let Some(bar) = appbar(hwnd) {
                (bar.events.display)();
            }
        }
        CALLBACK_MESSAGE => on_shell_notification(hwnd, wparam.0 as u32),
        WM_NCDESTROY => remove(hwnd),
        msg if msg != 0 && msg == taskbar_created() => on_shell_restarted(hwnd),
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn on_shell_notification(hwnd: HWND, notification: u32) {
    let Some(bar) = appbar(hwnd) else {
        return;
    };

    match notification {
        ABN_POSCHANGED => redock(hwnd),
        ABN_FULLSCREENAPP => (bar.events.fullscreen)(),
        _ => {}
    }
}

fn on_shell_restarted(hwnd: HWND) {
    let Some(bar) = appbar(hwnd) else {
        return;
    };
    // First, so that the bar is placed against the taskbar as it will stay.
    (bar.events.shell_restarted)();
    // TaskbarCreated is also broadcast without a restart (for example when the taskbar changes
    // DPI), and ABM_NEW fails on a bar that is still registered. Removing it first makes a
    // failure here a real one.
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(hwnd)) };
    if !announce(hwnd) {
        eprintln!("app bar could not be registered again after the shell restarted");
        return;
    }
    let placement = bar.dock.map(|dock| dock.placement);
    set_dock(hwnd, None);
    if let Some(placement) = placement {
        dock_on_current_monitor(hwnd, placement);
    }
    (bar.events.fullscreen)();
}

fn redock(hwnd: HWND) {
    if let Some(dock) = dock(hwnd) {
        dock_on_current_monitor(hwnd, dock.placement);
    }
}

fn dock_on_current_monitor(hwnd: HWND, placement: Placement) {
    let Some(bounds) = monitor::rect(monitor::of(hwnd)) else {
        return;
    };
    let before = dock(hwnd).map(|dock| dock.window);
    if let Err(error) = apply_dock(hwnd, bounds, placement, false) {
        eprintln!("app bar could not be placed again: {error}");
    }
    if let Some(bar) = appbar(hwnd)
        && bar.dock.map(|dock| dock.window) != before
    {
        (bar.events.moved)();
    }
}

fn announce(hwnd: HWND) -> bool {
    let mut abd = APPBARDATA {
        uCallbackMessage: CALLBACK_MESSAGE,
        ..data(hwnd)
    };
    unsafe { SHAppBarMessage(ABM_NEW, &mut abd) != 0 }
}

fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn appbar(hwnd: HWND) -> Option<AppBar> {
    APPBARS.with_borrow(|bars| bars.get(&key(hwnd)).copied())
}

fn dock(hwnd: HWND) -> Option<Dock> {
    appbar(hwnd)?.dock
}

fn set_dock(hwnd: HWND, dock: Option<Dock>) {
    APPBARS.with_borrow_mut(|bars| {
        if let Some(bar) = bars.get_mut(&key(hwnd)) {
            bar.dock = dock;
        }
    });
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        ..Default::default()
    }
}

fn key(hwnd: HWND) -> usize {
    hwnd.0 as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    fn sides(rect: RECT) -> (i32, i32, i32, i32) {
        (rect.left, rect.top, rect.right, rect.bottom)
    }

    #[test]
    fn top_bars_take_a_band_from_the_top() {
        let placement = Placement {
            edge: Edge::Top,
            thickness: 32,
            width: None,
        };

        assert_eq!(sides(placement.band(MONITOR)), (0, 0, 1920, 32));
    }

    #[test]
    fn bottom_bars_take_a_band_from_the_bottom() {
        let placement = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: None,
        };

        assert_eq!(sides(placement.band(MONITOR)), (0, 1012, 1920, 1080));
    }

    #[test]
    fn a_band_moved_by_the_shell_keeps_its_thickness() {
        let placement = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: None,
        };
        // The shell made room for a taskbar that is always shown.
        let mut band = RECT {
            bottom: 1032,
            ..placement.band(MONITOR)
        };

        placement.fit(&mut band);

        assert_eq!(sides(band), (0, 964, 1920, 1032));
    }

    #[test]
    fn windows_cover_the_whole_band_by_default() {
        let placement = Placement {
            edge: Edge::Top,
            thickness: 32,
            width: None,
        };
        let band = placement.band(MONITOR);

        assert_eq!(placement.window(band), band);
    }

    #[test]
    fn narrow_windows_are_centred_in_their_band() {
        let placement = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: Some(300),
        };
        let band = RECT {
            left: -1920,
            right: 0,
            ..placement.band(MONITOR)
        };

        assert_eq!(sides(placement.window(band)), (-1110, 1012, -810, 1080));
    }

    #[test]
    fn windows_never_get_wider_than_their_band() {
        let placement = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: Some(5000),
        };
        let band = placement.band(MONITOR);

        assert_eq!(placement.window(band), band);
    }
}
