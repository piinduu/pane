use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::RECT;

use super::{appbar, dock, flyout, menubar, monitor};
use crate::services::backdrop::{self, BackdropImage, Layout};
use crate::services::com::Com;
use crate::services::ink::{self, BarInk};
use crate::services::wallpaper::{self, Desktop};

/// What a surface shows of the wallpaper behind it.
#[derive(Clone, Copy)]
enum Look {
    /// The wallpaper, blurred.
    Glass,
    /// The wallpaper itself, so the page only needs to know the colour of its text.
    Clear,
}

impl Look {
    fn event(self) -> &'static str {
        match self {
            Self::Glass => "backdrop-changed",
            Self::Clear => "bar-ink-changed",
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(untagged)]
enum Paint {
    Glass(BackdropImage),
    Clear(BarInk),
}

/// Latest paint of each surface, for a page that loads after it was sent.
#[derive(Default)]
pub struct Backdrops(Mutex<Stored>);

#[derive(Default)]
struct Stored {
    paints: HashMap<String, Kept>,
    /// The newest paint started for each surface. Only that one may store its result: an older one
    /// was for a size or a wallpaper that is gone.
    newest: HashMap<String, u64>,
    /// The wallpaper of the newest paint, with that paint's number, so that a surface that moves or
    /// opens can be painted at once. Reading the wallpaper is what takes long.
    wallpaper: Option<(u64, Arc<Desktop>)>,
    /// The newest paint that set out to read the wallpaper, whether or not it has finished.
    reading: u64,
}

struct Kept {
    rect: RECT,
    /// The paint that read the wallpaper it shows.
    wallpaper: u64,
    paint: Paint,
}

impl Backdrops {
    pub fn glass(&self, label: &str) -> Option<BackdropImage> {
        match &self.lock().paints.get(label)?.paint {
            Paint::Glass(image) => Some(image.clone()),
            Paint::Clear(_) => None,
        }
    }

