mod appbar;
mod backdrop;
mod display;
pub mod dock;
mod fade;
pub mod flyout;
mod fullscreen;
pub mod hidden_icons;
mod menubar;
mod monitor;
pub mod previews;
mod taskbar;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;
use std::{panic, thread};

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, Wry};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::services::config::Shell;
use crate::services::log;
use crate::services::settings::Settings;
use crate::services::wallpaper;

pub use backdrop::Backdrops;

// Windows sends several display messages per change, and DPI and work areas settle a bit later.
const DISPLAY_SETTLE_MS: u32 = 300;

// Going back to League of Legends hides its window and focuses its launcher for some 20 ms. Freeing
// the monitor right then would take the dock there and back, over the game.
const RELEASE_SETTLE_MS: u32 = 400;

// What the pages need to fade out (`--bar-fade` in `src/theme/tokens.css`), and a little more.
const LEAVE_MS: u32 = 260;

/// Tells the page of a bar whether it is to be seen, for it to fade in or out.
const IN_SIGHT_EVENT: &str = "in-sight-changed";

// How often a game is checked while there is one. It can take its size long after it comes to the
// front, or go to another monitor by itself, and no event tells without also firing for every move
// of the mouse.
const GAME_CHECK_MS: u32 = 1000;

// The longest the dock waits for Explorer to turn on the taskbar's auto-hide.
const TASKBAR_WAIT: Duration = Duration::from_secs(5);

/// WebView2 arguments for every Pane window. All webviews share one browser process and profile,
/// so they must use exactly the same arguments or creating the next one fails.
/// The first flag is Tauri's default, which any custom value replaces. One renderer for all
/// windows saves ~10 MB per extra window; the UI is light enough to share one JS thread.
pub const BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --renderer-process-limit=1";

const EVENTS: appbar::Events = appbar::Events {
    fullscreen: on_fullscreen_changed,
    display: on_display_changed,
    moved: repaint_backdrops,
    shell_restarted: rehide_taskbar,
};

/// The dock moving changes only what is behind the dock.
const DOCK_EVENTS: appbar::Events = appbar::Events {
    moved: repaint_dock_backdrop,
    ..EVENTS
};

static APP: OnceLock<AppHandle> = OnceLock::new();

thread_local! {
    static HIDDEN: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// The bars that are fading out, still to be hidden.
    static LEAVING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static LEAVE_TIMER: Cell<usize> = const { Cell::new(0) };
    static DISPLAY_TIMER: Cell<usize> = const { Cell::new(0) };
    static RELEASE_TIMER: Cell<usize> = const { Cell::new(0) };
    static GAME_TIMER: Cell<usize> = const { Cell::new(0) };
    static SYNCING: Cell<bool> = const { Cell::new(false) };
    static SYNC_AGAIN: Cell<bool> = const { Cell::new(false) };
    /// What the bottom of the screen is left to. `setup` starts as `Pane`: the settings come later.
    static SHELL: Cell<Shell> = const { Cell::new(Shell::Pane) };
}

/// Opens the log and starts hiding the Windows taskbar before any window exists, so that the wait
/// for Explorer runs while they are made. Registered right after the single-instance plugin: a
/// second launch has already exited by then, and must not touch the taskbar or the log of the first.
pub fn start_plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("desktop-start")
        .setup(|app, _| {
            APP.get_or_init(|| app.clone());
            if let Some(dir) = state_dir(app) {
                log::start(&dir);
            }
            watch_panics();
            hide_taskbar_in_background(app);
            Ok(())
        })
        .build()
}

pub fn setup(app: &AppHandle) {
    fullscreen::watch(on_fullscreen_changed);
    watch_display_from_dock(app);
    watch_wallpaper(app);
    dock::setup(app, DOCK_EVENTS);
    sync_monitors();
}

