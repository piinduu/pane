//! The icons other apps keep in the notification area, such as Discord's or Steam's. Only the
//! taskbar receives them, so Pane opens the taskbar's own hidden icons under the menu bar and
//! leaves every click on them to the taskbar.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, ERROR_NOT_FOUND, HWND, POINT, RECT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationTextPattern, IUIAutomationTreeWalker, TreeScope_Descendants,
    UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_InvokePatternId, UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetForegroundWindow, GetShellWindow, GetWindowRect,
    IsWindowVisible, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos,
};
use windows::core::{Error, PCWSTR, Result, w};

use super::app_windows;
use super::com::Com;

const TASKBAR_CLASS: PCWSTR = w!("Shell_TrayWnd");
/// Holds the XAML of the taskbar. Automation leaves it out of the taskbar while the taskbar is
/// hidden, but still reaches it through its own window.
const TASKBAR_CONTENT_CLASS: PCWSTR = w!("Windows.UI.Composition.DesktopWindowContentBridge");
/// The taskbar keeps this window hidden while the hidden icons are closed.
const HIDDEN_ICONS_CLASS: PCWSTR = w!("TopLevelWindowForOverflowXamlIsland");

/// Every button of the notification area has this id and class, the `^` one included.
const TRAY_BUTTON_ID: &str = "SystemTrayIcon";
const TRAY_BUTTON_CLASS: &str = "SystemTray.NormalButton";
/// What the `^` button draws, open or closed. Its name is translated, so it is told apart by it.
const CHEVRON_GLYPH: &str = "\u{E971}";

/// The taskbar opens them at once. Closing, they stay on screen for a moment, longer after a click
/// outside them.
const SETTLE: Duration = Duration::from_millis(800);
/// The first time after Explorer starts, they are created before they open.
const FIRST_OPEN: Duration = Duration::from_secs(3);
/// Spent spinning rather than sleeping, which can take 15 ms, so that the hidden icons are moved
/// before their first frame shows them over the taskbar.
const SPIN: Duration = Duration::from_millis(50);

/// Where the hidden icons open, in physical pixels: centred on `centre`, with their top at `top`,
/// and at least `edge` away from the sides of `bounds`.
#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub centre: i32,
    pub top: i32,
    pub bounds: RECT,
    pub edge: i32,
}

/// Held while Pane presses the `^` button and waits for the result, so that two presses never
/// overlap.
static PRESSING: Mutex<()> = Mutex::new(());

/// Where the hidden icons were when Pane pressed the `^` button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Before {
    Hidden,
    /// Open, as nothing but a click on one of their icons takes the focus from them.
    InFront,
    /// Open behind an app one of their icons brought up, or closed but still on screen: after a
    /// click outside them they stay for a moment. Only the result of the press tells which.
    Behind,
}

impl Before {
    fn of(visible: bool, in_front: bool) -> Self {
        match (visible, in_front) {
            (false, _) => Self::Hidden,
            (true, true) => Self::InFront,
            (true, false) => Self::Behind,
        }
    }
}

/// What the press did, read from what the hidden icons do after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pressed {
    Opened,
    Closed,
}

/// Opens the hidden icons at `anchor`, or closes them if they are open. A press on the menu bar
/// does not close them, as the window in front never loses the focus to it. Blocks while the
/// taskbar answers, so it must not run on the main thread.
pub fn toggle(anchor: Anchor) -> Result<()> {
    with_automation(move |automation| {
        let _pressing = pressing();
        let chevron = chevron(automation)?;
        let Ok(window) = hidden_icons() else {
            return open_first(&chevron).and_then(|window| move_to(window, anchor));
        };
        match press(&chevron, window)? {
            Pressed::Opened => move_to(window, anchor),
            Pressed::Closed => {
                give_focus_back();
                Ok(())
            }
        }
    })
}

/// Closes the hidden icons if they are on screen. Must not run on the main thread.
pub fn close() -> Result<()> {
    if !is_on_screen() {
        return Ok(());
    }
    with_automation(|automation| {
        let _pressing = pressing();
        let window = hidden_icons()?;
        if !is_visible(window) {
            return Ok(());
        }
        let chevron = chevron(automation)?;
        if press(&chevron, window)? == Pressed::Opened {
            press(&chevron, window)?;
        }
        give_focus_back();
        Ok(())
    })
}

