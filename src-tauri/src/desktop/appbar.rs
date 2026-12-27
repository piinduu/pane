use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, RGN_ERROR, RGN_OR, SetWindowRgn,
};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_TOP, ABM_ACTIVATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS,
    ABM_WINDOWPOSCHANGED, ABN_FULLSCREENAPP, ABN_POSCHANGED, APPBARDATA, DefSubclassProc,
    RemoveWindowSubclass, SHAppBarMessage, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, RegisterWindowMessageW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowPos, ShowWindow, WINDOWPOS, WM_ACTIVATE, WM_APP, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_NCDESTROY, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING,
};
use windows::core::w;

use super::monitor;

pub const CALLBACK_MESSAGE: u32 = WM_APP + 1;
const SUBCLASS_ID: usize = 1;

#[derive(Clone, Copy)]
pub struct Events {
    pub fullscreen: fn(),
    pub display: fn(),
    /// The shell moved the bar on its own, for example to make room for another app bar.
    pub moved: fn(),
    /// Explorer created the taskbar again, usually after a restart.
    pub shell_restarted: fn(),
}

#[derive(Clone, Copy)]
struct AppBar {
    events: Events,
    dock: Option<Dock>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
}

/// Where a bar sits on its monitor: a band `thickness` pixels deep along `edge`, reserved for
/// it. Its window covers the whole band, or with `width` only that many pixels in the middle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub edge: Edge,
    pub thickness: i32,
    pub width: Option<i32>,
}

impl Placement {
    /// Whether both take the same band of a monitor, however wide their windows are.
    fn same_band(self, other: Self) -> bool {
        self.edge == other.edge && self.thickness == other.thickness
    }

    fn shell_edge(self) -> u32 {
        match self.edge {
            Edge::Top => ABE_TOP,
            Edge::Bottom => ABE_BOTTOM,
        }
    }

    fn band(self, monitor: RECT) -> RECT {
        let mut band = monitor;
        self.fit(&mut band);
        band
    }

    /// Gives `band` the bar's thickness again from the edge side, after the shell has moved that
    /// side to make room for other bars.
    fn fit(self, band: &mut RECT) {
        match self.edge {
            Edge::Top => band.bottom = band.top + self.thickness,
            Edge::Bottom => band.top = band.bottom - self.thickness,
        }
    }

    fn window(self, band: RECT) -> RECT {
        let Some(width) = self.width else {
            return band;
        };
        let width = width.min(band.right - band.left);
        let left = band.left + (band.right - band.left - width) / 2;
        RECT {
            left,
            right: left + width,
            ..band
        }
    }

    /// `window` reaching further into the screen than its band, and across all of `band` if asked.
    fn reach(self, window: RECT, band: RECT, reach: Reach) -> RECT {
        let wider = if reach.across {
            RECT {
                left: band.left,
                right: band.right,
                ..window
            }
        } else {
            window
        };
        match self.edge {
            Edge::Top => RECT {
                bottom: wider.bottom + reach.inward,
                ..wider
            },
            Edge::Bottom => RECT {
                top: wider.top - reach.inward,
                ..wider
            },
        }
    }
}

/// How far a bar's window reaches past its band, which is not reserved for it: `inward` pixels
/// from its edge into the screen and, if `across`, the whole width of the monitor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    pub inward: i32,
    pub across: bool,
}

/// Most areas past its band that a clipped window shows at once.
pub const MAX_SHOWN: usize = 2;

/// All that is left of a concealed window. With nothing at all left, WebView2 could take the page for
/// covered and stop drawing it.
const ONE_PIXEL: RECT = RECT {
    left: 0,
    top: 0,
    right: 1,
    bottom: 1,
};

/// Areas of a window past its band, in the window's pixels, that it shows and takes clicks in.
/// Empty ones show nothing.
type Shown = [RECT; MAX_SHOWN];

#[derive(Clone, Copy)]
struct Dock {
    placement: Placement,
    requested: RECT,
    /// What the shell gave for `requested`.
    band: RECT,
    /// The window within the band.
    window: RECT,
    reach: Reach,
    /// A clipped window shows and takes clicks only in its band and these areas.
    clip: Option<Shown>,
    concealed: bool,
}