// Turning on the taskbar's auto-hide takes Explorer about 400 ms, and the windows are not worth
// waiting for it. The dock is: placed above the taskbar, it would drop when the taskbar goes.
fn hide_taskbar_in_background(app: &AppHandle) {
    let Some(dir) = state_dir(app) else {
        return;
    };
    taskbar::restore(&dir);
    dock::hold();
    let handle = app.clone();
    let worker_dir = dir.clone();
    let worker = thread::Builder::new()
        .name("taskbar".into())
        .spawn(move || {
            let pending = panic::catch_unwind(|| {
                let pending = taskbar::begin(&worker_dir)?;
                pending.apply().then_some(pending)
            })
            .unwrap_or(None);
            let finishing = handle.clone();
            let result = handle.run_on_main_thread(move || {
                if let Some(pending) = &pending {
                    if SHELL.get() == Shell::Windows {
                        taskbar::restore(&dir);
                    } else {
                        taskbar::finish(&dir, pending);
                    }
                }
                dock::release(&finishing);
            });
            if let Err(error) = result {
                log_error!("the taskbar could not be hidden: {error}");
            }
        });
    match worker {
        Ok(_) => release_dock_after(app, TASKBAR_WAIT),
        Err(error) => {
            log_error!("the taskbar thread could not start: {error}");
            dock::release(app);
        }
    }
}

// A Windows that never answers must not leave the dock as a single pixel.
fn release_dock_after(app: &AppHandle, wait: Duration) {
    let handle = app.clone();
    let spawned = thread::Builder::new()
        .name("dock-release".into())
        .spawn(move || {
            thread::sleep(wait);
            let released = handle.clone();
            let _ = handle.run_on_main_thread(move || dock::release(&released));
        });
    if let Err(error) = spawned {
        log_error!("the dock release could not be scheduled: {error}");
    }
}

/// Puts what the user chose into effect. Called from the thread that reads the file, and again
/// whenever it changes.
pub fn apply_settings(app: &AppHandle, settings: Settings) {
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        set_shell(&handle, settings.shell);
        dock::set_user_size(&handle, settings.dock_size);
        if fullscreen::set_enabled(settings.hide_in_fullscreen) {
            on_fullscreen_changed();
        }
    }) {
        log_error!("the settings could not be applied: {error}");
    }
}

// Leaving the bottom of the screen to Windows gives back the taskbar as the user had it and puts
// the dock away. Starting from Pane's own, `setup` has already hidden the taskbar and shown the dock.
fn set_shell(app: &AppHandle, shell: Shell) {
    if SHELL.replace(shell) == shell {
        return;
    }
    let Some(dir) = state_dir(app) else {
        return;
    };
    match shell {
        Shell::Windows => {
            // A dock hidden by a fullscreen app is not ours to show again when it is brought back.
            HIDDEN.with_borrow_mut(|hidden| hidden.remove(dock::LABEL));
            LEAVING.with_borrow_mut(|leaving| leaving.remove(dock::LABEL));
            dock::suspend(app);
            taskbar::cancel();
            taskbar::restore(&dir);
        }
        Shell::Pane => {
            taskbar::hide(&dir);
            dock::resume(app, DOCK_EVENTS);
        }
    }
    on_fullscreen_changed();
}

/// Shows or hides a window together with its WebView. Hiding only the window leaves WebView2
/// running as if the page were on screen: its timers keep firing and it never gets
/// `visibilitychange`.
pub fn set_visible(window: &WebviewWindow, visible: bool) -> tauri::Result<()> {
    let webview = window.with_webview(move |webview| {
        if let Err(error) = unsafe { webview.controller().SetIsVisible(visible) } {
            log_error!("a webview could not change visibility: {error}");
        }
    });
    // The window itself must still follow: callers track it as shown or hidden.
    if let Err(error) = webview {
        log_error!("a webview could not change visibility: {error}");
    }
    if !visible {
        return window.hide();
    }
    window.show()?;
    // Its page may have faded out before it was hidden.
    tell_in_sight(window, true);
    Ok(())
}

fn tell_in_sight(window: &WebviewWindow, in_sight: bool) {
    if let Err(error) = window.emit_to(window.label(), IN_SIGHT_EVENT, in_sight) {
        log_error!("{} could not be told to fade: {error}", window.label());
    }
}

fn watch_wallpaper(app: &AppHandle) {
    let app = app.clone();
    // The watch runs on its own thread, and the windows are read on the main one.
    let watched = wallpaper::watch(move || {
        if let Err(error) = app.run_on_main_thread(repaint_backdrops) {
            log_error!("the backdrops could not be repainted: {error}");
        }
    });
    if let Err(error) = watched {
        log_error!("wallpaper changes cannot be watched: {error}");
    }
}

