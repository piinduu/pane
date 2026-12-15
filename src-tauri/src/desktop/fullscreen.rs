use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GWL_STYLE,
    GetForegroundWindow, GetShellWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, OBJID_WINDOW,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WS_CAPTION, WS_EX_TOOLWINDOW, WS_THICKFRAME,
};

use super::monitor;

#[derive(Clone, Copy)]
struct FullscreenApp {
    window: HWND,
    monitor: HMONITOR,
    hook: HWINEVENTHOOK,
}

thread_local! {
    static APPS: RefCell<Vec<FullscreenApp>> = const { RefCell::new(Vec::new()) };
    static FOREGROUND_HOOK: Cell<Option<HWINEVENTHOOK>> = const { Cell::new(None) };
    static ON_CHANGE: Cell<Option<fn()>> = const { Cell::new(None) };
}

pub fn watch(on_change: fn()) {
    ON_CHANGE.set(Some(on_change));
    match hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0) {
        Some(foreground) => FOREGROUND_HOOK.set(Some(foreground)),
        None => eprintln!("foreground changes cannot be watched"),
    }
}

pub fn unwatch() {
    if let Some(foreground) = FOREGROUND_HOOK.take() {
        unhook(foreground);
    }
    for app in APPS.take() {
        unhook(app.hook);
    }
}

pub fn refresh() -> Vec<HMONITOR> {
    let foreground = unsafe { GetForegroundWindow() };

    APPS.with_borrow_mut(|apps| {
        forget(apps, |app| filled_monitor(app.window) != Some(app.monitor));

        if foreground.is_invalid() || is_shell_ui(foreground) {
            return monitors(apps);
        }
        match filled_monitor(foreground) {
            Some(monitor) => {
                if !apps.iter().any(|app| app.window == foreground) {
                    track(apps, foreground, monitor);
                }
            }
            None => {
                let monitor = monitor::of(foreground);
                forget(apps, |app| app.monitor == monitor);
            }
        }
        monitors(apps)
    })
}

fn track(apps: &mut Vec<FullscreenApp>, window: HWND, monitor: HMONITOR) {
    let Some(hook) = hook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, process_of(window)) else {
        return;
    };
    apps.push(FullscreenApp {
        window,
        monitor,
        hook,
    });
}

fn forget(apps: &mut Vec<FullscreenApp>, gone: impl Fn(&FullscreenApp) -> bool) {
    apps.retain(|app| {
        let keep = !gone(app);
        if !keep {
            unhook(app.hook);
        }
        keep
    });
}

fn monitors(apps: &[FullscreenApp]) -> Vec<HMONITOR> {
    apps.iter().map(|app| app.monitor).collect()
}

fn hook(first: u32, last: u32, process: u32) -> Option<HWINEVENTHOOK> {
    let hook = unsafe {
        SetWinEventHook(
            first,
            last,
            None,
            Some(on_event),
            process,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    (!hook.is_invalid()).then_some(hook)
}

fn unhook(hook: HWINEVENTHOOK) {
    let _ = unsafe { UnhookWinEvent(hook) };
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let relevant = event == EVENT_SYSTEM_FOREGROUND
        || (object == OBJID_WINDOW.0
            && APPS.with_borrow(|apps| apps.iter().any(|app| app.window == window)));
    if relevant {
        if let Some(on_change) = ON_CHANGE.get() {
            on_change();
        }
    }
}

fn filled_monitor(window: HWND) -> Option<HMONITOR> {
    let shown = unsafe {
        IsWindow(Some(window)).as_bool()
            && IsWindowVisible(window).as_bool()
            && !IsIconic(window).as_bool()
    };
    if !shown || is_cloaked(window) || is_shell_ui(window) {
        return None;
    }
    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32;
    if is_framed_maximized(unsafe { IsZoomed(window) }.as_bool(), style) {
        return None;
    }

    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect) }.ok()?;
    let monitor = monitor::of(window);
    let bounds = monitor::rect(monitor)?;

    covers(rect, bounds).then_some(monitor)
}

fn covers(rect: RECT, bounds: RECT) -> bool {
    rect.left <= bounds.left
        && rect.top <= bounds.top
        && rect.right >= bounds.right
        && rect.bottom >= bounds.bottom
}

// A maximized window with a frame overhangs the monitor by its invisible borders. Right after a
// shell change it also fills the whole monitor until Explorer moves it below the app bars, and
// nothing tells us when that happens.
fn is_framed_maximized(zoomed: bool, style: u32) -> bool {
    zoomed && (style & WS_CAPTION.0 == WS_CAPTION.0 || style & WS_THICKFRAME.0 != 0)
}

fn is_cloaked(window: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let result = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    result.is_ok() && cloaked != 0
}

fn is_shell_ui(window: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    if style & WS_EX_TOOLWINDOW.0 != 0 {
        return true;
    }
    process_of(window) == process_of(unsafe { GetShellWindow() })
}

fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::WS_POPUP;

    use super::*;

    const MONITOR: RECT = RECT {
        left: 0,
        top: 0,
        right: 2560,
        bottom: 1440,
    };

    #[test]
    fn a_window_the_size_of_the_monitor_covers_it() {
        assert!(covers(MONITOR, MONITOR));
    }

    #[test]
    fn a_window_larger_than_the_monitor_covers_it() {
        let rect = RECT {
            left: -8,
            top: -8,
            right: 2568,
            bottom: 1448,
        };
        assert!(covers(rect, MONITOR));
    }

    #[test]
    fn a_maximized_window_below_the_menu_bar_does_not_cover_it() {
        let rect = RECT { top: 32, ..MONITOR };
        assert!(!covers(rect, MONITOR));
    }

    #[test]
    fn a_maximized_window_with_a_frame_is_not_fullscreen() {
        assert!(is_framed_maximized(true, WS_CAPTION.0 | WS_THICKFRAME.0));
        assert!(is_framed_maximized(true, WS_THICKFRAME.0));
    }

    #[test]
    fn a_maximized_borderless_window_can_be_fullscreen() {
        assert!(!is_framed_maximized(true, WS_POPUP.0));
    }

    #[test]
    fn a_framed_window_that_is_not_maximized_can_be_fullscreen() {
        assert!(!is_framed_maximized(false, WS_CAPTION.0 | WS_THICKFRAME.0));
    }
}
