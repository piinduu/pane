use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::RECT;

use super::{appbar, dock, menubar, monitor};
use crate::services::backdrop::{self, BackdropImage, Layout};
use crate::services::com::Com;
use crate::services::wallpaper;

const EVENT: &str = "backdrop-changed";

/// Latest backdrop of each bar, for a page that loads after it was sent.
#[derive(Default)]
pub struct Backdrops(Mutex<Stored>);

#[derive(Default)]
struct Stored {
    images: HashMap<String, BackdropImage>,
    /// The newest paint started for each bar. Only that one may store its strip: an older one
    /// was for a size or a wallpaper that is gone.
    newest: HashMap<String, u64>,
}

impl Backdrops {
    pub fn get(&self, label: &str) -> Option<BackdropImage> {
        self.0.lock().ok()?.images.get(label).cloned()
    }
}

/// Drops the backdrops of bars that no longer exist. A bar created again with the same label
/// may sit on a monitor with another size, and must not start with the old strip.
pub fn forget(app: &AppHandle, labels: &[String]) {
    if let Ok(mut stored) = app.state::<Backdrops>().0.lock() {
        // A paint still running for the old bars finds no entry and stores nothing.
        stored.images.retain(|label, _| !labels.contains(label));
        stored.newest.retain(|label, _| !labels.contains(label));
    }
}

struct Bar {
    label: String,
    rect: RECT,
    monitor: RECT,
    scale: f64,
}

static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Paints every bar's backdrop again.
pub fn refresh(app: &AppHandle) {
    let dock = app
        .get_webview_window(dock::LABEL)
        .map(|window| (dock::LABEL.to_owned(), window));
    repaint(app, menubar::all(app).chain(dock));
}

/// Paints only the dock's backdrop again, for a change that moves nothing else.
pub fn refresh_dock(app: &AppHandle) {
    let dock = app
        .get_webview_window(dock::LABEL)
        .map(|window| (dock::LABEL.to_owned(), window));
    repaint(app, dock);
}

/// Decoding a large wallpaper takes long enough to stall the windows, so it runs on its own
/// thread, and a newer paint of a bar discards the result of an older one.
fn repaint(app: &AppHandle, windows: impl IntoIterator<Item = (String, WebviewWindow)>) {
    let bars: Vec<Bar> = windows
        .into_iter()
        .filter_map(|(label, window)| bar(label, &window))
        .collect();
    if bars.is_empty() {
        return;
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut stored) = app.state::<Backdrops>().0.lock() {
        for bar in &bars {
            stored.newest.insert(bar.label.clone(), generation);
        }
    }

    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("backdrop".into())
        .spawn(move || {
            let painted = paint(&bars).unwrap_or_else(|error| {
                // A strip painted for the old size or position would no longer line up with
                // the desktop, so the bars go solid until the next paint works.
                eprintln!("the wallpaper could not be read: {error}");
                bars.iter().map(|bar| (bar.label.clone(), None)).collect()
            });
            publish(&app, generation, painted);
        });
    if let Err(error) = spawned {
        eprintln!("the backdrop thread could not start: {error}");
    }
}

fn bar(label: String, window: &WebviewWindow) -> Option<Bar> {
    let hwnd = window.hwnd().ok()?;
    // Without the overhang: the page anchors the glass to the dock, not to the window.
    let rect = match appbar::window(hwnd) {
        Some(rect) => rect,
        None => {
            let position = window.outer_position().ok()?;
            let size = window.outer_size().ok()?;
            RECT {
                left: position.x,
                top: position.y,
                right: position.x + size.width as i32,
                bottom: position.y + size.height as i32,
            }
        }
    };
    Some(Bar {
        label,
        rect,
        monitor: monitor::rect(monitor::of(hwnd))?,
        scale: window.scale_factor().ok()?,
    })
}

fn paint(bars: &[Bar]) -> windows::core::Result<Vec<(String, Option<BackdropImage>)>> {
    let _com = Com::init()?;
    let desktop = wallpaper::read()?;
    let bounds = desktop.bounds();

    Ok(bars
        .iter()
        .map(|bar| {
            let monitor = desktop.monitor(bar.monitor);
            if monitor.is_none() {
                eprintln!("{} has no wallpaper monitor", bar.label);
            }
            let layout = Layout {
                picture: monitor.and_then(|m| m.picture.as_deref()),
                placement: desktop.placement,
                background: desktop.background,
                monitor: bar.monitor,
                desktop: bounds,
            };
            let image = backdrop::render(&layout, bar.rect, bar.scale).to_image();
            (bar.label.clone(), Some(image))
        })
        .collect())
}

fn publish(app: &AppHandle, generation: u64, painted: Vec<(String, Option<BackdropImage>)>) {
    let backdrops = app.state::<Backdrops>();
    // Checked under the lock, so an older thread can never store after a newer one.
    let Ok(mut stored) = backdrops.0.lock() else {
        return;
    };
    for (label, image) in painted {
        if stored.newest.get(&label) != Some(&generation) {
            continue;
        }
        if let Err(error) = app.emit_to(label.as_str(), EVENT, &image) {
            eprintln!("{label} could not get its backdrop: {error}");
        }
        match image {
            Some(image) => stored.images.insert(label, image),
            None => stored.images.remove(&label),
        };
    }
}
