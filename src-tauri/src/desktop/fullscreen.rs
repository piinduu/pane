use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GWL_STYLE,
    GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, IsZoomed, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WS_CAPTION, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_THICKFRAME,
};

use super::monitor;

#[derive(Clone, Copy)]
struct FullscreenApp {
    window: HWND,
    monitor: HMONITOR,
    hooks: [HWINEVENTHOOK; 2],
}

thread_local! {
    static APPS: RefCell<Vec<FullscreenApp>> = const { RefCell::new(Vec::new()) };
    static FOREGROUND_HOOK: Cell<Option<HWINEVENTHOOK>> = const { Cell::new(None) };
    static ON_CHANGE: Cell<Option<fn()>> = const { Cell::new(None) };
}

pub fn watch(on_change: fn()) {
    ON_CHANGE.set(Some(on_change));
    match hook(EVENT_SYSTEM_FOREGROUND, 0) {
        Some(foreground) => FOREGROUND_HOOK.set(Some(foreground)),
        None => eprintln!("foreground changes cannot be watched"),
    }
}

pub fn unwatch() {
    if let Some(foreground) = FOREGROUND_HOOK.take() {
        unhook(foreground);
    }
    for app in APPS.take() {
        app.hooks.into_iter().for_each(unhook);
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

// One hook per event: the range from DESTROY to HIDE also takes in SHOW, which fires for every
// tooltip and menu of the app and would wake Pane for nothing.
fn track(apps: &mut Vec<FullscreenApp>, window: HWND, monitor: HMONITOR) {
    // A process id of 0 means the window is already gone, and a hook on it would watch them all.
    let process = process_of(window);
    if process == 0 {
        return;
    }
    let Some(destroy) = hook(EVENT_OBJECT_DESTROY, process) else {
        return;
    };
    let Some(hide) = hook(EVENT_OBJECT_HIDE, process) else {
        unhook(destroy);
        return;
    };
    apps.push(FullscreenApp {
        window,
        monitor,
        hooks: [destroy, hide],
    });
}

fn forget(apps: &mut Vec<FullscreenApp>, gone: impl Fn(&FullscreenApp) -> bool) {
    apps.retain(|app| {
        let keep = !gone(app);
        if !keep {
            app.hooks.into_iter().for_each(unhook);
        }
        keep
    });
}

fn monitors(apps: &[FullscreenApp]) -> Vec<HMONITOR> {
    apps.iter().map(|app| app.monitor).collect()
}

fn hook(event: u32, process: u32) -> Option<HWINEVENTHOOK> {
    let hook = unsafe {
        SetWinEventHook(
            event,
            event,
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
    let framed_maximized = is_framed_maximized(unsafe { IsZoomed(window) }.as_bool(), style);

    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect) }.ok()?;
    let monitor = monitor::of(window);
    let bounds = monitor::rect(monitor)?;

    fills(rect, bounds, framed_maximized).then_some(monitor)
}

// A maximized window with a frame overhangs the monitor by its invisible borders. Right after a
// shell change it covers the whole monitor that way until Explorer moves it below the app bars,
// and nothing tells us when that happens. Only one that fits the monitor exactly has dropped its
// borders to go fullscreen (a Store app entering fullscreen from maximized, for example).
fn fills(rect: RECT, bounds: RECT, framed_maximized: bool) -> bool {
    if framed_maximized {
        rect == bounds
    } else {
        covers(rect, bounds)
    }
}

fn covers(rect: RECT, bounds: RECT) -> bool {
    rect.left <= bounds.left
        && rect.top <= bounds.top
        && rect.right >= bounds.right
        && rect.bottom >= bounds.bottom
}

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
    let ex_style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    is_shell_surface(&class_name(window), ex_style)
}

// Matched by window and not by process: File Explorer windows run in the shell's explorer.exe,
// while Start, Search and notifications run in their own hosts. The taskbars, Task View, Alt+Tab,
// Quick Settings and widgets are tool windows; Start, Search and notifications are topmost
// CoreWindows, unlike the CoreWindow of a regular Store app.
fn is_shell_surface(class: &str, ex_style: u32) -> bool {
    ex_style & WS_EX_TOOLWINDOW.0 != 0
        || matches!(class, "Progman" | "WorkerW")
        || (class == "Windows.UI.Core.CoreWindow" && ex_style & WS_EX_TOPMOST.0 != 0)
}

fn class_name(window: HWND) -> String {
    // Longer class names are cut off, which is fine: none of the ones we look for is that long.
    let mut buffer = [0u16; 64];
    let len = unsafe { GetClassNameW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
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
        assert!(covers(OVERHANGING, MONITOR));
    }

    #[test]
    fn a_maximized_window_below_the_menu_bar_does_not_cover_it() {
        let rect = RECT { top: 32, ..MONITOR };
        assert!(!covers(rect, MONITOR));
    }

    const OVERHANGING: RECT = RECT {
        left: -8,
        top: -8,
        right: 2568,
        bottom: 1448,
    };

    #[test]
    fn maximized_windows_with_a_frame_are_framed_maximized() {
        assert!(is_framed_maximized(true, WS_CAPTION.0 | WS_THICKFRAME.0));
        assert!(is_framed_maximized(true, WS_THICKFRAME.0));
        assert!(!is_framed_maximized(true, WS_POPUP.0));
        assert!(!is_framed_maximized(false, WS_CAPTION.0 | WS_THICKFRAME.0));
    }

    #[test]
    fn a_framed_maximized_window_overhanging_the_monitor_does_not_fill_it() {
        assert!(!fills(OVERHANGING, MONITOR, true));
    }

    #[test]
    fn a_framed_maximized_window_that_fits_the_monitor_fills_it() {
        assert!(fills(MONITOR, MONITOR, true));
    }

    #[test]
    fn a_borderless_window_overhanging_the_monitor_fills_it() {
        assert!(fills(OVERHANGING, MONITOR, false));
    }

    #[test]
    fn tool_windows_are_shell_ui() {
        assert!(is_shell_surface("Shell_TrayWnd", WS_EX_TOOLWINDOW.0));
        assert!(is_shell_surface(
            "XamlExplorerHostIslandWindow",
            WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0
        ));
    }

    #[test]
    fn the_desktop_is_shell_ui() {
        assert!(is_shell_surface("Progman", 0));
        assert!(is_shell_surface("WorkerW", 0));
    }

    #[test]
    fn start_and_search_are_shell_ui() {
        assert!(is_shell_surface(
            "Windows.UI.Core.CoreWindow",
            WS_EX_TOPMOST.0
        ));
    }

    #[test]
    fn file_explorer_and_store_apps_are_not_shell_ui() {
        assert!(!is_shell_surface("CabinetWClass", 0));
        assert!(!is_shell_surface("Windows.UI.Core.CoreWindow", 0));
        assert!(!is_shell_surface("ApplicationFrameWindow", 0));
    }
}
