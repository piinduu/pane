//! The dock: the pinned apps in a bar at the bottom of the primary monitor. Like the menu bars it
//! reserves its band of the screen, so maximised windows end above it.

use std::cell::Cell;

use tauri::{AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize};
use windows::Win32::Foundation::HWND;

use super::appbar::{self, Edge, Placement};
use super::monitor;
use crate::services::apps::AppsWatch;

pub const LABEL: &str = "dock";

/// Logical pixels. The page lays its icons out at this size (`--dock-icon-size` in
/// `src/theme/tokens.css`).
const ICON_SIZE: f64 = 48.0;
/// Logical pixels between the dock and the bottom of the monitor, like the gap under the macOS
/// dock. The page keeps this strip transparent (`--dock-margin` in `src/theme/tokens.css`).
const MARGIN: f64 = 20.0;
/// Logical pixels. More than the name of an app ever needs, and far from overflowing the rect.
const MAX_OVERHANG: f64 = 200.0;

thread_local! {
    /// Size of the dock as the page laid it out, in CSS pixels. Unknown until the page says.
    static LAID_OUT: Cell<Option<(f64, f64)>> = const { Cell::new(None) };
    /// CSS pixels the window reaches above the dock while the page needs the room.
    static OVERHANG: Cell<f64> = const { Cell::new(0.0) };
}

/// Registers the dock as an app bar and shows it, still empty, at the bottom of the screen.
pub fn setup(app: &AppHandle, events: appbar::Events) {
    let Some(window) = app.get_webview_window(LABEL) else {
        eprintln!("the dock window is missing");
        return;
    };
    let registered = window
        .hwnd()
        .is_ok_and(|hwnd| appbar::register(hwnd, events));
    if !registered {
        eprintln!("the dock could not be registered as an AppBar");
    }

    // A hidden page gets no rendering updates, and those are what run the ResizeObserver that
    // measures the dock. So it is shown right away, as a single transparent pixel that grows
    // once the page reports its size.
    let shown = primary_monitor(app)
        .map_or(Ok(()), |monitor| {
            let rect = monitor::rect_of(&monitor);
            window.set_size(PhysicalSize::new(1, 1))?;
            window.set_position(PhysicalPosition::new(
                (rect.left + rect.right) / 2,
                rect.bottom - 1,
            ))
        })
        .and_then(|()| super::set_visible(&window, true));
    if let Err(error) = shown {
        eprintln!("the dock could not be shown: {error}");
    }
}

/// Takes the size the page laid the dock out at, in CSS pixels, and fits the window to it.
pub fn resize(app: &AppHandle, width: f64, height: f64) {
    if !valid(width) || !valid(height) {
        eprintln!("the dock page reported an impossible size: {width} x {height}");
        return;
    }
    LAID_OUT.set(Some((width, height)));
    place(app);
    // A new size covers another part of the wallpaper.
    super::backdrop::refresh_dock(app);
}

/// Puts the dock at the bottom of the primary monitor, at that monitor's scale, and keeps its
/// icons sharp at that scale.
pub fn place(app: &AppHandle) {
    let Some((width, height)) = LAID_OUT.get() else {
        return;
    };
    let (Some(window), Some(monitor)) = (app.get_webview_window(LABEL), primary_monitor(app))
    else {
        return;
    };
    let scale = monitor.scale_factor();
    match window.hwnd() {
        Ok(hwnd) => {
            let placed = appbar::place(
                hwnd,
                monitor::rect_of(&monitor),
                placement(width, height, scale),
            )
            // The overhang the window kept may be for another scale.
            .and_then(|()| reach(hwnd, scale));
            if let Err(error) = placed {
                eprintln!("the dock could not be placed: {error}");
            }
        }
        Err(error) => eprintln!("the dock could not be placed: {error}"),
    }
    if let Some(apps) = app.try_state::<AppsWatch>() {
        apps.set_icon_size(icon_pixels(scale));
    }
}

/// Lets the window reach `overhang` CSS pixels above the dock, for the name of the app under the
/// mouse. Nothing is reserved for it, so it covers what is there only while the page needs it.
pub fn set_overhang(app: &AppHandle, overhang: f64) {
    if !valid(overhang) || overhang > MAX_OVERHANG {
        eprintln!("the dock page asked for an impossible overhang: {overhang}");
        return;
    }
    OVERHANG.set(overhang);
    let (Some(window), Some(monitor)) = (app.get_webview_window(LABEL), primary_monitor(app))
    else {
        return;
    };
    // The window always has a handle on Windows.
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    if let Err(error) = reach(hwnd, monitor.scale_factor()) {
        eprintln!("the dock could not reach above its band: {error}");
    }
}

/// Gives the window the overhang the page last asked for, at `scale`.
fn reach(hwnd: HWND, scale: f64) -> windows::core::Result<()> {
    appbar::set_overhang(hwnd, pixels(OVERHANG.get(), scale))
}

/// Size in physical pixels of the icons on the primary monitor, where the dock is.
pub fn icon_size(app: &AppHandle) -> u32 {
    icon_pixels(primary_monitor(app).map_or(1.0, |monitor| monitor.scale_factor()))
}

pub fn unregister(app: &AppHandle) {
    let hwnd = app
        .get_webview_window(LABEL)
        .and_then(|window| window.hwnd().ok());
    if let Some(hwnd) = hwnd {
        appbar::remove(hwnd);
    }
}

fn primary_monitor(app: &AppHandle) -> Option<Monitor> {
    app.primary_monitor()
        .inspect_err(|error| eprintln!("the primary monitor could not be read: {error}"))
        .ok()
        .flatten()
}

// A negative or endless size from the page would turn into a rect inside out or past any screen.
fn valid(side: f64) -> bool {
    side.is_finite() && side >= 0.0
}

fn pixels(css: f64, scale: f64) -> i32 {
    (css * scale).ceil() as i32
}

fn icon_pixels(scale: f64) -> u32 {
    (ICON_SIZE * scale).round() as u32
}

/// Rounded up, so the page never gets less room than it laid the dock out in.
fn placement(width: f64, height: f64, scale: f64) -> Placement {
    Placement {
        edge: Edge::Bottom,
        thickness: ((height + MARGIN) * scale).ceil() as i32,
        width: Some((width * scale).ceil() as i32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_band_includes_the_margin_under_the_dock() {
        let placement = placement(260.0, 62.0, 1.0);

        assert_eq!(placement.edge, Edge::Bottom);
        assert_eq!(placement.thickness, 82);
        assert_eq!(placement.width, Some(260));
    }

    #[test]
    fn the_window_scales_with_the_monitor() {
        let placement = placement(260.0, 62.0, 1.5);

        assert_eq!(placement.thickness, 123);
        assert_eq!(placement.width, Some(390));
    }

    #[test]
    fn fractional_sizes_round_up() {
        let placement = placement(260.4, 62.2, 1.25);

        assert_eq!(placement.thickness, 103);
        assert_eq!(placement.width, Some(326));
    }

    #[test]
    fn icons_are_as_sharp_as_the_scale() {
        assert_eq!(icon_pixels(1.0), 48);
        assert_eq!(icon_pixels(1.25), 60);
        assert_eq!(icon_pixels(1.75), 84);
    }
}