pub fn teardown(app: &AppHandle) {
    display::unwatch();
    let timer = DISPLAY_TIMER.take();
    if timer != 0 {
        let _ = unsafe { KillTimer(None, timer) };
    }
    cancel_release();
    let timer = LEAVE_TIMER.take();
    if timer != 0 {
        let _ = unsafe { KillTimer(None, timer) };
    }
    cancel_game_checks();
    fullscreen::unwatch();
    menubar::unregister_all(app);
    dock::unregister(app);
    taskbar::cancel();
    if let Some(dir) = state_dir(app) {
        taskbar::restore(&dir);
    }
    log::info(format_args!("Pane exited"));
}

fn watch_panics() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        previous(info);
        log::panic(info);
        // Without its taskbars and without Pane the user would be left with no way to switch apps
        // until Explorer or Pane restarts. Only the main thread's panic ends the app.
        if thread::current().name() == Some("main")
            && let Some(dir) = APP.get().and_then(state_dir)
        {
            taskbar::restore(&dir);
        }
    }));
}

// Local, not roaming: what it keeps belongs to this machine.
fn state_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_local_data_dir()
        .inspect_err(|error| log_error!("the app data folder is unknown: {error}"))
        .ok()
}

// The menu bars hear display changes too, but there can be none of them (Windows listing no
// monitors at startup), and then no later change would ever sync them. The dock always exists.
fn watch_display_from_dock(app: &AppHandle) {
    let watched = app
        .get_webview_window(dock::LABEL)
        .and_then(|dock| dock.hwnd().ok())
        .is_some_and(|hwnd| display::watch(hwnd, on_display_changed));
    if !watched {
        log_error!("display changes cannot be watched from the dock");
    }
}

// Creating a WebView pumps messages while it waits, so a display timer can fire in the middle of
// a sync. Running a second sync there would create the same window twice.
fn sync_monitors() {
    let Some(app) = APP.get() else {
        return;
    };
    if SYNCING.replace(true) {
        SYNC_AGAIN.set(true);
        return;
    }
    // A bar recreated later with the same label must not be shown just because the old one was
    // hidden by us, before it has been registered and placed.
    let destroyed = menubar::sync(app, EVENTS);
    // The monitors may have new handles, and an app counted on an old one would cover none.
    fullscreen::release();
    dock::place(app, appbar::Reserve::Always);
    HIDDEN.with_borrow_mut(|hidden| hidden.retain(|label| !destroyed.contains(label)));
    LEAVING.with_borrow_mut(|leaving| leaving.retain(|label| !destroyed.contains(label)));
    backdrop::forget(app, &destroyed);
    SYNCING.set(false);

    if SYNC_AGAIN.take() {
        on_display_changed();
    }
    // Any bar may have a new size or monitor, and so a different strip of wallpaper behind it.
    backdrop::refresh(app);
    on_fullscreen_changed();
}

// Every bar hears the shell restart; after the first one it changes nothing.
fn rehide_taskbar() {
    if SHELL.get() == Shell::Windows {
        return;
    }
    if let Some(dir) = APP.get().and_then(state_dir) {
        taskbar::rehide(&dir);
    }
}

fn repaint_backdrops() {
    if let Some(app) = APP.get() {
        backdrop::refresh(app);
    }
}

fn repaint_dock_backdrop() {
    if let Some(app) = APP.get() {
        backdrop::refresh_dock(app);
    }
}

// Runs inside a window procedure, and a menu bar must not destroy itself from its own, so the
// work waits for a timer.
fn on_display_changed() {
    let timer = unsafe {
        SetTimer(
            None,
            DISPLAY_TIMER.get(),
            DISPLAY_SETTLE_MS,
            Some(on_display_settled),
        )
    };
    if timer == 0 {
        log_error!("display changes could not be scheduled");
    }
    DISPLAY_TIMER.set(timer);
}

unsafe extern "system" fn on_display_settled(_window: HWND, _msg: u32, timer: usize, _time: u32) {
    let _ = unsafe { KillTimer(None, timer) };
    DISPLAY_TIMER.set(0);
    queue_monitor_sync();
}

// Creating a WebView holds a lock of Tauri while it pumps messages. Outside the event loop, one that
// destroys a window waits for that lock on the same thread, forever. Timers run outside it, and
// `run_on_main_thread` runs at once if called from the main thread, so another thread calls it.
fn queue_monitor_sync() {
    let Some(app) = APP.get() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        if let Err(error) = app.run_on_main_thread(sync_monitors) {
            log_error!("the monitors could not be synced: {error}");
        }
    });
}

