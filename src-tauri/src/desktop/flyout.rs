//! The flyout of the menu bar: one window for every bar and every widget, opened under the bar
//! that asks for it with the panel of the widget that was clicked.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use ts_rs::TS;
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use super::monitor;
use crate::services::{hidden_icons, pages, window};

pub const LABEL: &str = "flyout";
const PANEL_EVENT: &str = "flyout-panel-changed";
const OPENED_EVENT: &str = "flyout-opened";
const CLOSED_EVENT: &str = "flyout-closed";

// Logical pixels. The page draws the panel inside the window and leaves the margins for its
// shadow (`--flyout-inset` in `src/theme/tokens.css` holds the same values).
const MARGIN_TOP: f64 = 4.0;
const MARGIN_SIDE: f64 = 16.0;
const MARGIN_BOTTOM: f64 = 24.0;
/// Between the bottom of the bar and the top of the panel.
pub(super) const GAP: f64 = 6.0;
/// Closest the panel gets to the sides of the monitor.
pub(super) const EDGE: f64 = 8.0;

/// A WebView costs ~30 MB even while hidden (measured in release), so the flyout only exists
/// while it is used. It is kept this long after closing, so that opening it again is instant.
const KEEP_CLOSED: Duration = Duration::from_secs(20);
/// How long the page has, once closed, to draw itself empty before it stops drawing. WebView2 shows
/// the last frame it drew for an instant when it is shown again.
const CLEAR: Duration = Duration::from_millis(200);
/// Most a panel can grow below its size, for a list it unfolds. Logical pixels.
const MAX_GROWTH: f64 = 400.0;
/// A press on a widget takes the focus from the flyout, and its click comes this soon after.
const CLICK_AFTER_PRESS: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Panel {
    Media,
    Network,
    Volume,
    ControlCenter,
    Pane,
}

impl Panel {
    /// Width and height of the panel in logical pixels, without the margins for its shadow.
    fn size(self) -> (f64, f64) {
        match self {
            Self::Media => (320.0, 188.0),
            Self::Network => (300.0, 108.0),
            Self::Volume => (300.0, 92.0),
            // The grid of `ControlCenterFlyout.vue`: two rows of tiles and the sound below.
            Self::ControlCenter => (320.0, 222.0),
            // The list of `PaneFlyout.vue`: six rows, two separators and its padding, which come to
            // 214 (`--pane-menu-*` in `src/theme/tokens.css`), with a little room for a rounded scale.
            // Its confirmation fits the same.
            Self::Pane => (220.0, 216.0),
        }
    }

    /// Whether its glass is the wallpaper under it, as the dock's. The media panel has its cover.
    pub fn shows_wallpaper(self) -> bool {
        self != Self::Media
    }

    /// Size of the window that holds the panel, grown by `growth` below, margins included, in
    /// logical pixels.
    fn window_size(self, growth: f64) -> (f64, f64) {
        let (width, height) = self.size();
        (
            width + 2.0 * MARGIN_SIDE,
            height + growth + MARGIN_TOP + MARGIN_BOTTOM,
        )
    }
}

/// Counts openings and closings. A destroy scheduled at one closing is cancelled by any later one.
static CHANGES: AtomicU64 = AtomicU64::new(0);

/// Label of the bar that opened the flyout. Held while opening, and while a closed one stops drawing
/// or is destroyed, so that neither can happen to the window that is being opened. The main thread
/// never takes it: they all hold it while waiting for the main thread to run their window calls.
static OPENED_FROM: Mutex<Option<String>> = Mutex::new(None);

/// The panel the page shows. Apart from `OPENED_FROM` because the page reads it from a command
/// that runs on the main thread. Never held while taking `OPENED_FROM`.
static SHOWN: Mutex<Panel> = Mutex::new(Panel::Media);

/// When the flyout last closed because another window of Pane took the focus.
static CLOSED_FOR_PANE: Mutex<Option<Instant>> = Mutex::new(None);

