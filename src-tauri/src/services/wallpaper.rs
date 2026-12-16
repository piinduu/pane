//! The desktop wallpaper of every monitor, as Windows lays it out.

use std::collections::HashMap;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{
    COLORREF, CloseHandle, GENERIC_READ, HANDLE, RECT, WAIT_OBJECT_0,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmapFrameDecode,
    IWICImagingFactory, IWICPalette, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICBitmapTransformFlipHorizontal, WICBitmapTransformFlipVertical,
    WICBitmapTransformOptions, WICBitmapTransformRotate0, WICBitmapTransformRotate90,
    WICBitmapTransformRotate180, WICBitmapTransformRotate270, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RegCloseKey,
    RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    DESKTOP_WALLPAPER_POSITION, DWPOS_CENTER, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE,
    DesktopWallpaper, IDesktopWallpaper,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use super::backdrop::{Image, Picture, Placement, Rgb};

/// Longest side of the copy that is sampled. The backdrop is blurred far beyond this detail.
const THUMBNAIL_SIDE: u32 = 1024;

/// Where Windows keeps the wallpaper, its fit and the desktop colour. The Settings app changes
/// them without broadcasting WM_SETTINGCHANGE, but it always writes these keys.
const WATCHED_KEYS: [PCWSTR; 3] = [
    w!(r"Control Panel\Desktop"),
    w!(r"Control Panel\Colors"),
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers"),
];
/// One change writes several values, and Explorer applies it a moment after writing them.
const SETTLE: Duration = Duration::from_millis(500);

pub struct Desktop {
    pub placement: Placement,
    pub background: Rgb,
    pub monitors: Vec<Monitor>,
}

pub struct Monitor {
    pub rect: RECT,
    /// Shared between monitors that show the same file, which is decoded once.
    pub picture: Option<Rc<Picture>>,
}

/// Keeps COM initialised on the current thread while it lives.
pub struct Com(());

impl Com {
    pub fn init() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self(()))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

impl Desktop {
    /// The monitor that overlaps `rect` the most. Right after a display change Explorer can still
    /// report a monitor with its old size, which an exact match would miss.
    pub fn monitor(&self, rect: RECT) -> Option<&Monitor> {
        self.monitors
            .iter()
            .map(|m| (overlap(m.rect, rect), m))
            .filter(|(area, _)| *area > 0)
            .max_by_key(|(area, _)| *area)
            .map(|(_, m)| m)
    }

    /// Bounding box of every monitor, which a spanned wallpaper fills.
    pub fn bounds(&self) -> RECT {
        let rects = self.monitors.iter().map(|m| m.rect);
        RECT {
            left: rects.clone().map(|r| r.left).min().unwrap_or(0),
            top: rects.clone().map(|r| r.top).min().unwrap_or(0),
            right: rects.clone().map(|r| r.right).max().unwrap_or(0),
            bottom: rects.map(|r| r.bottom).max().unwrap_or(0),
        }
    }
}

/// Reads and decodes the wallpaper of every monitor. Needs COM on the calling thread.
pub fn read() -> Result<Desktop> {
    let wallpaper: IDesktopWallpaper =
        unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }?;
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL) }?;

    let placement = placement(unsafe { wallpaper.GetPosition() }?);
    let background = rgb(unsafe { wallpaper.GetBackgroundColor() }?);

    let mut decoded: HashMap<String, Option<Rc<Picture>>> = HashMap::new();
    let mut monitors = Vec::new();
    for index in 0..unsafe { wallpaper.GetMonitorDevicePathCount() }? {
        let id = CoString(unsafe { wallpaper.GetMonitorDevicePathAt(index) }?);
        // Monitors that Windows remembers but are not attached have no rect.
        let Ok(rect) = (unsafe { wallpaper.GetMonitorRECT(id.as_pcwstr()) }) else {
            continue;
        };
        if rect.right <= rect.left || rect.bottom <= rect.top {
            continue;
        }
        // One monitor that cannot be read must not leave the others without glass.
        let path = match unsafe { wallpaper.GetWallpaper(id.as_pcwstr()) } {
            Ok(path) => CoString(path).text(),
            Err(error) => {
                eprintln!("the wallpaper of a monitor could not be read: {error}");
                String::new()
            }
        };
        // An empty path is a solid colour desktop.
        let picture = if path.is_empty() {
            None
        } else {
            decoded
                .entry(path)
                .or_insert_with_key(|path| match decode(&factory, path) {
                    Ok(picture) => Some(Rc::new(picture)),
                    Err(error) => {
                        eprintln!("wallpaper {path} could not be read: {error}");
                        None
                    }
                })
                .clone()
        };
        monitors.push(Monitor { rect, picture });
    }

    Ok(Desktop {
        placement,
        background,
        monitors,
    })
}