/// `close` on a thread of its own, for the main thread.
pub fn close_in_background() {
    if !is_on_screen() {
        return;
    }
    let spawned = thread::Builder::new()
        .name("hidden-icons-close".into())
        .spawn(|| {
            if let Err(error) = close() {
                eprintln!("the hidden icons could not be closed: {error}");
            }
        });
    if let Err(error) = spawned {
        eprintln!("the hidden icons cannot be closed: {error}");
    }
}

/// Explorer creates the hidden icons the first time they open after it starts, at sign-in too.
fn open_first(chevron: &IUIAutomationElement) -> Result<HWND> {
    invoke(chevron)?;
    wait_until(|| hidden_icons().is_ok_and(is_visible), FIRST_OPEN);
    hidden_icons()
}

fn is_on_screen() -> bool {
    hidden_icons().is_ok_and(is_visible)
}

fn press(chevron: &IUIAutomationElement, window: HWND) -> Result<Pressed> {
    let in_front = || unsafe { GetForegroundWindow() } == window;
    let before = Before::of(is_visible(window), in_front());
    invoke(chevron)?;
    Ok(match before {
        // Without the focus too: Windows may refuse it to the taskbar while a game is in front.
        Before::Hidden => {
            wait_until(|| is_visible(window), SETTLE);
            if is_visible(window) {
                Pressed::Opened
            } else {
                Pressed::Closed
            }
        }
        Before::InFront => {
            wait_until(|| !is_visible(window), SETTLE);
            Pressed::Closed
        }
        Before::Behind => {
            wait_until(|| in_front() || !is_visible(window), SETTLE);
            if in_front() {
                Pressed::Opened
            } else {
                Pressed::Closed
            }
        }
    })
}

fn move_to(window: HWND, anchor: Anchor) -> Result<()> {
    let width = place_at(window, anchor, None)?;
    // On a monitor with another scale than the taskbar's, the move makes them resize, and they
    // must be centred again with their new width.
    place_at(window, anchor, Some(width)).map(drop)
}

/// Places the window for its current width, unless that is `placed_for`. Returns the width.
fn place_at(window: HWND, anchor: Anchor, placed_for: Option<i32>) -> Result<i32> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect) }?;
    let width = rect.right - rect.left;
    if placed_for != Some(width) {
        let at = place(width, anchor);
        unsafe {
            SetWindowPos(
                window,
                None,
                at.x,
                at.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }?;
    }
    Ok(width)
}

/// The `^` button leaves the focus on the taskbar, which would stay out over the dock while it is
/// set to hide on its own. It goes to the app on top, or the desktop, as if the hidden icons had
/// closed on their own. Pane may hand it on: the click that closed them was its input.
fn give_focus_back() {
    if unsafe { GetForegroundWindow() } != taskbar().unwrap_or_default() {
        return;
    }
    let target = app_windows::topmost().unwrap_or_else(|| unsafe { GetShellWindow() });
    if !target.is_invalid() {
        let _ = unsafe { SetForegroundWindow(target) };
    }
}

/// Top-left corner for hidden icons `width` wide, centred on the anchor and kept inside its bounds.
fn place(width: i32, anchor: Anchor) -> POINT {
    let centred = anchor.centre - width / 2;
    let left = centred
        .min(anchor.bounds.right - anchor.edge - width)
        .max(anchor.bounds.left + anchor.edge);
    POINT {
        x: left,
        y: anchor.top,
    }
}

fn taskbar() -> Result<HWND> {
    unsafe { FindWindowW(TASKBAR_CLASS, PCWSTR::null()) }
}

fn hidden_icons() -> Result<HWND> {
    unsafe { FindWindowW(HIDDEN_ICONS_CLASS, PCWSTR::null()) }
}

fn is_visible(window: HWND) -> bool {
    unsafe { IsWindowVisible(window) }.as_bool()
}