/// Opens `panel` under `bar`, centred on the widget that spans `left`..`right` (logical pixels
/// from the bar's left edge). If that panel is already open under that bar, closes it instead;
/// if another one is open, shows `panel` in its place. Creating the window waits for the event
/// loop, so this must not run on the main thread.
pub fn toggle(
    app: &AppHandle,
    bar: &WebviewWindow,
    panel: Panel,
    left: f64,
    right: f64,
) -> tauri::Result<()> {
    if let Err(error) = hidden_icons::close() {
        log_error!("the hidden icons could not be closed: {error}");
    }
    pages::close_focused_system_page();
    let mut opened_from = opened_from();
    let existing = app.get_webview_window(LABEL);
    let visible = match &existing {
        Some(flyout) => flyout.is_visible()?,
        None => false,
    };
    // The press of this same click may have closed the flyout already.
    let just_closed = closed_for_pane()
        .take()
        .is_some_and(|closed| closed.elapsed() < CLICK_AFTER_PRESS);
    if closes(
        visible || just_closed,
        opened_from.as_deref(),
        self::panel(),
        bar.label(),
        panel,
    ) {
        close(app);
        return Ok(());
    }
    CHANGES.fetch_add(1, Ordering::SeqCst);
    // Before the window is created, so that a page that is still loading reads the new panel.
    show_panel(app, panel);
    let flyout = match existing {
        Some(flyout) => flyout,
        None => create(app, panel)?,
    };
    *opened_from = Some(bar.label().to_owned());

    let scale = bar.scale_factor()?;
    let origin = bar.outer_position()?;
    let size = bar.outer_size()?;
    let position = place(
        origin.x,
        origin.y + size.height as i32,
        size.width,
        scale,
        panel,
        left,
        right,
    );
    let (width, height) = panel.window_size(0.0);
    let size = PhysicalSize::new(
        physical(width, scale) as u32,
        physical(height, scale) as u32,
    );
    // Moving to a monitor with another scale makes Windows resize the window to keep its logical
    // size, and that resize can shift it, so it is placed again once it has the right size.
    flyout.set_position(position)?;
    flyout.set_size(size)?;
    flyout.set_position(position)?;
    if panel.shows_wallpaper() {
        super::backdrop::refresh_flyout(app);
    }
    show(app, &flyout)?;
    flyout.set_focus()
}

/// Shows the window and tells the page, in one step on the main thread: a `close` in between would
/// leave the flyout open with nothing in it.
fn show(app: &AppHandle, flyout: &WebviewWindow) -> tauri::Result<()> {
    let flyout = flyout.clone();
    app.run_on_main_thread(move || {
        tell(flyout.app_handle(), OPENED_EVENT);
        if let Err(error) = super::set_visible(&flyout, true) {
            log_error!("the flyout could not be shown: {error}");
        }
    })
}

fn tell(app: &AppHandle, event: &str) {
    if let Err(error) = app.emit_to(LABEL, event, ()) {
        log_error!("{event} could not be sent: {error}");
    }
}

/// Grows the open `panel` by `by` logical pixels below its size, for a list it unfolds, or back
/// to its size with 0. Ignored if the flyout is closed or shows another panel by now: showing a
/// panel always starts it at its size.
pub fn grow(app: &AppHandle, panel: Panel, by: f64) -> tauri::Result<()> {
    let _opening = opened_from();
    let Some(flyout) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    if self::panel() != panel || !flyout.is_visible()? {
        return Ok(());
    }
    let scale = flyout.scale_factor()?;
    let top = flyout.outer_position()?.y;
    let (_, height) = panel.window_size(0.0);
    let room = monitor::rect(monitor::of(flyout.hwnd()?)).map_or(MAX_GROWTH, |monitor| {
        f64::from(monitor.bottom - top) / scale - height
    });
    let (width, height) = panel.window_size(growth_within(by, room));
    flyout.set_size(PhysicalSize::new(
        physical(width, scale) as u32,
        physical(height, scale) as u32,
    ))?;
    if panel.shows_wallpaper() {
        super::backdrop::refresh_flyout(app);
    }
    Ok(())
}

/// `by`, kept within `MAX_GROWTH` and the `room` left down to the bottom of the monitor.
fn growth_within(by: f64, room: f64) -> f64 {
    if by.is_finite() {
        by.clamp(0.0, MAX_GROWTH.min(room).max(0.0))
    } else {
        0.0
    }
}

/// Where the panel is drawn inside the flyout window, in physical screen pixels.
pub fn panel_rect(flyout: &WebviewWindow) -> Option<RECT> {
    let scale = flyout.scale_factor().ok()?;
    let position = flyout.outer_position().ok()?;
    let size = flyout.outer_size().ok()?;
    Some(RECT {
        left: position.x + physical(MARGIN_SIDE, scale),
        top: position.y + physical(MARGIN_TOP, scale),
        right: position.x + size.width as i32 - physical(MARGIN_SIDE, scale),
        bottom: position.y + size.height as i32 - physical(MARGIN_BOTTOM, scale),
    })
}

/// The panel the flyout shows, or showed last.
pub fn panel() -> Panel {
    *shown_panel()
}

/// Closes the flyout if it shows `panel`, for a panel that has nothing left to show. Holds the
/// lock of `toggle`, so it cannot close a panel that a click is opening in its place. Must not
/// run on the main thread.
pub fn close_if_showing(app: &AppHandle, panel: Panel) {
    let _opening = opened_from();
    if self::panel() == panel {
        close(app);
    }
}

