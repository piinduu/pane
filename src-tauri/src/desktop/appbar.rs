use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Shell::{
    ABE_TOP, ABM_ACTIVATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_WINDOWPOSCHANGED,
    ABN_FULLSCREENAPP, ABN_POSCHANGED, APPBARDATA, DefSubclassProc, RemoveWindowSubclass,
    SHAppBarMessage, SetWindowSubclass,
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
}

#[derive(Clone, Copy)]
struct AppBar {
    events: Events,
    dock: Option<Dock>,
}

#[derive(Clone, Copy)]
struct Dock {
    height: i32,
    requested: RECT,
    rect: RECT,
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

pub fn dock_top(hwnd: HWND, monitor: RECT, height: i32) -> windows::core::Result<()> {
    apply_dock(hwnd, monitor, height, true)
}

// Skipping an unchanged rect stops the loop where our ABM_SETPOS makes the shell send
// ABN_POSCHANGED again. Display changes still force it, because the shell recalculates work
// areas then even if our rect stays the same.
fn apply_dock(hwnd: HWND, monitor: RECT, height: i32, force: bool) -> windows::core::Result<()> {
    let mut abd = APPBARDATA {
        uEdge: ABE_TOP,
        rc: RECT {
            bottom: monitor.top + height,
            ..monitor
        },
        ..data(hwnd)
    };

    unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut abd) };
    abd.rc.bottom = abd.rc.top + height;
    let requested = abd.rc;
    if !force && dock(hwnd).is_some_and(|dock| dock.requested == requested) {
        return Ok(());
    }

    set_dock(
        hwnd,
        Some(Dock {
            height,
            requested,
            rect: requested,
        }),
    );
    unsafe { SHAppBarMessage(ABM_SETPOS, &mut abd) };
    let rect = abd.rc;
    set_dock(
        hwnd,
        Some(Dock {
            height,
            requested,
            rect,
        }),
    );

    unsafe {
        SetWindowPos(
            hwnd,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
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
                let rect = dock.rect;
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
    // TaskbarCreated is also broadcast without a restart (for example when the taskbar changes
    // DPI), and ABM_NEW fails on a bar that is still registered. Removing it first makes a
    // failure here a real one.
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(hwnd)) };
    if !announce(hwnd) {
        eprintln!("app bar could not be registered again after the shell restarted");
        return;
    }
    let height = bar.dock.map(|dock| dock.height);
    set_dock(hwnd, None);
    if let Some(height) = height {
        dock_on_current_monitor(hwnd, height);
    }
    (bar.events.fullscreen)();
}

fn redock(hwnd: HWND) {
    if let Some(dock) = dock(hwnd) {
        dock_on_current_monitor(hwnd, dock.height);
    }
}

fn dock_on_current_monitor(hwnd: HWND, height: i32) {
    let Some(bounds) = monitor::rect(monitor::of(hwnd)) else {
        return;
    };
    let before = dock(hwnd).map(|dock| dock.rect);
    if let Err(error) = apply_dock(hwnd, bounds, height, false) {
        eprintln!("app bar could not be placed again: {error}");
    }
    if let Some(bar) = appbar(hwnd)
        && bar.dock.map(|dock| dock.rect) != before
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