impl Dock {
    fn shown(self) -> RECT {
        self.placement
            .reach(self.window, self.requested, self.reach)
    }

    /// The parts of the window it shows, in its own coordinates, when it is clipped.
    fn region(self) -> Option<Vec<RECT>> {
        if self.concealed {
            return Some(vec![ONE_PIXEL]);
        }
        let shown = self.shown();
        let band = RECT {
            left: self.window.left - shown.left,
            top: self.window.top - shown.top,
            right: self.window.right - shown.left,
            bottom: self.window.bottom - shown.top,
        };
        self.clip.map(|areas| {
            std::iter::once(band)
                .chain(areas.into_iter().filter(|area| !is_empty(*area)))
                .collect()
        })
    }
}

thread_local! {
    static APPBARS: RefCell<HashMap<usize, AppBar>> = RefCell::new(HashMap::new());
}

pub fn register(hwnd: HWND, events: Events) -> bool {
    let announced = announce(hwnd);
    if !unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0) }.as_bool() {
        if announced {
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(hwnd)) };
        }
        return false;
    }

    let bar = AppBar { events, dock: None };
    APPBARS.with_borrow_mut(|bars| bars.insert(key(hwnd), bar));
    announced
}

/// The bar's window within its band, leaving out any overhang.
pub fn window(hwnd: HWND) -> Option<RECT> {
    dock(hwnd).map(|dock| dock.window)
}

/// Lets the bar's window reach past its band, over whatever is there, without reserving it. The
/// band and the work area stay as they are.
pub fn set_reach(hwnd: HWND, reach: Reach) -> windows::core::Result<()> {
    let Some(before) = dock(hwnd).filter(|dock| dock.reach != reach) else {
        return Ok(());
    };
    let dock = Dock { reach, ..before };
    set_dock(hwnd, Some(dock));
    move_and_clip(hwnd, Some(before), dock)
}

/// Clips the bar's window to its band and `areas`, in the window's pixels: the rest of it shows
/// nothing and lets clicks through, so that what shows past the band can change without moving
/// the window. At most `MAX_SHOWN` areas.
pub fn set_clip(hwnd: HWND, areas: &[RECT]) -> windows::core::Result<()> {
    let mut clip = [RECT::default(); MAX_SHOWN];
    for (slot, area) in clip.iter_mut().zip(areas) {
        *slot = *area;
    }
    let Some(before) = dock(hwnd).filter(|dock| dock.clip != Some(clip)) else {
        return Ok(());
    };
    let dock = Dock {
        clip: Some(clip),
        ..before
    };
    set_dock(hwnd, Some(dock));
    clip_again(hwnd, Some(before), dock)
}

/// Shows nothing of the bar's window, wherever it moves meanwhile, until it is called with `false`.
pub fn conceal(hwnd: HWND, concealed: bool) -> windows::core::Result<()> {
    let Some(before) = dock(hwnd).filter(|dock| dock.concealed != concealed) else {
        return Ok(());
    };
    let dock = Dock {
        concealed,
        ..before
    };
    set_dock(hwnd, Some(dock));
    clip_again(hwnd, Some(before), dock)
}

/// When to ask the shell for a band.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Reserve {
    /// After a display change the shell recalculates work areas, even if the band stays the same.
    Always,
    /// Explorer lays out every window on the monitor each time, and asking again for the same band
    /// from `ABN_POSCHANGED` would make it send another one, without end.
    IfChanged,
}