    pub fn ink(&self, label: &str) -> Option<BarInk> {
        match &self.lock().paints.get(label)?.paint {
            Paint::Clear(ink) => Some(*ink),
            Paint::Glass(_) => None,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Stored> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Drops the backdrops of surfaces that no longer exist. One created again with the same label
/// may sit on a monitor with another size, and must not start with the old paint.
pub fn forget(app: &AppHandle, labels: &[String]) {
    let backdrops = app.state::<Backdrops>();
    let mut stored = backdrops.lock();
    // A paint still running for the old surfaces finds no entry and stores nothing.
    stored.paints.retain(|label, _| !labels.contains(label));
    stored.newest.retain(|label, _| !labels.contains(label));
}

/// A window, or the panel inside the flyout's window, and the wallpaper it covers.
struct Surface {
    label: String,
    look: Look,
    rect: RECT,
    monitor: RECT,
    scale: f64,
}

static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Reads the wallpaper again and paints every menu bar's text colours, the dock's backdrop, and the
/// flyout's if its panel shows the wallpaper.
pub fn refresh(app: &AppHandle) {
    let surfaces = menubar::all(app)
        .filter_map(|(label, window)| bar(label, &window, Look::Clear))
        .chain(dock(app))
        .chain(flyout_panel(app))
        .collect();
    repaint(app, surfaces);
}

/// Paints only the dock's backdrop, for a change that moves nothing else.
pub fn refresh_dock(app: &AppHandle) {
    if let Some(dock) = dock(app) {
        paint_where_it_is(app, dock);
    }
}

/// Paints only the backdrop of the flyout's panel. It can have windows behind it, so this is not
/// glass, but it takes the tone of the wallpaper as the bar above it does.
pub fn refresh_flyout(app: &AppHandle) {
    if let Some(panel) = flyout_panel(app) {
        paint_where_it_is(app, panel);
    }
}

/// Paints `surface` unless it already has the backdrop of that place. With the wallpaper already
/// read, it is painted before this returns.
fn paint_where_it_is(app: &AppHandle, surface: Surface) {
    let backdrops = app.state::<Backdrops>();
    let mut stored = backdrops.lock();
    let current = stored.wallpaper.as_ref().map(|(paint, _)| *paint);
    let kept = stored.paints.get(&surface.label);
    if kept.is_some_and(|kept| kept.rect == surface.rect && Some(kept.wallpaper) == current) {
        return;
    }
    // A paint that reads the wallpaper again may be on its way, and has the newer one.
    let reading = stored.reading;
    let Some((wallpaper, desktop)) = stored
        .wallpaper
        .clone()
        .filter(|(paint, _)| reading <= *paint)
    else {
        drop(stored);
        repaint(app, vec![surface]);
        return;
    };
    let paint = next_paint();
    stored.newest.insert(surface.label.clone(), paint);
    drop(stored);
    let painted = render(std::slice::from_ref(&surface), &desktop);
    publish(app, paint, wallpaper, painted);
}

/// Decoding a large wallpaper takes long enough to stall the windows, so it runs on its own
/// thread, and a newer paint of a surface discards the result of an older one.
fn repaint(app: &AppHandle, surfaces: Vec<Surface>) {
    if surfaces.is_empty() {
        return;
    }
    let generation = next_paint();
    {
        let backdrops = app.state::<Backdrops>();
        let mut stored = backdrops.lock();
        stored.reading = stored.reading.max(generation);
        for surface in &surfaces {
            stored.newest.insert(surface.label.clone(), generation);
        }
    }

    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("backdrop".into())
        .spawn(move || {
            let painted = match read() {
                Ok(desktop) => {
                    keep_wallpaper(&app, generation, &desktop);
                    render(&surfaces, &desktop)
                }
                Err(error) => {
                    // An image painted for the old size or position would no longer line up
                    // with the desktop, so the surfaces go solid until the next paint works.
                    log_error!("the wallpaper could not be read: {error}");
                    surfaces
                        .iter()
                        .map(|surface| Painted {
                            label: surface.label.clone(),
                            look: surface.look,
                            rect: surface.rect,
                            paint: None,
                        })
                        .collect()
                }
            };
            publish(&app, generation, generation, painted);
        });
    if let Err(error) = spawned {
        log_error!("the backdrop thread could not start: {error}");
    }
}

fn next_paint() -> u64 {
    GENERATION.fetch_add(1, Ordering::SeqCst) + 1
}

fn read() -> windows::core::Result<Arc<Desktop>> {
    let _com = Com::init()?;
    Ok(Arc::new(wallpaper::read()?))
}

fn keep_wallpaper(app: &AppHandle, generation: u64, desktop: &Arc<Desktop>) {
    let backdrops = app.state::<Backdrops>();
    let mut stored = backdrops.lock();
    let older = stored
        .wallpaper
        .as_ref()
        .is_none_or(|(paint, _)| *paint < generation);
    if older {
        stored.wallpaper = Some((generation, Arc::clone(desktop)));
    }
}

fn dock(app: &AppHandle) -> Option<Surface> {
    let window = app.get_webview_window(dock::LABEL)?;
    bar(dock::LABEL.to_owned(), &window, Look::Glass)
}

fn flyout_panel(app: &AppHandle) -> Option<Surface> {
    if !flyout::panel().shows_wallpaper() {
        return None;
    }
    let window = app.get_webview_window(flyout::LABEL)?;
    let rect = flyout::panel_rect(&window)?;
    surface(flyout::LABEL.to_owned(), &window, rect, Look::Glass)
}

fn bar(label: String, window: &WebviewWindow, look: Look) -> Option<Surface> {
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
    surface(label, window, rect, look)
}

fn surface(label: String, window: &WebviewWindow, rect: RECT, look: Look) -> Option<Surface> {
    let hwnd = window.hwnd().ok()?;
    Some(Surface {
        label,
        look,
        rect,
        monitor: monitor::rect(monitor::of(hwnd))?,
        scale: window.scale_factor().ok()?,
    })
}

fn render(surfaces: &[Surface], desktop: &Desktop) -> Vec<Painted> {
    let bounds = desktop.bounds();
    surfaces
        .iter()
        .map(|surface| {
            let monitor = desktop.monitor(surface.monitor);
            if monitor.is_none() {
                log_error!("{} has no wallpaper monitor", surface.label);
            }
            let layout = Layout {
                picture: monitor.and_then(|m| m.picture.as_deref()),
                placement: desktop.placement,
                background: desktop.background,
                monitor: surface.monitor,
                desktop: bounds,
            };
            let paint = match surface.look {
                Look::Glass => Some(Paint::Glass(
                    backdrop::render(&layout, surface.rect, surface.scale).to_image(),
                )),
                // Glass covers whatever is there, but text on a wallpaper that could not be read
                // might not show, so that bar goes solid.
                Look::Clear => monitor
                    .filter(|m| !m.unread)
                    .map(|_| Paint::Clear(ink::read(&layout, surface.rect, surface.scale))),
            };
            Painted {
                label: surface.label.clone(),
                look: surface.look,
                rect: surface.rect,
                paint,
            }
        })
        .collect()
}

struct Painted {
    label: String,
    look: Look,
    rect: RECT,
    paint: Option<Paint>,
}

/// `wallpaper` is the paint that read the one these show.
fn publish(app: &AppHandle, generation: u64, wallpaper: u64, painted: Vec<Painted>) {
    // Checked under the lock, so an older paint can never store after a newer one.
    let backdrops = app.state::<Backdrops>();
    let mut stored = backdrops.lock();
    for Painted {
        label,
        look,
        rect,
        paint,
    } in painted
    {
        if stored.newest.get(&label) != Some(&generation) {
            continue;
        }
        if let Err(error) = app.emit_to(label.as_str(), look.event(), &paint) {
            log_error!("{label} could not get its backdrop: {error}");
        }
        match paint {
            Some(paint) => {
                let kept = Kept {
                    rect,
                    wallpaper,
                    paint,
                };
                stored.paints.insert(label, kept);
            }
            None => {
                stored.paints.remove(&label);
            }
        }
    }
}