/// Hides the flyout, and destroys it if it is not opened again soon. Runs on any thread.
pub fn close(app: &AppHandle) {
    let Some(flyout) = app.get_webview_window(LABEL) else {
        return;
    };
    if !flyout.is_visible().unwrap_or(false) {
        return;
    }
    // Told before it is hidden, so that an opening from another thread always has the last word.
    tell(app, CLOSED_EVENT);
    // Only the window for now: Windows fades it out, with the panel still in it.
    if let Err(error) = flyout.hide() {
        log_error!("the flyout could not be closed: {error}");
    }
    destroy_later(app);
}

/// Closes the flyout. When a bar or the dock took the focus, the press may be the start of a
/// click on the widget of the same panel, which must leave it closed rather than open it again.
pub fn lost_focus(app: &AppHandle) {
    let focused = unsafe { GetForegroundWindow() };
    let to_pane = window::process_of(focused) == std::process::id();
    *closed_for_pane() = to_pane.then(Instant::now);
    close(app);
}

/// Whether a click on the widget of `panel` in `bar` closes the flyout rather than opening it.
fn closes(visible: bool, opened_from: Option<&str>, shown: Panel, bar: &str, panel: Panel) -> bool {
    visible && opened_from == Some(bar) && shown == panel
}

fn opened_from() -> MutexGuard<'static, Option<String>> {
    OPENED_FROM.lock().unwrap_or_else(PoisonError::into_inner)
}

fn closed_for_pane() -> MutexGuard<'static, Option<Instant>> {
    CLOSED_FOR_PANE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn shown_panel() -> MutexGuard<'static, Panel> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn show_panel(app: &AppHandle, panel: Panel) {
    *shown_panel() = panel;
    if let Err(error) = app.emit_to(LABEL, PANEL_EVENT, panel) {
        log_error!("the flyout panel could not be sent: {error}");
    }
}

fn create(app: &AppHandle, panel: Panel) -> tauri::Result<WebviewWindow> {
    let (width, height) = panel.window_size(0.0);
    // Transparent until the page has drawn, so it never flashes an empty panel.
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("flyout.html".into()))
        .title("Pane flyout")
        .inner_size(width, height)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .additional_browser_args(super::BROWSER_ARGS)
        .build()
}

/// The flyout, if nothing has opened or closed it since `closing`. Call it holding `OPENED_FROM`.
fn still_closed(app: &AppHandle, closing: u64) -> Option<WebviewWindow> {
    if CHANGES.load(Ordering::SeqCst) != closing {
        return None;
    }
    app.get_webview_window(LABEL)
        .filter(|flyout| !flyout.is_visible().unwrap_or(true))
}

fn destroy_later(app: &AppHandle) {
    let closing = CHANGES.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    let spawned = thread::Builder::new()
        .name("flyout-close".into())
        .spawn(move || {
            thread::sleep(CLEAR);
            {
                let _opening = opened_from();
                let Some(flyout) = still_closed(&app, closing) else {
                    return;
                };
                if let Err(error) = super::set_visible(&flyout, false) {
                    log_error!("the flyout could not stop drawing: {error}");
                }
            }
            thread::sleep(KEEP_CLOSED);
            let mut opened_from = opened_from();
            let Some(flyout) = still_closed(&app, closing) else {
                return;
            };
            *opened_from = None;
            // destroy() skips CloseRequested, which would quit the whole app.
            if let Err(error) = flyout.destroy() {
                log_error!("the flyout could not be destroyed: {error}");
            }
            super::backdrop::forget(&app, &[LABEL.to_owned()]);
        });
    if let Err(error) = spawned {
        log_error!("the flyout cannot be destroyed later: {error}");
    }
}

/// Top-left corner of the window that holds `panel`, in physical pixels, for a bar at
/// `bar_left` whose bottom edge is at `bar_bottom`.
fn place(
    bar_left: i32,
    bar_bottom: i32,
    bar_width: u32,
    scale: f64,
    panel: Panel,
    left: f64,
    right: f64,
) -> PhysicalPosition<i32> {
    let width = f64::from(bar_width) / scale;
    let (panel_width, _) = panel.size();
    let centred = (left + right) / 2.0 - panel_width / 2.0;
    let panel_left = centred.min(width - EDGE - panel_width).max(EDGE);
    PhysicalPosition::new(
        bar_left + physical(panel_left - MARGIN_SIDE, scale),
        bar_bottom + physical(GAP - MARGIN_TOP, scale),
    )
}