/// Puts the bar's window in its band at the edge of `monitor`.
pub fn place(
    hwnd: HWND,
    monitor: RECT,
    placement: Placement,
    reserve: Reserve,
) -> windows::core::Result<()> {
    let mut abd = APPBARDATA {
        uEdge: placement.shell_edge(),
        rc: placement.band(monitor),
        ..data(hwnd)
    };

    unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut abd) };
    placement.fit(&mut abd.rc);
    let requested = abd.rc;
    let before = dock(hwnd);
    let mut dock = Dock {
        placement,
        requested,
        band: requested,
        window: placement.window(requested),
        reach: before.map(|dock| dock.reach).unwrap_or_default(),
        clip: before.and_then(|dock| dock.clip),
        concealed: before.is_some_and(|dock| dock.concealed),
    };
    let reserved = before
        .filter(|dock| dock.placement.same_band(placement) && dock.requested == requested)
        .filter(|_| reserve == Reserve::IfChanged);
    if let Some(reserved) = reserved {
        if reserved.placement == placement {
            return Ok(());
        }
        dock.band = reserved.band;
    } else {
        set_dock(hwnd, Some(dock));
        unsafe { SHAppBarMessage(ABM_SETPOS, &mut abd) };
        dock.band = abd.rc;
    }
    dock.window = placement.window(dock.band);
    set_dock(hwnd, Some(dock));
    move_and_clip(hwnd, before, dock)
}

// The region is in the coordinates of the window, so it changes before the window moves: after,
// the old one would cut the moved window for a moment.
fn move_and_clip(hwnd: HWND, before: Option<Dock>, dock: Dock) -> windows::core::Result<()> {
    clip_again(hwnd, before, dock)?;
    move_window(hwnd, dock.shown())
}

fn clip_again(hwnd: HWND, before: Option<Dock>, dock: Dock) -> windows::core::Result<()> {
    let region = dock.region();
    if region == before.and_then(Dock::region) {
        return Ok(());
    }
    set_region(hwnd, region.as_deref())
}

fn set_region(hwnd: HWND, rects: Option<&[RECT]>) -> windows::core::Result<()> {
    let Some(rects) = rects else {
        unsafe { SetWindowRgn(hwnd, None, true) };
        return Ok(());
    };
    let region = unsafe { CreateRectRgn(0, 0, 0, 0) };
    if region.is_invalid() {
        return Err(region_error("create"));
    }
    let combined = rects.iter().all(|rect| unsafe {
        let part = CreateRectRgn(rect.left, rect.top, rect.right, rect.bottom);
        let combined = !part.is_invalid()
            && CombineRgn(Some(region), Some(region), Some(part), RGN_OR) != RGN_ERROR;
        let _ = DeleteObject(part.into());
        combined
    });
    // Once set, the region belongs to the system.
    if !combined || unsafe { SetWindowRgn(hwnd, Some(region), true) } == 0 {
        unsafe {
            let _ = DeleteObject(region.into());
        }
        return Err(region_error(if combined { "set" } else { "combine" }));
    }
    Ok(())
}

// GDI does not set the last error when it fails.
fn region_error(step: &str) -> windows::core::Error {
    windows::core::Error::new(E_FAIL, format!("could not {step} the window region"))
}

fn is_empty(rect: RECT) -> bool {
    rect.right <= rect.left || rect.bottom <= rect.top
}

fn move_window(hwnd: HWND, rect: RECT) -> windows::core::Result<()> {
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
}

pub fn remove(hwnd: HWND) {
    APPBARS.with_borrow_mut(|bars| bars.remove(&key(hwnd)));
    unsafe {
        let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
        SHAppBarMessage(ABM_REMOVE, &mut data(hwnd));
    }
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_WINDOWPOSCHANGING => {
            if let Some(dock) = dock(hwnd) {
                let rect = dock.shown();
                let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
                if !pos.flags.contains(SWP_NOMOVE) {
                    pos.x = rect.left;
                    pos.y = rect.top;
                }
                if !pos.flags.contains(SWP_NOSIZE) {
                    pos.cx = rect.right - rect.left;
                    pos.cy = rect.bottom - rect.top;
                }
            }
        }
        WM_WINDOWPOSCHANGED => {
            unsafe { SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut data(hwnd)) };
            // Windows 11 minimizes the windows of a monitor that goes away, and a bar has nowhere
            // to be minimized to. Restoring it runs WM_WINDOWPOSCHANGING, which puts it back in its
            // band on whichever monitor it was placed on meanwhile.
            if unsafe { IsIconic(hwnd) }.as_bool() {
                let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
            }
        }
        WM_ACTIVATE => {
            unsafe { SHAppBarMessage(ABM_ACTIVATE, &mut data(hwnd)) };
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            if let Some(bar) = appbar(hwnd) {
                (bar.events.display)();
            }
        }
        CALLBACK_MESSAGE => on_shell_notification(hwnd, wparam.0 as u32),
        WM_NCDESTROY => remove(hwnd),
        msg if msg != 0 && msg == taskbar_created() => on_shell_restarted(hwnd),
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn on_shell_notification(hwnd: HWND, notification: u32) {
    let Some(bar) = appbar(hwnd) else {
        return;
    };

    match notification {
        ABN_POSCHANGED => redock(hwnd),
        ABN_FULLSCREENAPP => (bar.events.fullscreen)(),
        _ => {}
    }
}

