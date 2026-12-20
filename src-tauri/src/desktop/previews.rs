//! Live previews of an app's windows above the dock. The page lays them out and leaves a place for
//! each, and DWM draws each window there, live, over the page.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow};
use ts_rs::TS;
use windows::Win32::Foundation::{HWND, RECT, SIZE};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE,
    DWM_TNP_VISIBLE, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic};

use crate::services::app_windows;
use crate::services::apps::AppsWatch;
use crate::services::com::Com;
use crate::services::window::{title, visible_rect, visible_size};

type WindowHandle = isize;
type Thumbnail = isize;

/// How long a new preview takes to fade in, as the page's cards do (`--dock-fade`), in steps.
const FADE: Duration = Duration::from_millis(120);
const FADE_STEPS: u8 = 8;

#[derive(Clone, Copy)]
struct Drawn {
    thumbnail: Thumbnail,
    opacity: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct WindowPreview {
    #[ts(type = "number")]
    pub window: WindowHandle,
    pub title: String,
    /// What the window shows on screen, in physical pixels, for the shape of its preview.
    pub width: i32,
    pub height: i32,
    pub minimized: bool,
}

/// Where the page wants a window drawn, in CSS pixels from the top left of the dock's window.
#[derive(Clone, Copy, Debug, Deserialize, TS)]
#[ts(export)]
pub struct PreviewPlace {
    #[ts(type = "number")]
    pub window: WindowHandle,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// The windows the dock was last given, the only ones it may show, bring up or close. A handle
/// that outlives its window can come back for another one.
static LISTED: Mutex<Vec<WindowHandle>> = Mutex::new(Vec::new());

// DWM ties a thumbnail to the thread that made it, and the dock's commands run on the main thread.
thread_local! {
    static SHOWN: RefCell<HashMap<WindowHandle, Drawn>> = RefCell::new(HashMap::new());
}

/// The fade running now: one that sees another start stops.
static FADING: AtomicU64 = AtomicU64::new(0);

/// The windows of the dock app `id`, the one used last first. Reads every window, so it must not
/// run on the main thread.
pub fn list(app: &AppHandle, id: &str) -> Vec<WindowPreview> {
    let _com = Com::init();
    let handles = app
        .try_state::<AppsWatch>()
        .map(|apps| apps.windows(id))
        .unwrap_or_default();
    *LISTED.lock().unwrap_or_else(PoisonError::into_inner) = handles.clone();
    handles.into_iter().filter_map(preview).collect()
}

/// Draws each window at its place in the dock's window, and stops drawing any other. New ones
/// `fade` in.
pub fn show(dock: &WebviewWindow, places: &[PreviewPlace], fade: bool) -> tauri::Result<()> {
    let destination = dock.hwnd()?;
    let scale = dock.scale_factor()?;
    let wanted: HashMap<WindowHandle, &PreviewPlace> = places
        .iter()
        .filter(|place| is_valid(place) && is_listed(place.window))
        .map(|place| (place.window, place))
        .collect();
    let opacity = if fade { 0 } else { u8::MAX };
    let fading = SHOWN.with_borrow_mut(|shown| {
        shown.retain(|window, drawn| {
            let kept = wanted.contains_key(window);
            if !kept {
                unregister(drawn.thumbnail);
            }
            kept
        });
        for (&window, place) in &wanted {
            let drawn = match shown.get(&window) {
                Some(&drawn) => drawn,
                None => match unsafe { DwmRegisterThumbnail(destination, hwnd(window)) } {
                    Ok(thumbnail) => *shown.entry(window).or_insert(Drawn { thumbnail, opacity }),
                    Err(error) => {
                        eprintln!("a window preview could not be made: {error}");
                        continue;
                    }
                },
            };
            if let Err(error) = place_thumbnail(drawn, window, place, scale) {
                eprintln!("a window preview could not be placed: {error}");
            }
        }
        shown.values().any(|drawn| drawn.opacity < u8::MAX)
    });
    if fading {
        fade_in(dock.app_handle().clone());
    }
    Ok(())
}

pub fn hide() {
    FADING.fetch_add(1, Ordering::Relaxed);
    SHOWN
        .take()
        .into_values()
        .for_each(|drawn| unregister(drawn.thumbnail));
}

/// Raises every preview still fading in, a step at a time, on the main thread that owns them.
fn fade_in(app: AppHandle) {
    let run = FADING.fetch_add(1, Ordering::Relaxed) + 1;
    std::thread::spawn(move || {
        for step in 1..=FADE_STEPS {
            std::thread::sleep(FADE / u32::from(FADE_STEPS));
            if FADING.load(Ordering::Relaxed) != run {
                return;
            }
            let opacity = (u32::from(u8::MAX) * u32::from(step) / u32::from(FADE_STEPS)) as u8;
            let raised = app.run_on_main_thread(move || raise(run, opacity));
            if raised.is_err() {
                return;
            }
        }
    });
}

fn raise(run: u64, opacity: u8) {
    // A step queued before a newer fade or a hide started.
    if FADING.load(Ordering::Relaxed) != run {
        return;
    }
    SHOWN.with_borrow_mut(|shown| {
        for drawn in shown.values_mut().filter(|drawn| drawn.opacity < opacity) {
            drawn.opacity = opacity;
            let properties = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_OPACITY,
                opacity,
                ..Default::default()
            };
            if let Err(error) =
                unsafe { DwmUpdateThumbnailProperties(drawn.thumbnail, &properties) }
            {
                eprintln!("a window preview could not fade in: {error}");
            }
        }
    });
}

/// Brings the window to the front, restoring it if it is minimized.
pub fn focus(handle: WindowHandle) {
    if is_listed(handle) {
        app_windows::bring_to_front(handle);
    }
}

pub fn close(handle: WindowHandle) {
    if is_listed(handle) {
        app_windows::close(handle);
    }
}

fn is_listed(handle: WindowHandle) -> bool {
    LISTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(&handle)
        && app_windows::is_app_window_handle(handle)
}

// A place the page could not have measured would make a rect inside out or past any screen.
fn is_valid(place: &PreviewPlace) -> bool {
    [place.left, place.top, place.width, place.height]
        .iter()
        .all(|side| side.is_finite())
        && place.width > 0.0
        && place.height > 0.0
}

fn preview(handle: WindowHandle) -> Option<WindowPreview> {
    let window = hwnd(handle);
    let (width, height) = visible_size(window)?;
    Some(WindowPreview {
        window: handle,
        title: title(window),
        width,
        height,
        minimized: unsafe { IsIconic(window) }.as_bool(),
    })
}

fn place_thumbnail(
    drawn: Drawn,
    window: WindowHandle,
    place: &PreviewPlace,
    scale: f64,
) -> windows::core::Result<()> {
    let thumbnail = drawn.thumbnail;
    let mut properties = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
        rcDestination: destination(place, scale),
        fVisible: true.into(),
        opacity: drawn.opacity,
        ..Default::default()
    };
    // Without it the preview has a transparent margin where the invisible resize borders are.
    if let Some(source) = source(thumbnail, hwnd(window)) {
        properties.dwFlags |= DWM_TNP_RECTSOURCE;
        properties.rcSource = source;
    }
    unsafe { DwmUpdateThumbnailProperties(thumbnail, &properties) }
}