pub(super) fn physical(logical: f64, scale: f64) -> i32 {
    (logical * scale).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_grows_within_limits() {
        assert_eq!(growth_within(120.0, 1000.0), 120.0);
        assert_eq!(growth_within(-5.0, 1000.0), 0.0);
        assert_eq!(growth_within(5000.0, 1000.0), MAX_GROWTH);
        assert_eq!(growth_within(f64::NAN, 1000.0), 0.0);
    }

    #[test]
    fn a_panel_grows_no_further_than_the_bottom_of_the_monitor() {
        assert_eq!(growth_within(300.0, 120.0), 120.0);
        assert_eq!(growth_within(300.0, -20.0), 0.0);
    }

    #[test]
    fn every_panel_but_media_shows_the_wallpaper() {
        assert!(!Panel::Media.shows_wallpaper());
        assert!(Panel::Network.shows_wallpaper());
        assert!(Panel::Volume.shows_wallpaper());
        assert!(Panel::ControlCenter.shows_wallpaper());
        assert!(Panel::Pane.shows_wallpaper());
    }

    #[test]
    fn panel_is_centred_under_the_widget() {
        let position = place(0, 32, 1920, 1.0, Panel::Media, 1400.0, 1600.0);

        assert_eq!(position, PhysicalPosition::new(1340 - 16, 32 + 2));
    }

    #[test]
    fn panel_stays_inside_the_monitor() {
        let near_right = place(0, 32, 1920, 1.0, Panel::Media, 1800.0, 1910.0);
        let near_left = place(0, 32, 1920, 1.0, Panel::Media, 0.0, 40.0);
        // The name of the Pane menu sits at the left end of the bar.
        let pane_menu = place(0, 32, 1920, 1.0, Panel::Pane, 4.0, 48.0);

        assert_eq!(near_right.x, 1920 - 8 - 320 - 16);
        assert_eq!(near_left.x, 8 - 16);
        assert_eq!(pane_menu.x, 8 - 16);
    }

    #[test]
    fn placement_follows_the_scale_and_the_monitor_origin() {
        // A 2560 px wide monitor at 125 %, to the left of the primary one.
        let position = place(-2560, 40, 2560, 1.25, Panel::Media, 1000.0, 1200.0);

        assert_eq!(
            position.x,
            -2560 + ((940.0 - 16.0) * 1.25_f64).round() as i32
        );
        assert_eq!(position.y, 40 + (2.0 * 1.25_f64).round() as i32);
    }

    #[test]
    fn the_window_leaves_room_around_the_panel_for_its_shadow() {
        assert_eq!(Panel::Media.window_size(0.0), (320.0 + 32.0, 188.0 + 28.0));
        assert_eq!(
            Panel::Network.window_size(0.0),
            (300.0 + 32.0, 108.0 + 28.0)
        );
        assert_eq!(Panel::Volume.window_size(0.0), (300.0 + 32.0, 92.0 + 28.0));
        assert_eq!(Panel::Pane.window_size(0.0), (220.0 + 32.0, 216.0 + 28.0));
    }

    #[test]
    fn a_click_on_the_open_panel_closes_it() {
        let open = Some("menubar-DISPLAY1");

        assert!(closes(
            true,
            open,
            Panel::Media,
            "menubar-DISPLAY1",
            Panel::Media
        ));
    }

    #[test]
    fn a_click_on_a_closed_panel_opens_it() {
        let last = Some("menubar-DISPLAY1");

        assert!(!closes(
            false,
            last,
            Panel::Media,
            "menubar-DISPLAY1",
            Panel::Media
        ));
        assert!(!closes(
            false,
            None,
            Panel::Media,
            "menubar-DISPLAY1",
            Panel::Media
        ));
    }

    #[test]
    fn a_click_in_another_bar_moves_the_panel_there() {
        let open = Some("menubar-DISPLAY1");

        assert!(!closes(
            true,
            open,
            Panel::Media,
            "menubar-DISPLAY2",
            Panel::Media
        ));
    }

    #[test]
    fn a_click_on_another_widget_shows_its_panel_instead() {
        let open = Some("menubar-DISPLAY1");

        assert!(!closes(
            true,
            open,
            Panel::Media,
            "menubar-DISPLAY1",
            Panel::Volume
        ));
    }

    #[test]
    fn each_panel_is_centred_under_its_own_widget() {
        let media = place(0, 32, 1920, 1.0, Panel::Media, 1400.0, 1600.0);
        let volume = place(0, 32, 1920, 1.0, Panel::Volume, 1400.0, 1600.0);

        assert_eq!(media.x, 1500 - 160 - 16);
        assert_eq!(volume.x, 1500 - 150 - 16);
    }
}