fn chevron(automation: &IUIAutomation) -> Result<IUIAutomationElement> {
    let content = unsafe {
        FindWindowExW(
            Some(taskbar()?),
            None,
            TASKBAR_CONTENT_CLASS,
            PCWSTR::null(),
        )
    }?;
    let root = unsafe { automation.ElementFromHandle(content) }?;
    let condition = unsafe {
        automation.CreateAndCondition(
            &automation.CreatePropertyCondition(
                UIA_AutomationIdPropertyId,
                &VARIANT::from(TRAY_BUTTON_ID),
            )?,
            &automation.CreatePropertyCondition(
                UIA_ClassNamePropertyId,
                &VARIANT::from(TRAY_BUTTON_CLASS),
            )?,
        )
    }?;
    let buttons = unsafe { root.FindAll(TreeScope_Descendants, &condition) }?;
    let walker = unsafe { automation.RawViewWalker() }?;
    for index in 0..unsafe { buttons.Length() }? {
        let button = unsafe { buttons.GetElement(index) }?;
        if is_chevron(&texts(&walker, &button)) {
            return Ok(button);
        }
    }
    // With no icon left to hide, or the menu of hidden icons turned off in Settings, the taskbar
    // has no `^` button and shows every icon itself.
    Err(Error::new(
        ERROR_NOT_FOUND.to_hresult(),
        "the taskbar has no hidden icons",
    ))
}

/// The text of each child of `element`. The `^` button has its glyph in one of them.
fn texts(walker: &IUIAutomationTreeWalker, element: &IUIAutomationElement) -> Vec<String> {
    let mut texts = Vec::new();
    let mut child = unsafe { walker.GetFirstChildElement(element) }.ok();
    while let Some(current) = child {
        let text = unsafe {
            current
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .and_then(|pattern| pattern.DocumentRange())
                .and_then(|range| range.GetText(-1))
        };
        if let Ok(text) = text {
            texts.push(text.to_string());
        }
        child = unsafe { walker.GetNextSiblingElement(&current) }.ok();
    }
    texts
}

fn is_chevron(texts: &[String]) -> bool {
    texts.iter().any(|text| text == CHEVRON_GLYPH)
}

fn invoke(button: &IUIAutomationElement) -> Result<()> {
    let pattern: IUIAutomationInvokePattern =
        unsafe { button.GetCurrentPatternAs(UIA_InvokePatternId) }?;
    unsafe { pattern.Invoke() }
}

fn wait_until(done: impl Fn() -> bool, limit: Duration) {
    let start = Instant::now();
    while !done() && start.elapsed() < limit {
        if start.elapsed() < SPIN {
            thread::yield_now();
        } else {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Runs `work` on a thread with COM and an automation client, and waits for it. Automation
/// calls into the taskbar, which may need to reach back to the calling thread.
fn with_automation<T: Send>(work: impl FnOnce(&IUIAutomation) -> Result<T> + Send) -> Result<T> {
    thread::scope(|scope| {
        thread::Builder::new()
            .name("hidden-icons".into())
            .spawn_scoped(scope, || {
                let _com = Com::init()?;
                let automation: IUIAutomation =
                    unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }?;
                work(&automation)
            })
            .map_err(|error| Error::new(E_FAIL, error.to_string()))?
            .join()
            .unwrap_or_else(|_| Err(Error::new(E_FAIL, "the hidden icons thread panicked")))
    })
}

fn pressing() -> MutexGuard<'static, ()> {
    PRESSING.lock().unwrap_or_else(PoisonError::into_inner)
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

    fn anchor(centre: i32) -> Anchor {
        Anchor {
            centre,
            top: 38,
            bounds: MONITOR,
            edge: 8,
        }
    }

    #[test]
    fn hidden_icons_are_centred_under_the_button() {
        assert_eq!(place(234, anchor(1500)), POINT { x: 1383, y: 38 });
    }

    #[test]
    fn hidden_icons_stay_inside_the_monitor() {
        assert_eq!(place(234, anchor(1900)).x, 1920 - 8 - 234);
        assert_eq!(place(234, anchor(20)).x, 8);
    }

    #[test]
    fn hidden_icons_follow_a_monitor_left_of_the_primary_one() {
        let left_monitor = Anchor {
            bounds: RECT {
                left: -2560,
                top: 0,
                right: 0,
                bottom: 1440,
            },
            ..anchor(-10)
        };

        assert_eq!(place(300, left_monitor).x, -8 - 300);
    }

    #[test]
    fn hidden_icons_in_front_are_open_and_the_rest_on_screen_may_be_closing() {
        assert_eq!(Before::of(false, false), Before::Hidden);
        assert_eq!(Before::of(true, true), Before::InFront);
        assert_eq!(Before::of(true, false), Before::Behind);
    }

    #[test]
    fn the_chevron_is_told_apart_by_its_glyph() {
        assert!(is_chevron(&[String::new(), "\u{E971}".into()]));
        assert!(!is_chevron(&["ESP US".into()]));
        assert!(!is_chevron(&["\u{E839}".into()]));
        assert!(!is_chevron(&[]));
    }
}
