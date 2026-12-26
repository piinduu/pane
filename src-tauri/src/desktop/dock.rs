//! The dock: the pinned apps in a bar at the bottom of one monitor. It is on the primary monitor
//! until the mouse rests against the bottom edge of another. It leaves whichever monitor a
//! fullscreen app covers, and goes back to the primary one when a fullscreen app leaves that
//! one. Like the menu bars it reserves its band of the screen, so maximised windows end above it.

use std::cell::{Cell, RefCell};

use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize};
use ts_rs::TS;
use windows::Win32::Foundation::{HWND, RECT};

use super::appbar::{self, Edge, MAX_SHOWN, Placement, Reach};
use super::{backdrop, fullscreen, monitor, previews};
use crate::services::apps::AppsWatch;

pub const LABEL: &str = "dock";

/// Logical pixels. The page lays its icons out at this size (`--dock-icon-size` in
/// `src/theme/tokens.css`).
const ICON_SIZE: f64 = 48.0;
/// Logical pixels between the dock and the bottom of the monitor, like the gap under the macOS
/// dock. The page keeps this strip transparent (`--dock-margin` in `src/theme/tokens.css`).
const MARGIN: f64 = 20.0;
/// Logical pixels the window reaches above the dock, more than the previews of an app's windows
/// ever need. It also reaches across the whole monitor, so that it never resizes as names and
/// previews come and go: a WebView resized under a still mouse hears it leave and enter again.
const ABOVE: f64 = 400.0;
/// Logical height of the monitor the dock is drawn at full size on: a 27 inch screen at 1440p.
const FULL_SIZE_HEIGHT: f64 = 1440.0;
/// How small the dock gets on a short monitor, as a share of its full size.
const SMALLEST: f64 = 0.7;
/// What the user can make of the size the dock gets from its monitor, at least and at most.
const USER_SIZE_MIN: f64 = 0.5;
const USER_SIZE_MAX: f64 = 1.5;
/// Tells the page how big to draw the dock, as a share of its full size.
const SCALE_EVENT: &str = "dock-scale-changed";

