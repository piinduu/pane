//! The taskbar's hidden icons, opened under the button of the menu bar that asks for them.

use tauri::{AppHandle, WebviewWindow};

use super::flyout::{self, EDGE, GAP, physical};
use super::monitor;
use crate::services::hidden_icons::{self, Anchor};

/// Opens the hidden icons under `bar`, centred on the button that spans `left`..`right` (logical
/// pixels from the bar's left edge), or closes them. Must not run on the main thread.
pub fn toggle(app: &AppHandle, bar: &WebviewWindow, left: f64, right: f64) -> Result<(), String> {
    flyout::close(app);
    let scale = bar.scale_factor().map_err(|error| error.to_string())?;
    let bar_rect = monitor::rect_from(
        bar.outer_position().map_err(|error| error.to_string())?,
        bar.outer_size().map_err(|error| error.to_string())?,
    );
    let hwnd = bar.hwnd().map_err(|error| error.to_string())?;
    let anchor = Anchor {
        centre: bar_rect.left + physical((left + right) / 2.0, scale),
        top: bar_rect.bottom + physical(GAP, scale),
        bounds: monitor::rect(monitor::of(hwnd)).unwrap_or(bar_rect),
        edge: physical(EDGE, scale),
    };
    hidden_icons::toggle(anchor).map_err(|error| error.to_string())
}

/// Closes the flyout and the hidden icons, for a press on the menu bar or the dock. Those never
/// take the focus, so neither would close on its own.
pub fn close_with_flyout(app: &AppHandle) {
    flyout::close(app);
    hidden_icons::close_in_background();
}