// Bars give way to a fullscreen app at once, and come back when it still looks gone a moment later.
fn on_fullscreen_changed() {
    let any_gone = fullscreen::refresh();
    fit_fullscreen();
    look_after_games();
    if !any_gone {
        cancel_release();
    } else if RELEASE_TIMER.get() == 0 {
        let timer = unsafe { SetTimer(None, 0, RELEASE_SETTLE_MS, Some(on_release_settled)) };
        if timer == 0 {
            log_error!("the end of a fullscreen app could not be scheduled");
        }
        RELEASE_TIMER.set(timer);
    }
}

fn look_after_games() {
    if !fullscreen::any_game() {
        cancel_game_checks();
    } else if GAME_TIMER.get() == 0 {
        fullscreen::straighten();
        let timer = unsafe { SetTimer(None, 0, GAME_CHECK_MS, Some(on_game_check)) };
        if timer == 0 {
            log_error!("the place of a game could not be watched");
        }
        GAME_TIMER.set(timer);
    }
}

fn cancel_game_checks() {
    let timer = GAME_TIMER.take();
    if timer != 0 {
        let _ = unsafe { KillTimer(None, timer) };
    }
}

unsafe extern "system" fn on_game_check(_window: HWND, _msg: u32, _timer: usize, _time: u32) {
    fullscreen::straighten();
    on_fullscreen_changed();
}

fn cancel_release() {
    let timer = RELEASE_TIMER.take();
    if timer != 0 {
        let _ = unsafe { KillTimer(None, timer) };
    }
}

unsafe extern "system" fn on_release_settled(_window: HWND, _msg: u32, _timer: usize, _time: u32) {
    cancel_release();
    fullscreen::release();
    fit_fullscreen();
    look_after_games();
}

fn fit_fullscreen() {
    let Some(app) = APP.get() else {
        return;
    };
    let covered = fullscreen::covered();
    // Before the loop, so that a dock that moves off a covered monitor is shown on the new one.
    dock::follow(app);

    for (label, window) in app.webview_windows() {
        // The flyout closes as soon as it loses focus, and must not come back on its own.
        if label == flyout::LABEL
            || (label == dock::LABEL && (dock::is_suspended() || !dock::is_placed()))
        {
            continue;
        }
        let Ok(hwnd) = window.hwnd() else {
            continue;
        };
        let cover = covered.contains(&monitor::of(hwnd));
        let visible = window.is_visible().unwrap_or(false);
        // A visible window was not hidden by us.
        if visible {
            HIDDEN.with_borrow_mut(|hidden| hidden.remove(&label));
        }
        let hidden_by_us = HIDDEN.with_borrow(|hidden| hidden.contains(&label));

        let leaving = LEAVING.with_borrow(|leaving| leaving.contains(&label));

        let result = if leaving && !cover {
            LEAVING.with_borrow_mut(|leaving| leaving.remove(&label));
            tell_in_sight(&window, true);
            Ok(())
        } else if cover && visible && !leaving {
            leave(&window);
            Ok(())
        } else if !cover && hidden_by_us {
            HIDDEN.with_borrow_mut(|hidden| hidden.remove(&label));
            set_visible(&window, true)
        } else {
            Ok(())
        };
        if let Err(error) = result {
            log_error!("{label} could not change visibility: {error}");
        }
    }
}

/// Lets the page of a bar fade out before its window is hidden.
fn leave(window: &WebviewWindow) {
    LEAVING.with_borrow_mut(|leaving| leaving.insert(window.label().to_owned()));
    tell_in_sight(window, false);
    let timer = unsafe { SetTimer(None, LEAVE_TIMER.get(), LEAVE_MS, Some(on_faded_out)) };
    LEAVE_TIMER.set(timer);
    if timer == 0 {
        log_error!("the end of a fade could not be scheduled");
        hide_faded_out();
    }
}

unsafe extern "system" fn on_faded_out(_window: HWND, _msg: u32, timer: usize, _time: u32) {
    let _ = unsafe { KillTimer(None, timer) };
    LEAVE_TIMER.set(0);
    hide_faded_out();
}

fn hide_faded_out() {
    let Some(app) = APP.get() else {
        return;
    };
    for label in LEAVING.take() {
        let Some(window) = app.get_webview_window(&label) else {
            continue;
        };
        if let Err(error) = set_visible(&window, false) {
            log_error!("{label} could not be hidden: {error}");
        }
        HIDDEN.with_borrow_mut(|hidden| hidden.insert(label));
    }
}
