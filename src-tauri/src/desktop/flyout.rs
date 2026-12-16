//! The now playing flyout: one window for every menu bar, opened under the bar that asks for it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

pub const LABEL: &str = "flyout";

// Logical pixels. The page draws the panel inside the window and leaves the margins for its
// shadow (`src/windows/flyout/MediaFlyout.vue` uses the same values).
const PANEL_WIDTH: f64 = 320.0;
const PANEL_HEIGHT: f64 = 188.0;
const MARGIN_TOP: f64 = 4.0;
const MARGIN_SIDE: f64 = 16.0;
const MARGIN_BOTTOM: f64 = 24.0;
/// Between the bottom of the bar and the top of the panel.
const GAP: f64 = 6.0;
/// Closest the panel gets to the sides of the monitor.
const EDGE: f64 = 8.0;

/// A WebView costs ~30 MB even while hidden (measured in release), so the flyout only exists
/// while it is used. It is kept this long after closing, so that opening it again is instant.
const KEEP_CLOSED: Duration = Duration::from_secs(20);

/// Counts openings and closings. A destroy scheduled at one closing is cancelled by any later one.
static CHANGES: AtomicU64 = AtomicU64::new(0);

/// Label of the bar that opened the flyout. Held while opening and while destroying, so that a
/// destroy cannot take the window that is being opened. The main thread never takes it: both
/// hold it while waiting for the main thread to run their window calls.
static OPENED_FROM: Mutex<Option<String>> = Mutex::new(None);

/// Opens the flyout under `bar`, centred on the widget that spans `left`..`right` (logical
/// pixels from the bar's left edge). If it is already open under that bar, closes it instead.
/// Creating the window waits for the event loop, so this must not run on the main thread.
pub fn toggle(app: &AppHandle, bar: &WebviewWindow, left: f64, right: f64) -> tauri::Result<()> {
    let mut opened_from = opened_from();
    CHANGES.fetch_add(1, Ordering::SeqCst);
    let flyout = match app.get_webview_window(LABEL) {
        Some(flyout) if flyout.is_visible()? && opened_from.as_deref() == Some(bar.label()) => {
            close(app);
            return Ok(());
        }
        Some(flyout) => flyout,
        None => create(app)?,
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
        left,
        right,
    );
    let size = PhysicalSize::new(
        physical(PANEL_WIDTH + 2.0 * MARGIN_SIDE, scale) as u32,
        physical(PANEL_HEIGHT + MARGIN_TOP + MARGIN_BOTTOM, scale) as u32,
    );
    // Moving to a monitor with another scale makes Windows resize the window to keep its logical
    // size, and that resize can shift it, so it is placed again once it has the right size.
    flyout.set_position(position)?;
    flyout.set_size(size)?;
    flyout.set_position(position)?;
    super::set_visible(&flyout, true)?;
    flyout.set_focus()
}

/// Hides the flyout, and destroys it if it is not opened again soon. Runs on any thread.
pub fn close(app: &AppHandle) {
    let Some(flyout) = app.get_webview_window(LABEL) else {
        return;
    };
    if !flyout.is_visible().unwrap_or(false) {
        return;
    }
    if let Err(error) = super::set_visible(&flyout, false) {
        eprintln!("the flyout could not be closed: {error}");
    }
    destroy_later(app);
}

fn opened_from() -> MutexGuard<'static, Option<String>> {
    OPENED_FROM.lock().unwrap_or_else(PoisonError::into_inner)
}

fn create(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    // Transparent until the page has drawn, so it never flashes an empty panel.
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("flyout.html".into()))
        .title("Pane now playing")
        .inner_size(
            PANEL_WIDTH + 2.0 * MARGIN_SIDE,
            PANEL_HEIGHT + MARGIN_TOP + MARGIN_BOTTOM,
        )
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

fn destroy_later(app: &AppHandle) {
    let closing = CHANGES.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    let spawned = thread::Builder::new()
        .name("flyout-close".into())
        .spawn(move || {
            thread::sleep(KEEP_CLOSED);
            let mut opened_from = opened_from();
            if CHANGES.load(Ordering::SeqCst) != closing {
                return;
            }
            let Some(flyout) = app.get_webview_window(LABEL) else {
                return;
            };
            if flyout.is_visible().unwrap_or(true) {
                return;
            }
            *opened_from = None;
            // destroy() skips CloseRequested, which would quit the whole app.
            if let Err(error) = flyout.destroy() {
                eprintln!("the flyout could not be destroyed: {error}");
            }
        });
    if let Err(error) = spawned {
        eprintln!("the flyout cannot be destroyed later: {error}");
    }
}

/// Top-left corner of the flyout window, in physical pixels, for a bar at `bar_left` whose
/// bottom edge is at `bar_bottom`.
fn place(
    bar_left: i32,
    bar_bottom: i32,
    bar_width: u32,
    scale: f64,
    left: f64,
    right: f64,
) -> PhysicalPosition<i32> {
    let width = f64::from(bar_width) / scale;
    let centred = (left + right) / 2.0 - PANEL_WIDTH / 2.0;
    let panel_left = centred.min(width - EDGE - PANEL_WIDTH).max(EDGE);
    PhysicalPosition::new(
        bar_left + physical(panel_left - MARGIN_SIDE, scale),
        bar_bottom + physical(GAP - MARGIN_TOP, scale),
    )
}

fn physical(logical: f64, scale: f64) -> i32 {
    (logical * scale).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_is_centred_under_the_widget() {
        let position = place(0, 32, 1920, 1.0, 1400.0, 1600.0);

        assert_eq!(position, PhysicalPosition::new(1340 - 16, 32 + 2));
    }

    #[test]
    fn panel_stays_inside_the_monitor() {
        let near_right = place(0, 32, 1920, 1.0, 1800.0, 1910.0);
        let near_left = place(0, 32, 1920, 1.0, 0.0, 40.0);

        assert_eq!(near_right.x, 1920 - 8 - 320 - 16);
        assert_eq!(near_left.x, 8 - 16);
    }

    #[test]
    fn placement_follows_the_scale_and_the_monitor_origin() {
        // A 2560 px wide monitor at 125 %, to the left of the primary one.
        let position = place(-2560, 40, 2560, 1.25, 1000.0, 1200.0);

        assert_eq!(
            position.x,
            -2560 + ((940.0 - 16.0) * 1.25_f64).round() as i32
        );
        assert_eq!(position.y, 40 + (2.0 * 1.25_f64).round() as i32);
    }
}