fn on_shell_restarted(hwnd: HWND) {
    let Some(bar) = appbar(hwnd) else {
        return;
    };
    // First, so that the bar is placed against the taskbar as it will stay.
    (bar.events.shell_restarted)();
    // TaskbarCreated is also broadcast without a restart (for example when the taskbar changes
    // DPI), and ABM_NEW fails on a bar that is still registered. Removing it first makes a
    // failure here a real one.
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(hwnd)) };
    if !announce(hwnd) {
        log_error!("app bar could not be registered again after the shell restarted");
        return;
    }
    set_dock(hwnd, None);
    if let Err(error) = set_region(hwnd, None) {
        log_error!("app bar could not drop its region: {error}");
    }
    if let Some(dock) = bar.dock {
        dock_on_current_monitor(hwnd, dock.placement);
        if let Err(error) = set_reach(hwnd, dock.reach) {
            log_error!("app bar could not reach past its band again: {error}");
        }
        if let Some(clip) = dock.clip
            && let Err(error) = set_clip(hwnd, &clip)
        {
            log_error!("app bar could not be clipped again: {error}");
        }
    }
    (bar.events.fullscreen)();
}

fn redock(hwnd: HWND) {
    if let Some(dock) = dock(hwnd) {
        dock_on_current_monitor(hwnd, dock.placement);
    }
}

fn dock_on_current_monitor(hwnd: HWND, placement: Placement) {
    let Some(bounds) = monitor::rect(monitor::of(hwnd)) else {
        return;
    };
    let before = dock(hwnd).map(|dock| dock.window);
    if let Err(error) = place(hwnd, bounds, placement, Reserve::IfChanged) {
        log_error!("app bar could not be placed again: {error}");
    }
    if let Some(bar) = appbar(hwnd)
        && bar.dock.map(|dock| dock.window) != before
    {
        (bar.events.moved)();
    }
}

fn announce(hwnd: HWND) -> bool {
    let mut abd = APPBARDATA {
        uCallbackMessage: CALLBACK_MESSAGE,
        ..data(hwnd)
    };
    unsafe { SHAppBarMessage(ABM_NEW, &mut abd) != 0 }
}

fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn appbar(hwnd: HWND) -> Option<AppBar> {
    APPBARS.with_borrow(|bars| bars.get(&key(hwnd)).copied())
}

fn dock(hwnd: HWND) -> Option<Dock> {
    appbar(hwnd)?.dock
}

fn set_dock(hwnd: HWND, dock: Option<Dock>) {
    APPBARS.with_borrow_mut(|bars| {
        if let Some(bar) = bars.get_mut(&key(hwnd)) {
            bar.dock = dock;
        }
    });
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        ..Default::default()
    }
}