/// Calls `on_change`, from a thread of its own, whenever the wallpaper may have changed.
/// The thread sleeps until Windows reports a write to one of the keys, so it costs no CPU.
pub fn watch(on_change: impl Fn() + Send + 'static) -> std::io::Result<()> {
    thread::Builder::new()
        .name("wallpaper-watch".into())
        .spawn(move || {
            if let Err(error) = watch_keys(on_change) {
                eprintln!("the wallpaper keys cannot be watched: {error}");
            }
        })
        .map(|_| ())
}

fn watch_keys(on_change: impl Fn()) -> Result<()> {
    let keys: Vec<Key> = WATCHED_KEYS.into_iter().filter_map(Key::open).collect();
    let events: Vec<HANDLE> = keys.iter().map(|key| key.event).collect();
    if keys.is_empty() {
        return Ok(());
    }
    for key in &keys {
        key.arm()?;
    }

    loop {
        // The event that wakes the wait is reset by it, so it is remembered here.
        let woke = unsafe { WaitForMultipleObjects(&events, false, INFINITE) };
        let first = woke.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if first >= events.len() {
            return Err(windows::core::Error::from_thread());
        }
        thread::sleep(SETTLE);
        for (index, key) in keys.iter().enumerate() {
            let fired =
                index == first || unsafe { WaitForSingleObject(key.event, 0) } == WAIT_OBJECT_0;
            // Before reading, so that a change made while painting is not missed.
            if fired {
                key.arm()?;
            }
        }
        on_change();
    }
}

/// A registry key with the event its change notification signals. Both live as long as the
/// thread that waits on them, which is the whole app.
struct Key {
    key: HKEY,
    event: HANDLE,
}

impl Key {
    fn open(path: PCWSTR) -> Option<Self> {
        let mut key = HKEY::default();
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_NOTIFY, &mut key) }
            .ok()
            .ok()?;
        match unsafe { CreateEventW(None, false, false, None) } {
            Ok(event) => Some(Self { key, event }),
            Err(_) => {
                let _ = unsafe { RegCloseKey(key) };
                None
            }
        }
    }

    // A notification fires once, so it is asked for again after each change, and only then:
    // asking while one is still pending would stack them up.
    fn arm(&self) -> Result<()> {
        unsafe {
            RegNotifyChangeKeyValue(
                self.key,
                true,
                REG_NOTIFY_CHANGE_LAST_SET,
                Some(self.event),
                true,
            )
        }
        .ok()
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.key);
            let _ = CloseHandle(self.event);
        }
    }
}

fn decode(factory: &IWICImagingFactory, path: &str) -> Result<Picture> {
    unsafe {
        let decoder = factory.CreateDecoderFromFilename(
            &HSTRING::from(path),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let (mut thumb_width, mut thumb_height) = thumbnail_size(width, height);

        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(
            &frame,
            thumb_width,
            thumb_height,
            WICBitmapInterpolationModeFant,
        )?;
        // Windows shows photos upright, so a phone picture stored sideways is turned too.
        // Turning the thumbnail is cheaper than turning the whole file.
        let (transform, turned) = transform(orientation(&frame));
        let rotator = factory.CreateBitmapFlipRotator()?;
        rotator.Initialize(&scaler, transform)?;
        if turned {
            (width, height) = (height, width);
            (thumb_width, thumb_height) = (thumb_height, thumb_width);
        }

        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &rotator,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None::<&IWICPalette>,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0; thumb_width as usize * thumb_height as usize * 4];
        converter.CopyPixels(std::ptr::null(), thumb_width * 4, &mut pixels)?;

        Ok(Picture {
            thumbnail: Image {
                width: thumb_width,
                height: thumb_height,
                pixels,
            },
            width,
            height,
        })
    }
}

/// The EXIF orientation of a JPEG, if it has one.
fn orientation(frame: &IWICBitmapFrameDecode) -> Option<u16> {
    let reader = unsafe { frame.GetMetadataQueryReader() }.ok()?;
    let mut value = PROPVARIANT::default();
    unsafe { reader.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut value) }.ok()?;
    u16::try_from(&value).ok()
}