fn destination(place: &PreviewPlace, scale: f64) -> RECT {
    let px = |css: f64| (css * scale).round() as i32;
    RECT {
        left: px(place.left),
        top: px(place.top),
        right: px(place.left + place.width),
        bottom: px(place.top + place.height),
    }
}

/// The visible part of the window, in the pixels of what DWM draws: those of the window's own
/// scale, which differ from the screen's for an app that does not follow the monitor's DPI.
fn source(thumbnail: Thumbnail, window: HWND) -> Option<RECT> {
    if unsafe { IsIconic(window) }.as_bool() {
        return None;
    }
    let mut outer = RECT::default();
    unsafe { GetWindowRect(window, &mut outer) }.ok()?;
    let drawn = unsafe { DwmQueryThumbnailSourceSize(thumbnail) }.ok()?;
    Some(within(outer, visible_rect(window)?, drawn))
}

fn within(outer: RECT, inner: RECT, drawn: SIZE) -> RECT {
    let width = f64::from((outer.right - outer.left).max(1));
    let height = f64::from((outer.bottom - outer.top).max(1));
    let x = |screen: i32| (f64::from(screen - outer.left) * f64::from(drawn.cx) / width).round();
    let y = |screen: i32| (f64::from(screen - outer.top) * f64::from(drawn.cy) / height).round();
    RECT {
        left: x(inner.left) as i32,
        top: y(inner.top) as i32,
        right: x(inner.right) as i32,
        bottom: y(inner.bottom) as i32,
    }
}

fn unregister(thumbnail: Thumbnail) {
    if let Err(error) = unsafe { DwmUnregisterThumbnail(thumbnail) } {
        eprintln!("a window preview could not be removed: {error}");
    }
}

fn hwnd(handle: WindowHandle) -> HWND {
    HWND(handle as *mut _)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTER: RECT = RECT {
        left: 93,
        top: 100,
        right: 1107,
        bottom: 807,
    };
    const INNER: RECT = RECT {
        left: 100,
        top: 100,
        right: 1100,
        bottom: 800,
    };

    fn sides(rect: RECT) -> (i32, i32, i32, i32) {
        (rect.left, rect.top, rect.right, rect.bottom)
    }

    #[test]
    fn a_place_scales_to_physical_pixels() {
        let place = PreviewPlace {
            window: 1,
            left: 10.0,
            top: 20.5,
            width: 192.0,
            height: 108.0,
        };

        assert_eq!(sides(destination(&place, 1.5)), (15, 31, 303, 193));
    }

    #[test]
    fn the_visible_part_is_in_the_window_own_coordinates() {
        let drawn = SIZE { cx: 1014, cy: 707 };

        assert_eq!(sides(within(OUTER, INNER, drawn)), (7, 0, 1007, 700));
    }

    #[test]
    fn the_visible_part_follows_a_window_drawn_at_another_scale() {
        // An app that does not follow the monitor's 150 %: DWM draws it at 100 %.
        let drawn = SIZE { cx: 676, cy: 471 };

        assert_eq!(sides(within(OUTER, INNER, drawn)), (5, 0, 671, 466));
    }

    #[test]
    fn places_the_page_could_not_measure_are_refused() {
        let place = PreviewPlace {
            window: 1,
            left: 0.0,
            top: 0.0,
            width: 184.0,
            height: 104.0,
        };

        assert!(is_valid(&place));
        assert!(!is_valid(&PreviewPlace {
            width: 0.0,
            ..place
        }));
        assert!(!is_valid(&PreviewPlace {
            left: f64::NAN,
            ..place
        }));
    }
}