/// Something the page shows past the dock, in CSS pixels from the top left of the window.
#[derive(Clone, Copy, Debug, Deserialize, TS)]
#[ts(export)]
pub struct ShownArea {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

thread_local! {
    /// Size of the dock as the page laid it out, in CSS pixels. Unknown until the page says.
    static LAID_OUT: Cell<Option<(f64, f64)>> = const { Cell::new(None) };
    /// What the page last showed past the dock. The rest of the window is clipped away.
    static SHOWN: RefCell<Vec<ShownArea>> = const { RefCell::new(Vec::new()) };
    static PLACED_ON: Cell<Option<RECT>> = const { Cell::new(None) };
    /// The monitor the user called the dock to, until a fullscreen app leaves the primary one.
    static PREFERRED: Cell<Option<RECT>> = const { Cell::new(None) };
    static PRIMARY_COVERED: Cell<bool> = const { Cell::new(false) };
    /// What `dock.size` in `config.toml` makes of the size the monitor gives the dock.
    static USER_SIZE: Cell<f64> = const { Cell::new(1.0) };
    static SCALE_SENT: Cell<Option<f64>> = const { Cell::new(None) };
    /// Whether the dock is put away because the user left the bottom of the screen to Windows.
    static SUSPENDED: Cell<bool> = const { Cell::new(false) };
    /// Whether the dock waits for the Windows taskbar to go, or it would be placed above it and drop.
    static HELD: Cell<bool> = const { Cell::new(false) };
}

pub fn setup(app: &AppHandle, events: appbar::Events) {
    let Some(window) = app.get_webview_window(LABEL) else {
        log_error!("the dock window is missing");
        return;
    };
    let registered = window
        .hwnd()
        .is_ok_and(|hwnd| appbar::register(hwnd, events));
    if !registered {
        log_error!("the dock could not be registered as an AppBar");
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
        log_error!("the dock could not be shown: {error}");
    }
}

/// Takes the size the page laid the dock out at, in CSS pixels, and fits the window to it.
pub fn resize(app: &AppHandle, width: f64, height: f64) {
    if !valid(width) || !valid(height) {
        log_error!("the dock page reported an impossible size: {width} x {height}");
        return;
    }
    LAID_OUT.set(Some((width, height)));
    place_and_repaint(app);
}

pub fn hold() {
    HELD.set(true);
}

pub fn release(app: &AppHandle) {
    if !HELD.replace(false) || LAID_OUT.get().is_none() {
        return;
    }
    place_and_repaint(app);
}

fn place_and_repaint(app: &AppHandle) {
    let was_placed = is_placed();
    place(app);
    // A new size or place covers another part of the wallpaper.
    backdrop::refresh_dock(app);
    // Until now it was left showing even under a fullscreen app.
    if !was_placed && is_placed() {
        super::on_fullscreen_changed();
    }
}

/// Whether the dock has got its first place. Before that its page must not be hidden, or it never
/// measures the dock.
pub fn is_placed() -> bool {
    PLACED_ON.get().is_some()
}

/// Puts the dock at the bottom of its monitor, at that monitor's scale, and keeps its icons sharp
/// at that scale.
pub fn place(app: &AppHandle) {
    let Some((width, height)) = LAID_OUT.get() else {
        return;
    };
    if SUSPENDED.get() || HELD.get() {
        return;
    }
    let (Some(window), Some(monitor)) = (app.get_webview_window(LABEL), dock_monitor(app)) else {
        return;
    };
    let scale = monitor.scale_factor();
    let size = size_on(&monitor);
    tell_size(app, size);
    match window.hwnd() {
        Ok(hwnd) => {
            let placed = appbar::place(
                hwnd,
                monitor::rect_of(&monitor),
                placement(width, height, scale, size),
            )
            .and_then(|()| reach(hwnd, scale));
            match placed {
                Ok(()) => PLACED_ON.set(Some(monitor::rect_of(&monitor))),
                Err(error) => log_error!("the dock could not be placed: {error}"),
            }
        }
        Err(error) => log_error!("the dock could not be placed: {error}"),
    }
    if let Some(apps) = app.try_state::<AppsWatch>() {
        apps.set_icon_size(icon_pixels(scale, size));
    }
}

/// How big the dock is drawn on the monitor it is on, as a share of its full size.
pub fn size(app: &AppHandle) -> f64 {
    dock_monitor(app).map_or(1.0, |monitor| size_on(&monitor))
}

fn size_on(monitor: &Monitor) -> f64 {
    size_for(
        f64::from(monitor.size().height) / monitor.scale_factor(),
        USER_SIZE.get(),
    )
}

/// Draws the dock `factor` times as big as its monitor would, or as small, within what makes sense.
/// Anything that is not a number leaves it as it is.
pub fn set_user_size(app: &AppHandle, factor: f64) {
    let factor = if factor.is_finite() {
        factor.clamp(USER_SIZE_MIN, USER_SIZE_MAX)
    } else {
        1.0
    };
    if USER_SIZE.replace(factor) == factor {
        return;
    }
    place(app);
    backdrop::refresh_dock(app);
}

/// A short screen gets a smaller dock, in the same proportion as the screen, so that it takes the
/// same share of the height as on a 1440p one. Keeping the icons the same size in millimetres
/// would leave them looking big on a small screen.
/// The icons stay a whole number of pixels.
fn size_for(logical_height: f64, user: f64) -> f64 {
    let share = (logical_height / FULL_SIZE_HEIGHT).clamp(SMALLEST, 1.0) * user;
    (ICON_SIZE * share).round() / ICON_SIZE
}

fn tell_size(app: &AppHandle, size: f64) {
    if SCALE_SENT.replace(Some(size)) == Some(size) {
        return;
    }
    if let Err(error) = app.emit(SCALE_EVENT, size) {
        log_error!("the dock size could not be sent: {error}");
    }
}

/// Makes `monitor` the one the dock belongs on, wherever a fullscreen app does not keep it from
/// being there. It moves there on the next `follow`.
pub fn prefer(monitor: RECT) {
    PREFERRED.set(Some(monitor));
}

/// Moves the dock to the monitor it belongs on after the user has called it to another, or a
/// fullscreen app has covered the one it was on or stopped covering the one it belongs on. Ends
/// the call when a fullscreen app has left the primary monitor.
pub fn follow(app: &AppHandle) {
    if let Some(primary) = primary_monitor(app) {
        let covered = covered_rects().contains(&monitor::rect_of(&primary));
        let was_covered = PRIMARY_COVERED.replace(covered);
        PREFERRED.set(call_still_standing(PREFERRED.get(), was_covered, covered));
    }
    let Some(monitor) = dock_monitor(app) else {
        return;
    };
    if PLACED_ON.get() == Some(monitor::rect_of(&monitor)) {
        return;
    }
    // What the dock showed past its band belonged to the monitor it leaves.
    SHOWN.take();
    previews::hide();
    place(app);
    backdrop::refresh_dock(app);
}

/// Shows `areas` of the window past the dock, such as the name of the app under the mouse or the
/// previews of its windows, and clips the rest away.
pub fn set_shown(app: &AppHandle, areas: Vec<ShownArea>) -> Result<(), String> {
    if areas.len() > MAX_SHOWN || !areas.iter().all(valid_area) {
        return Err(format!("impossible areas to show: {areas:?}"));
    }
    SHOWN.replace(areas);
    let (Some(window), Some(monitor)) = (app.get_webview_window(LABEL), dock_monitor(app)) else {
        return Err("the dock or its monitor is missing".into());
    };
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    clip(hwnd, monitor.scale_factor()).map_err(|error| error.to_string())
}

/// Reaches across the monitor and `ABOVE` the dock at `scale`, clipped to what the page shows.
fn reach(hwnd: HWND, scale: f64) -> windows::core::Result<()> {
    appbar::set_reach(
        hwnd,
        Reach {
            inward: pixels(ABOVE, scale),
            across: true,
        },
    )?;
    clip(hwnd, scale)
}

fn clip(hwnd: HWND, scale: f64) -> windows::core::Result<()> {
    let areas: Vec<RECT> = SHOWN.with_borrow(|shown| {
        shown
            .iter()
            .map(|area| RECT {
                left: (area.left * scale).floor() as i32,
                top: (area.top * scale).floor() as i32,
                right: pixels(area.left + area.width, scale),
                bottom: pixels(area.top + area.height, scale),
            })
            .collect()
    });
    appbar::set_clip(hwnd, &areas)
}

fn valid_area(area: &ShownArea) -> bool {
    [area.left, area.top, area.width, area.height]
        .iter()
        .all(|side| side.is_finite())
        && area.width >= 0.0
        && area.height >= 0.0
}

/// Size in physical pixels of the icons on the monitor where the dock is.
pub fn icon_size(app: &AppHandle) -> u32 {
    dock_monitor(app).map_or_else(
        || icon_pixels(1.0, 1.0),
        |monitor| icon_pixels(monitor.scale_factor(), size_on(&monitor)),
    )
}

pub fn is_suspended() -> bool {
    SUSPENDED.get()
}

/// Puts the dock away: hides it, frees its band and forgets where it was. `resume` brings it back.
pub fn suspend(app: &AppHandle) {
    SUSPENDED.set(true);
    SHOWN.take();
    PLACED_ON.take();
    previews::hide();
    unregister(app);
    if let Some(window) = app.get_webview_window(LABEL)
        && let Err(error) = super::set_visible(&window, false)
    {
        log_error!("the dock could not be hidden: {error}");
    }
}

pub fn resume(app: &AppHandle, events: appbar::Events) {
    SUSPENDED.set(false);
    let Some(window) = app.get_webview_window(LABEL) else {
        log_error!("the dock window is missing");
        return;
    };
    let registered = window
        .hwnd()
        .is_ok_and(|hwnd| appbar::register(hwnd, events));
    if !registered {
        log_error!("the dock could not be registered as an AppBar");
    }
    if let Err(error) = super::set_visible(&window, true) {
        log_error!("the dock could not be shown: {error}");
    }
    place(app);
    backdrop::refresh_dock(app);
}

pub fn unregister(app: &AppHandle) {
    let hwnd = app
        .get_webview_window(LABEL)
        .and_then(|window| window.hwnd().ok());
    if let Some(hwnd) = hwnd {
        appbar::remove(hwnd);
    }
}

/// The monitors where the mouse resting against the bottom edge calls the dock: all but the one it
/// is on, and those a fullscreen app covers, where a window over the game would only get in the way.
pub fn edges(app: &AppHandle) -> Vec<RECT> {
    if SUSPENDED.get() {
        return Vec::new();
    }
    let Some(here) = dock_monitor(app).map(|monitor| monitor::rect_of(&monitor)) else {
        return Vec::new();
    };
    let monitors: Vec<RECT> = listed_monitors(app).iter().map(monitor::rect_of).collect();
    edge_monitors(&monitors, here, &covered_rects())
}

fn edge_monitors(monitors: &[RECT], here: RECT, covered: &[RECT]) -> Vec<RECT> {
    monitors
        .iter()
        .filter(|monitor| **monitor != here && !covered.contains(monitor))
        .copied()
        .collect()
}

/// The monitor the dock belongs on: the one it was called to, or else the primary one, unless a
/// fullscreen app covers that; then the first other one it does not cover.
fn dock_monitor(app: &AppHandle) -> Option<Monitor> {
    let primary = primary_monitor(app)?;
    let monitors = listed_monitors(app);
    let rects: Vec<RECT> = monitors.iter().map(monitor::rect_of).collect();
    let preferred = preferred_of(&rects, PREFERRED.get(), monitor::rect_of(&primary));
    let chosen = choose(&rects, preferred, &covered_rects(), PLACED_ON.get());
    Some(
        monitors
            .into_iter()
            .find(|monitor| monitor::rect_of(monitor) == chosen)
            .unwrap_or(primary),
    )
}

fn listed_monitors(app: &AppHandle) -> Vec<Monitor> {
    app.available_monitors()
        .inspect_err(|error| log_error!("the monitors could not be listed: {error}"))
        .unwrap_or_default()
}

fn covered_rects() -> Vec<RECT> {
    fullscreen::covered()
        .into_iter()
        .filter_map(monitor::rect)
        .collect()
}

/// A call to another monitor ends when a fullscreen app leaves the primary one. Otherwise a call
/// made before or during a game would keep the dock away long after it.
fn call_still_standing(
    called_to: Option<RECT>,
    primary_was_covered: bool,
    primary_is_covered: bool,
) -> Option<RECT> {
    called_to.filter(|_| !primary_was_covered || primary_is_covered)
}

/// The monitor the dock was called to, if it is still there, and else the primary one.
fn preferred_of(monitors: &[RECT], called_to: Option<RECT>, primary: RECT) -> RECT {
    called_to
        .filter(|monitor| monitors.contains(monitor))
        .unwrap_or(primary)
}

/// `preferred` unless a fullscreen app covers it; then the first of `monitors` that none covers,
/// and if all are covered, the one the dock is on (it is hidden there anyway).
fn choose(monitors: &[RECT], preferred: RECT, covered: &[RECT], current: Option<RECT>) -> RECT {
    if !covered.contains(&preferred) {
        return preferred;
    }
    monitors
        .iter()
        .find(|monitor| !covered.contains(monitor))
        .copied()
        .or(current)
        .unwrap_or(preferred)
}

fn primary_monitor(app: &AppHandle) -> Option<Monitor> {
    app.primary_monitor()
        .inspect_err(|error| log_error!("the primary monitor could not be read: {error}"))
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

fn icon_pixels(scale: f64, size: f64) -> u32 {
    (ICON_SIZE * size * scale).round() as u32
}

/// Rounded up, so the page never gets less room than it laid the dock out in.
fn placement(width: f64, height: f64, scale: f64, size: f64) -> Placement {
    Placement {
        edge: Edge::Bottom,
        thickness: ((height + MARGIN * size) * scale).ceil() as i32,
        width: Some((width * scale).ceil() as i32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn monitor_between(left: i32, right: i32) -> RECT {
        RECT {
            left,
            top: 0,
            right,
            bottom: 1080,
        }
    }

    const PRIMARY: RECT = monitor_between(0, 1920);
    const SECOND: RECT = monitor_between(-1920, 0);
    const THIRD: RECT = monitor_between(1920, 3840);

    #[test]
    fn the_monitors_without_the_dock_get_a_strip() {
        let edges = edge_monitors(&[PRIMARY, SECOND, THIRD], PRIMARY, &[]);
        assert_eq!(edges, [SECOND, THIRD]);
    }

    #[test]
    fn a_monitor_that_a_fullscreen_app_covers_gets_no_strip() {
        let edges = edge_monitors(&[PRIMARY, SECOND, THIRD], PRIMARY, &[SECOND]);
        assert_eq!(edges, [THIRD]);
    }

    #[test]
    fn the_dock_goes_where_it_was_called_when_that_monitor_is_there() {
        let preferred = preferred_of(&[PRIMARY, SECOND], Some(SECOND), PRIMARY);
        assert_eq!(preferred, SECOND);
    }

    #[test]
    fn the_dock_goes_to_the_primary_monitor_when_none_called_it() {
        assert_eq!(preferred_of(&[PRIMARY, SECOND], None, PRIMARY), PRIMARY);
    }

    #[test]
    fn the_dock_goes_to_the_primary_monitor_when_the_one_it_was_called_to_is_gone() {
        let preferred = preferred_of(&[PRIMARY], Some(SECOND), PRIMARY);
        assert_eq!(preferred, PRIMARY);
    }

    #[test]
    fn a_call_ends_when_a_fullscreen_app_leaves_the_primary_monitor() {
        assert_eq!(call_still_standing(Some(SECOND), true, false), None);
    }

    #[test]
    fn a_call_stands_while_the_primary_monitor_stays_as_it_is() {
        assert_eq!(
            call_still_standing(Some(SECOND), false, false),
            Some(SECOND)
        );
        assert_eq!(call_still_standing(Some(THIRD), true, true), Some(THIRD));
    }

    #[test]
    fn a_call_stands_when_a_fullscreen_app_covers_the_primary_monitor() {
        assert_eq!(call_still_standing(Some(THIRD), false, true), Some(THIRD));
    }

    #[test]
    fn the_dock_stays_on_the_primary_monitor_when_nothing_covers_it() {
        let chosen = choose(&[PRIMARY, SECOND], PRIMARY, &[SECOND], Some(SECOND));
        assert_eq!(chosen, PRIMARY);
    }

    #[test]
    fn the_dock_leaves_a_covered_primary_monitor_for_a_free_one() {
        let chosen = choose(
            &[PRIMARY, SECOND, THIRD],
            PRIMARY,
            &[PRIMARY],
            Some(PRIMARY),
        );
        assert_eq!(chosen, SECOND);
    }

    #[test]
    fn the_dock_skips_covered_monitors_when_it_leaves() {
        let chosen = choose(
            &[PRIMARY, SECOND, THIRD],
            PRIMARY,
            &[PRIMARY, SECOND],
            Some(PRIMARY),
        );
        assert_eq!(chosen, THIRD);
    }

    #[test]
    fn the_dock_stays_where_it_is_when_every_monitor_is_covered() {
        let chosen = choose(
            &[PRIMARY, SECOND],
            PRIMARY,
            &[PRIMARY, SECOND],
            Some(SECOND),
        );
        assert_eq!(chosen, SECOND);
    }

    #[test]
    fn the_dock_with_no_place_yet_takes_the_preferred_monitor_when_all_are_covered() {
        let chosen = choose(&[PRIMARY], PRIMARY, &[PRIMARY], None);
        assert_eq!(chosen, PRIMARY);
    }

    #[test]
    fn the_band_includes_the_margin_under_the_dock() {
        let placement = placement(260.0, 62.0, 1.0, 1.0);

        assert_eq!(placement.edge, Edge::Bottom);
        assert_eq!(placement.thickness, 82);
        assert_eq!(placement.width, Some(260));
    }

    #[test]
    fn the_window_scales_with_the_monitor() {
        let placement = placement(260.0, 62.0, 1.5, 1.0);

        assert_eq!(placement.thickness, 123);
        assert_eq!(placement.width, Some(390));
    }

    #[test]
    fn the_margin_under_a_smaller_dock_shrinks_with_it() {
        let placement = placement(260.0, 50.0, 1.0, 0.75);

        assert_eq!(placement.thickness, 65);
    }

    #[test]
    fn a_tall_monitor_gets_the_dock_at_full_size() {
        assert_eq!(size_for(1440.0, 1.0), 1.0);
        assert_eq!(size_for(2160.0, 1.0), 1.0);
    }

    #[test]
    fn a_1080p_monitor_gets_icons_of_36_pixels() {
        assert_eq!(ICON_SIZE * size_for(1080.0, 1.0), 36.0);
    }

    #[test]
    fn the_dock_does_not_shrink_past_the_smallest() {
        assert!(size_for(400.0, 1.0) >= SMALLEST - 0.01);
    }

    #[test]
    fn the_user_scales_what_the_monitor_gives() {
        assert_eq!(ICON_SIZE * size_for(1440.0, 0.75), 36.0);
        assert_eq!(ICON_SIZE * size_for(1080.0, 1.25), 45.0);
        assert_eq!(size_for(1440.0, 1.5), 1.5);
    }

    #[test]
    fn the_icons_are_read_at_the_size_they_are_drawn() {
        assert_eq!(icon_pixels(1.0, 0.75), 36);
        assert_eq!(icon_pixels(1.5, 1.0), 72);
    }

    #[test]
    fn fractional_sizes_round_up() {
        let placement = placement(260.4, 62.2, 1.25, 1.0);

        assert_eq!(placement.thickness, 103);
        assert_eq!(placement.width, Some(326));
    }

    #[test]
    fn icons_are_as_sharp_as_the_scale() {
        assert_eq!(icon_pixels(1.0, 1.0), 48);
        assert_eq!(icon_pixels(1.25, 1.0), 60);
        assert_eq!(icon_pixels(1.75, 1.0), 84);
    }
}
