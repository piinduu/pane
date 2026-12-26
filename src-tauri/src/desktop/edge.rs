//! A thin strip along the bottom of every monitor that has no dock, to notice the mouse resting
//! against that edge so that the dock can come to the monitor. A window of its own is enough: a
//! mouse hook would wake Pane on every move of the mouse.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, KillTimer, LWA_ALPHA,
    RegisterClassW, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes, SetTimer, ShowWindow, WM_CLOSE,
    WM_MOUSEMOVE, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

/// Physical pixels. The mouse stops at the last row of pixels of a monitor, and a strip this thin
/// takes almost nothing from the windows under it.
const THICKNESS: i32 = 2;
/// How long the mouse rests on the strip before the dock comes: crossing it on the way to
/// another monitor must not count.
const DWELL_MS: u32 = 400;
const DWELL_TIMER: usize = 1;
/// Sent when the mouse leaves a window that asked to hear it (`TrackMouseEvent`). The constant
/// lives in a module of the crate that nothing else here needs.
const WM_MOUSELEAVE: u32 = 0x02A3;

struct Strip {
    window: isize,
    monitor: RECT,
}

thread_local! {
    static STRIPS: RefCell<Vec<Strip>> = const { RefCell::new(Vec::new()) };
    static ON_REACHED: Cell<Option<fn(RECT)>> = const { Cell::new(None) };
    static ON_CLOSE: Cell<Option<fn()>> = const { Cell::new(None) };
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
    static DWELLING: Cell<isize> = const { Cell::new(0) };
    /// The strip that appeared under the mouse. It calls nothing until the mouse leaves it: the
    /// mouse was there for something else, such as the dock that has just left that monitor.
    static APPEARED_UNDER_MOUSE: Cell<isize> = const { Cell::new(0) };
}

/// Calls `on_reached` with the monitor whose bottom edge the mouse has rested against, and
/// `on_close` when something asks a strip to close.
pub fn watch(on_reached: fn(RECT), on_close: fn()) {
    ON_REACHED.set(Some(on_reached));
    ON_CLOSE.set(Some(on_close));
}

/// Leaves a strip on each of `monitors` and none anywhere else.
pub fn sync(monitors: &[RECT]) {
    let gone: Vec<isize> = STRIPS.with_borrow_mut(|strips| {
        let mut gone = Vec::new();
        strips.retain(|strip| {
            let keep = monitors.contains(&strip.monitor);
            if !keep {
                gone.push(strip.window);
            }
            keep
        });
        gone
    });
    gone.into_iter().for_each(destroy);

    for monitor in monitors {
        let present = STRIPS.with_borrow(|strips| strips.iter().any(|s| s.monitor == *monitor));
        if !present && let Some(window) = create(*monitor) {
            STRIPS.with_borrow_mut(|strips| {
                strips.push(Strip {
                    window: window.0 as isize,
                    monitor: *monitor,
                });
            });
        }
    }
}

pub fn unwatch() {
    ON_REACHED.set(None);
    ON_CLOSE.set(None);
    sync(&[]);
}

fn strip_of(monitor: RECT) -> RECT {
    RECT {
        top: monitor.bottom - THICKNESS,
        ..monitor
    }
}

fn create(monitor: RECT) -> Option<HWND> {
    let instance = unsafe { GetModuleHandleW(None) }
        .inspect_err(|error| log_error!("a monitor edge cannot be watched: {error}"))
        .ok()?;
    if !REGISTERED.get() {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: w!("PaneMonitorEdge"),
            ..Default::default()
        };
        if unsafe { RegisterClassW(&class) } == 0 {
            log_error!("a monitor edge cannot be watched: its window class was refused");
            return None;
        }
        REGISTERED.set(true);
    }
    let strip = strip_of(monitor);
    let window = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            w!("PaneMonitorEdge"),
            w!(""),
            WS_POPUP,
            strip.left,
            strip.top,
            strip.right - strip.left,
            strip.bottom - strip.top,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
    .inspect_err(|error| log_error!("a monitor edge cannot be watched: {error}"))
    .ok()?;
    // A layered window with no opacity at all lets the mouse through; this one is invisible
    // but still takes it.
    let shown = unsafe { SetLayeredWindowAttributes(window, COLORREF(0), 1, LWA_ALPHA) };
    if let Err(error) = shown {
        log_error!("a monitor edge cannot be made invisible: {error}");
        let _ = unsafe { DestroyWindow(window) };
        return None;
    }
    if mouse_position().is_some_and(|mouse| contains(strip, mouse)) {
        APPEARED_UNDER_MOUSE.set(window.0 as isize);
    }
    let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
    Some(window)
}

fn mouse_position() -> Option<POINT> {
    let mut mouse = POINT::default();
    unsafe { GetCursorPos(&mut mouse) }.ok()?;
    Some(mouse)
}

fn contains(rect: RECT, point: POINT) -> bool {
    (rect.left..rect.right).contains(&point.x) && (rect.top..rect.bottom).contains(&point.y)
}

fn destroy(window: isize) {
    for window_id in [&DWELLING, &APPEARED_UNDER_MOUSE] {
        if window_id.get() == window {
            window_id.set(0);
        }
    }
    let _ = unsafe { DestroyWindow(HWND(window as *mut _)) };
}

unsafe extern "system" fn window_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let id = window.0 as isize;
    match msg {
        WM_MOUSEMOVE => {
            if DWELLING.get() != id {
                DWELLING.set(id);
                let mut leave = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                let _ = unsafe { TrackMouseEvent(&mut leave) };
                if APPEARED_UNDER_MOUSE.get() != id {
                    unsafe { SetTimer(Some(window), DWELL_TIMER, DWELL_MS, None) };
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            stop_dwelling(window);
            if APPEARED_UNDER_MOUSE.get() == id {
                APPEARED_UNDER_MOUSE.set(0);
            }
            LRESULT(0)
        }
        // `taskkill` closes a program by sending this to its windows, and the topmost ones are
        // the first it finds. Destroying the strip as Windows would by default leaves Pane open.
        WM_CLOSE => {
            if let Some(on_close) = ON_CLOSE.get() {
                on_close();
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == DWELL_TIMER => {
            stop_dwelling(window);
            let monitor = STRIPS.with_borrow(|strips| {
                strips
                    .iter()
                    .find(|strip| strip.window == id)
                    .map(|strip| strip.monitor)
            });
            // Last: the dock coming here takes this strip away, window and all.
            if let (Some(monitor), Some(on_reached)) = (monitor, ON_REACHED.get()) {
                on_reached(monitor);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, msg, wparam, lparam) },
    }
}

fn stop_dwelling(window: HWND) {
    if DWELLING.get() == window.0 as isize {
        DWELLING.set(0);
    }
    let _ = unsafe { KillTimer(Some(window), DWELL_TIMER) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_is_the_bottom_edge_of_the_monitor() {
        let monitor = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };

        let strip = strip_of(monitor);

        assert_eq!(
            (strip.left, strip.top, strip.right, strip.bottom),
            (-1920, 1078, 0, 1080)
        );
    }

    #[test]
    fn a_strip_contains_the_last_row_of_its_monitor_and_nothing_of_the_next() {
        let strip = RECT {
            left: -1920,
            top: 1078,
            right: 0,
            bottom: 1080,
        };

        assert!(contains(strip, POINT { x: -960, y: 1079 }));
        assert!(!contains(strip, POINT { x: -960, y: 1077 }));
        assert!(!contains(strip, POINT { x: 0, y: 1079 }));
    }
}
