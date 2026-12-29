//! The apps that keep a monitor for themselves: the ones in fullscreen, and games, whose windows
//! count at any size.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZESTART,
    EVENT_SYSTEM_MOVESIZEEND, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, IsIconic, IsWindow, IsWindowVisible, IsZoomed, OBJID_WINDOW, SWP_ASYNCWINDOWPOS,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WS_CAPTION, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_THICKFRAME,
};

use super::monitor;
use crate::services::games::is_game;
use crate::services::window::{class_name, is_cloaked, process_of};

/// A monitor that a window keeps for itself.
#[derive(Clone, Copy)]
struct Hold {
    monitor: HMONITOR,
    /// A game keeps it at any size, another app only while it covers it.
    game: bool,
}

/// A window that keeps a monitor, and what tells when it stops.
struct Holder {
    window: HWND,
    hold: Hold,
    /// Times in a row that it has been moved back to its monitor's corner.
    moves: u8,
    _hooks: Hooks,
}

struct Hooks(Vec<HWINEVENTHOOK>);

impl Drop for Hooks {
    fn drop(&mut self) {
        self.0.iter().copied().for_each(unhook);
    }
}

// One hook per event: the range from DESTROY to HIDE also takes in SHOW, which fires for every
// tooltip and menu of the app and would wake Pane for nothing.
const APP_EVENTS: [u32; 4] = [
    EVENT_OBJECT_DESTROY,
    EVENT_OBJECT_HIDE,
    // A game that minimizes itself after losing focus to another monitor fires neither DESTROY nor
    // HIDE, and by then the foreground has already moved on.
    EVENT_SYSTEM_MINIMIZESTART,
    // A game in a window dragged to another monitor keeps the focus.
    EVENT_SYSTEM_MOVESIZEEND,
];

// A game that still is not in place after this many moves wants to be where it is.
const MAX_MOVES: u8 = 5;

thread_local! {
    static APPS: RefCell<Vec<Holder>> = const { RefCell::new(Vec::new()) };
    static FOREGROUND_HOOK: Cell<Option<HWINEVENTHOOK>> = const { Cell::new(None) };
    static ON_CHANGE: Cell<Option<fn()>> = const { Cell::new(None) };
    /// Whether fullscreen apps and games are looked for at all. The user can turn it off.
    static ENABLED: Cell<bool> = const { Cell::new(true) };
}

pub fn watch(on_change: fn()) {
    ON_CHANGE.set(Some(on_change));
    match hook(EVENT_SYSTEM_FOREGROUND, 0) {
        Some(foreground) => FOREGROUND_HOOK.set(Some(foreground)),
        None => log_error!("foreground changes cannot be watched"),
    }
}

pub fn unwatch() {
    if let Some(foreground) = FOREGROUND_HOOK.take() {
        unhook(foreground);
    }
    APPS.take();
}

/// Looks for fullscreen apps and games again, or stops looking and forgets the ones it knew. Says
/// whether that changed anything.
pub fn set_enabled(enabled: bool) -> bool {
    if ENABLED.replace(enabled) == enabled {
        return false;
    }
    if !enabled {
        APPS.take();
    }
    true
}

/// The monitors that a fullscreen app or a game keeps as of the last `refresh` or `release`.
pub fn covered() -> Vec<HMONITOR> {
    APPS.with_borrow(|apps| monitors(apps))
}

/// Counts the app in front if it is fullscreen or a game, and tells whether one already counted
/// looks gone. That one still counts until `release`.
pub fn refresh() -> bool {
    if !ENABLED.get() {
        return false;
    }
    let foreground = unsafe { GetForegroundWindow() };
    let held = hold_of(foreground);
    let taken_over = taken_over_monitor(foreground, held);

    APPS.with_borrow_mut(|apps| {
        if let Some(hold) = held
            && !apps.iter().any(|app| app.window == foreground)
        {
            track(apps, foreground, hold);
        }
        apps.iter().any(|app| is_gone(app, taken_over))
    })
}