/// What turns a picture with this EXIF orientation upright, and whether it swaps the sides.
/// The mirrored orientations (5 and 7) are left as they are: cameras do not produce them.
fn transform(orientation: Option<u16>) -> (WICBitmapTransformOptions, bool) {
    match orientation {
        Some(2) => (WICBitmapTransformFlipHorizontal, false),
        Some(3) => (WICBitmapTransformRotate180, false),
        Some(4) => (WICBitmapTransformFlipVertical, false),
        Some(6) => (WICBitmapTransformRotate90, true),
        Some(8) => (WICBitmapTransformRotate270, true),
        _ => (WICBitmapTransformRotate0, false),
    }
}

fn thumbnail_size(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= THUMBNAIL_SIDE {
        return (width, height);
    }
    let scale = f64::from(THUMBNAIL_SIDE) / f64::from(longest);
    let shrink = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    (shrink(width), shrink(height))
}

fn placement(position: DESKTOP_WALLPAPER_POSITION) -> Placement {
    match position {
        DWPOS_CENTER => Placement::Center,
        DWPOS_TILE => Placement::Tile,
        DWPOS_STRETCH => Placement::Stretch,
        DWPOS_FIT => Placement::Fit,
        DWPOS_SPAN => Placement::Span,
        _ => Placement::Fill,
    }
}

fn overlap(a: RECT, b: RECT) -> i64 {
    let width = i64::from(a.right.min(b.right) - a.left.max(b.left)).max(0);
    let height = i64::from(a.bottom.min(b.bottom) - a.top.max(b.top)).max(0);
    width * height
}

// COLORREF is 0x00BBGGRR.
fn rgb(color: COLORREF) -> Rgb {
    [0, 8, 16].map(|shift| ((color.0 >> shift) & 0xff) as f32)
}

/// A string that COM allocated for us to free.
struct CoString(PWSTR);

impl CoString {
    fn as_pcwstr(&self) -> PCWSTR {
        PCWSTR(self.0.0)
    }

    fn text(&self) -> String {
        if self.0.is_null() {
            return String::new();
        }
        unsafe { self.0.to_string() }.unwrap_or_default()
    }
}

impl Drop for CoString {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.0 as *const _)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_pictures_keep_their_size() {
        assert_eq!(thumbnail_size(800, 600), (800, 600));
    }

    #[test]
    fn large_pictures_shrink_to_the_longest_side() {
        assert_eq!(thumbnail_size(3840, 2160), (1024, 576));
        assert_eq!(thumbnail_size(1080, 2400), (461, 1024));
    }

    #[test]
    fn sideways_photos_are_turned_upright() {
        assert_eq!(transform(Some(6)), (WICBitmapTransformRotate90, true));
        assert_eq!(transform(Some(8)), (WICBitmapTransformRotate270, true));
        assert_eq!(transform(Some(3)), (WICBitmapTransformRotate180, false));
    }

    #[test]
    fn pictures_without_orientation_stay_as_they_are() {
        assert_eq!(transform(None), (WICBitmapTransformRotate0, false));
        assert_eq!(transform(Some(1)), (WICBitmapTransformRotate0, false));
    }

    #[test]
    fn monitors_are_matched_by_overlap() {
        let monitor = |left, right| Monitor {
            rect: RECT {
                left,
                top: 0,
                right,
                bottom: 1080,
            },
            picture: None,
        };
        let desktop = Desktop {
            placement: Placement::Fill,
            background: [0.0; 3],
            monitors: vec![monitor(-1920, 0), monitor(0, 2560)],
        };
        // Explorer still reports the old size of the right monitor.
        let resized = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };

        assert_eq!(desktop.monitor(resized).map(|m| m.rect.left), Some(0));
        assert!(
            desktop
                .monitor(RECT {
                    left: 5000,
                    top: 0,
                    right: 6000,
                    bottom: 100
                })
                .is_none()
        );
    }

    #[test]
    fn colorref_is_read_as_rgb() {
        assert_eq!(rgb(COLORREF(0x00_33_22_11)), [17.0, 34.0, 51.0]);
    }

    #[test]
    fn bounds_cover_every_monitor() {
        let monitor = |left, right| Monitor {
            rect: RECT {
                left,
                top: 0,
                right,
                bottom: 1080,
            },
            picture: None,
        };
        let desktop = Desktop {
            placement: Placement::Span,
            background: [0.0; 3],
            monitors: vec![monitor(-1920, 0), monitor(0, 2560)],
        };

        let bounds = desktop.bounds();

        assert_eq!(
            (bounds.left, bounds.top, bounds.right, bounds.bottom),
            (-1920, 0, 2560, 1080)
        );
    }
}