fn key(hwnd: HWND) -> usize {
    hwnd.0 as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    fn sides(rect: RECT) -> (i32, i32, i32, i32) {
        (rect.left, rect.top, rect.right, rect.bottom)
    }

    #[test]
    fn top_bars_take_a_band_from_the_top() {
        let placement = Placement {
            edge: Edge::Top,
            thickness: 32,
            width: None,
        };

        assert_eq!(sides(placement.band(MONITOR)), (0, 0, 1920, 32));
    }

    #[test]
    fn bottom_bars_take_a_band_from_the_bottom() {
        let placement = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: None,
        };

        assert_eq!(sides(placement.band(MONITOR)), (0, 1012, 1920, 1080));
    }

    #[test]
    fn a_band_moved_by_the_shell_keeps_its_thickness() {
        let placement = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: None,
        };
        // The shell made room for a taskbar that is always shown.
        let mut band = RECT {
            bottom: 1032,
            ..placement.band(MONITOR)
        };

        placement.fit(&mut band);

        assert_eq!(sides(band), (0, 964, 1920, 1032));
    }

    #[test]
    fn windows_cover_the_whole_band_by_default() {
        let placement = Placement {
            edge: Edge::Top,
            thickness: 32,
            width: None,
        };
        let band = placement.band(MONITOR);

        assert_eq!(placement.window(band), band);
    }

    #[test]
    fn narrow_windows_are_centred_in_their_band() {
        let placement = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: Some(300),
        };
        let band = RECT {
            left: -1920,
            right: 0,
            ..placement.band(MONITOR)
        };

        assert_eq!(sides(placement.window(band)), (-1110, 1012, -810, 1080));
    }

    #[test]
    fn windows_never_get_wider_than_their_band() {
        let placement = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: Some(5000),
        };
        let band = placement.band(MONITOR);

        assert_eq!(placement.window(band), band);
    }

    #[test]
    fn an_overhang_reaches_into_the_screen_from_either_edge() {
        let window = RECT {
            left: 100,
            top: 1012,
            right: 400,
            bottom: 1080,
        };
        let bottom = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: Some(300),
        };
        let top = Placement {
            edge: Edge::Top,
            ..bottom
        };

        let inward = Reach {
            inward: 40,
            ..Reach::default()
        };

        assert_eq!(
            sides(bottom.reach(window, MONITOR, inward)),
            (100, 972, 400, 1080)
        );
        assert_eq!(
            sides(top.reach(window, MONITOR, inward)),
            (100, 1012, 400, 1120)
        );
        assert_eq!(bottom.reach(window, MONITOR, Reach::default()), window);
    }

    #[test]
    fn a_reach_across_takes_the_whole_band_however_the_window_is_centred() {
        let bottom = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: Some(321),
        };
        let band = bottom.band(MONITOR);
        let reach = Reach {
            inward: 200,
            across: true,
        };

        assert_eq!(
            sides(bottom.reach(bottom.window(band), band, reach)),
            (0, 812, 1920, 1080)
        );
    }

    #[test]
    fn a_clipped_window_shows_its_band_and_its_areas() {
        let window = RECT {
            left: 800,
            top: 1012,
            right: 1120,
            bottom: 1080,
        };
        let name = RECT {
            left: 100,
            top: 0,
            right: 200,
            bottom: 30,
        };
        let dock = Dock {
            placement: Placement {
                edge: Edge::Bottom,
                thickness: 68,
                width: Some(320),
            },
            requested: MONITOR,
            band: MONITOR,
            window,
            reach: Reach {
                inward: 40,
                across: true,
            },
            clip: Some([name, RECT::default()]),
            concealed: false,
        };

        assert_eq!(
            dock.region()
                .map(|rects| rects.into_iter().map(sides).collect::<Vec<_>>()),
            Some(vec![(800, 40, 1120, 108), (100, 0, 200, 30)])
        );
        assert_eq!(Dock { clip: None, ..dock }.region(), None);

        let concealed = Dock {
            concealed: true,
            ..dock
        };
        assert_eq!(concealed.region(), Some(vec![ONE_PIXEL]));
    }

    #[test]
    fn only_the_width_of_the_window_can_change_within_a_band() {
        let placement = Placement {
            edge: Edge::Bottom,
            thickness: 68,
            width: Some(300),
        };
        let wider = Placement {
            width: Some(360),
            ..placement
        };
        let thicker = Placement {
            thickness: 70,
            ..placement
        };

        assert!(placement.same_band(wider));
        assert!(!placement.same_band(thicker));
    }
}