/// Stops counting the apps that are gone.
pub fn release() {
    let foreground = unsafe { GetForegroundWindow() };
    let taken_over = taken_over_monitor(foreground, hold_of(foreground));
    APPS.with_borrow_mut(|apps| apps.retain(|app| !is_gone(app, taken_over)));
    // One that has only changed monitor is counted again on its new one.
    refresh();
}

pub fn any_game() -> bool {
    APPS.with_borrow(|apps| apps.iter().any(|app| app.hold.game))
}

/// Moves back the games that Windows has pushed below the menu bar.
pub fn straighten() {
    let mut pushed = Vec::new();
    APPS.with_borrow_mut(|apps| {
        for app in apps.iter_mut().filter(|app| app.hold.game) {
            let monitor = app.hold.monitor;
            let (Some(rect), Some(bounds), Some(work_area)) = (
                window_rect(app.window),
                monitor::rect(monitor),
                monitor::work_area(monitor),
            ) else {
                continue;
            };
            // One on its way to another monitor is still held on the old one for a moment.
            let in_its_monitor = is_on_screen(app.window) && monitor::of(app.window) == monitor;
            if !in_its_monitor || !is_pushed(rect, bounds, work_area) {
                app.moves = 0;
            } else if app.moves < MAX_MOVES {
                app.moves += 1;
                pushed.push((app.window, bounds));
            }
        }
    });
    for (window, bounds) in pushed {
        // Fails for a game that runs as administrator, which then stays where it is.
        let _ = unsafe {
            SetWindowPos(
                window,
                None,
                bounds.left,
                bounds.top,
                0,
                0,
                // Async: a game that is loading must not hold up the bars.
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            )
        };
    }
}

fn is_gone(app: &Holder, taken_over: Option<HMONITOR>) -> bool {
    !still_holds(app) || taken_over == Some(app.hold.monitor)
}

/// The monitor where the user has moved on to `foreground`, a window that does not keep it.
fn taken_over_monitor(foreground: HWND, held: Option<Hold>) -> Option<HMONITOR> {
    let is_regular_window = !foreground.is_invalid()
        && !is_shell_ui(foreground)
        && !window_rect(foreground).is_some_and(is_collapsed)
        && held.is_none();
    is_regular_window.then(|| monitor::of(foreground))
}

fn track(apps: &mut Vec<Holder>, window: HWND, hold: Hold) {
    // A process id of 0 means the window is already gone, and a hook on it would watch them all.
    let process = process_of(window);
    if process == 0 {
        return;
    }
    let mut hooks = Hooks(Vec::with_capacity(APP_EVENTS.len()));
    for event in APP_EVENTS {
        let Some(app_hook) = hook(event, process) else {
            return;
        };
        hooks.0.push(app_hook);
    }
    apps.push(Holder {
        window,
        hold,
        moves: 0,
        _hooks: hooks,
    });
}

fn monitors(apps: &[Holder]) -> Vec<HMONITOR> {
    apps.iter().map(|app| app.hold.monitor).collect()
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

// Some games get a title bar when they lose the focus, and then look like a maximized window with a
// frame, although they still fill the monitor. Others collapse. Only the foreground window is held
// to `fills`.
fn still_holds(app: &Holder) -> bool {
    let Hold { monitor, game } = app.hold;
    let (Some(rect), Some(bounds)) = (window_rect(app.window), monitor::rect(monitor)) else {
        return false;
    };
    is_on_screen(app.window)
        && (covers(rect, bounds)
            || is_collapsed(rect)
            || (game && monitor::of(app.window) == monitor))
}

// Watch_Dogs in borderless mode is as big as the monitor, but starts at the bottom of the menu bar,
// so its last rows are off the screen.
fn is_pushed(rect: RECT, bounds: RECT, work_area: RECT) -> bool {
    let size = |rect: RECT| (rect.right - rect.left, rect.bottom - rect.top);
    size(rect) == size(bounds)
        && rect.left == bounds.left
        && rect.top > bounds.top
        && rect.top <= work_area.top
}

// League of Legends in exclusive fullscreen shrinks its window to a single pixel while it is
// switched away from, and grows it back later, instead of minimizing.
fn is_collapsed(rect: RECT) -> bool {
    rect.right - rect.left <= 1 && rect.bottom - rect.top <= 1
}

fn window_rect(window: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect) }.ok()?;
    Some(rect)
}

fn is_on_screen(window: HWND) -> bool {
    let shown = unsafe {
        IsWindow(Some(window)).as_bool()
            && IsWindowVisible(window).as_bool()
            && !IsIconic(window).as_bool()
    };
    shown && !is_cloaked(window)
}

fn hold_of(window: HWND) -> Option<Hold> {
    if !is_on_screen(window) || is_shell_ui(window) {
        return None;
    }
    let game = is_game(window);
    (game || fills_monitor(window)).then(|| Hold {
        monitor: monitor::of(window),
        game,
    })
}

fn fills_monitor(window: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32;
    let framed_maximized = is_framed_maximized(unsafe { IsZoomed(window) }.as_bool(), style);

    let (Some(rect), Some(bounds)) = (window_rect(window), monitor::rect(monitor::of(window)))
    else {
        return false;
    };
    fills(rect, bounds, framed_maximized)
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

fn is_shell_ui(window: HWND) -> bool {
    let ex_style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    is_shell_surface(&class_name(window), ex_style)
}

// Matched by window and not by process: File Explorer windows run in the shell's explorer.exe,
// while Start, Search and notifications run in their own hosts. The taskbars, Task View, Alt+Tab,
// Quick Settings and widgets are tool windows; ForegroundStaging is an empty window that takes the
// foreground for a moment during Alt+Tab; Start, Search and notifications are topmost
// CoreWindows, unlike the CoreWindow of a regular Store app.
fn is_shell_surface(class: &str, ex_style: u32) -> bool {
    ex_style & WS_EX_TOOLWINDOW.0 != 0
        || matches!(class, "Progman" | "WorkerW" | "ForegroundStaging")
        || (class == "Windows.UI.Core.CoreWindow" && ex_style & WS_EX_TOPMOST.0 != 0)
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

    const WORK_AREA: RECT = RECT {
        left: 0,
        top: 32,
        right: 2560,
        bottom: 1340,
    };

    #[test]
    fn turning_the_search_off_reports_a_change_once() {
        assert!(set_enabled(false));
        assert!(!set_enabled(false));
        assert!(set_enabled(true));
    }

    #[test]
    fn nothing_is_covered_while_the_search_is_off() {
        set_enabled(false);

        assert!(!refresh());
        assert!(covered().is_empty());
    }

    #[test]
    fn a_window_of_one_pixel_is_collapsed() {
        let pixel = RECT {
            left: 0,
            top: 32,
            right: 1,
            bottom: 33,
        };
        assert!(is_collapsed(pixel));
        assert!(!is_collapsed(MONITOR));
        assert!(!is_collapsed(RECT {
            right: 200,
            ..pixel
        }));
    }

    #[test]
    fn a_game_as_big_as_the_monitor_but_below_the_menu_bar_is_pushed() {
        let below = RECT {
            top: 32,
            bottom: 1472,
            ..MONITOR
        };
        assert!(is_pushed(below, MONITOR, WORK_AREA));
        assert!(!is_pushed(MONITOR, MONITOR, WORK_AREA));
    }

    #[test]
    fn a_game_that_the_user_has_moved_is_not_pushed() {
        let moved = |x, y| RECT {
            left: MONITOR.left + x,
            top: MONITOR.top + y,
            right: MONITOR.right + x,
            bottom: MONITOR.bottom + y,
        };
        assert!(!is_pushed(moved(200, 32), MONITOR, WORK_AREA));
        assert!(!is_pushed(moved(0, 300), MONITOR, WORK_AREA));
        assert!(!is_pushed(moved(-1920, 0), MONITOR, WORK_AREA));
    }

    #[test]
    fn a_game_in_a_smaller_window_is_not_pushed() {
        assert!(!is_pushed(WORK_AREA, MONITOR, WORK_AREA));
    }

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
    fn the_window_alt_tab_passes_through_is_shell_ui() {
        assert!(is_shell_surface("ForegroundStaging", 0));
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
