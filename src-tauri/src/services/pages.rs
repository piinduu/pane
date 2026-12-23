//! Windows' own pages for what Pane does not do itself, such as choosing a Wi-Fi network.

use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use ts_rs::TS;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_A, VK_ESCAPE, VK_LWIN, VK_N};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW,
    WS_EX_TOPMOST,
};

use super::window::class_name;
use super::{keys, shell};

/// How long a system page may take to close and give the focus back.
const CLOSE_TIMEOUT: Duration = Duration::from_millis(500);

/// A closed list, so that a page cannot open any URI.
#[derive(Clone, Copy, Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SystemPage {
    /// The Wi-Fi and other networks to connect to, from the Windows quick settings.
    AvailableNetworks,
    NetworkSettings,
    /// Brightness, airplane mode, accessibility and the rest Pane leaves to Windows.
    QuickSettings,
    /// The notifications and the calendar.
    Notifications,
    PowerSettings,
    /// The Start menu, which with the taskbar hidden only the Windows key would open.
    Start,
}

#[derive(Debug, PartialEq, Eq)]
enum Opener {
    Uri(&'static str),
    /// Windows + this key, as the taskbar opens these pages. The page gets the focus, and it
    /// closes on a click outside or on the same keys again.
    WindowsKey(VIRTUAL_KEY),
    /// The Windows key alone, which opens Start and closes it again.
    WindowsKeyAlone,
}

impl SystemPage {
    fn opener(self) -> Opener {
        match self {
            Self::AvailableNetworks => Opener::Uri("ms-availablenetworks:"),
            Self::NetworkSettings => Opener::Uri("ms-settings:network"),
            // `ms-actioncenter:controlcenter` opens it without the focus on build 26300, and then
            // nothing closes it but Windows + A.
            Self::QuickSettings => Opener::WindowsKey(VK_A),
            // On build 26300 `ms-actioncenter:` opens nothing, or the quick settings.
            Self::Notifications => Opener::WindowsKey(VK_N),
            Self::PowerSettings => Opener::Uri("ms-settings:powersleep"),
            Self::Start => Opener::WindowsKeyAlone,
        }
    }

    /// Call it from the click that asked for it, while Pane still has that input: that is what lets
    /// a page come to the front. From the flyout, that means before it closes and loses the focus.
    pub fn open(self) {
        match self.opener() {
            Opener::Uri(uri) => open_uri(uri),
            Opener::WindowsKey(key) => keys::press_with_windows_key(key),
            Opener::WindowsKeyAlone => {
                if !keys::press(VK_LWIN) {
                    log_error!("{self:?} could not be opened");
                }
            }
        }
    }
}

/// Closes the system page that has the focus, if it is one of the shell's own: notifications,
/// quick settings, Start or Search. A panel of Pane opening beside it could not take the focus
/// otherwise, and then neither of them would close on a click outside. Returns once the focus
/// has moved on, or after a short while.
pub fn close_focused_system_page() {
    let focused = unsafe { GetForegroundWindow() };
    let ex_style = unsafe { GetWindowLongPtrW(focused, GWL_EXSTYLE) } as u32;
    if focused.is_invalid() || !is_shell_page(&class_name(focused), ex_style) {
        return;
    }
    // Escape reaches the page, which has the focus, and every one of them closes with it.
    if !keys::press(VK_ESCAPE) {
        log_error!("the system page in front could not be closed");
        return;
    }
    let deadline = Instant::now() + CLOSE_TIMEOUT;
    while unsafe { GetForegroundWindow() } == focused && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
}

/// Quick settings run in their own window class; notifications, Start and Search are topmost
/// CoreWindows, unlike the CoreWindow of a regular Store app.
fn is_shell_page(class: &str, ex_style: u32) -> bool {
    class == "ControlCenterWindow"
        || (class == "Windows.UI.Core.CoreWindow" && ex_style & WS_EX_TOPMOST.0 != 0)
}

fn open_uri(uri: &'static str) {
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let opened = shell::spawn("system-page", move || {
        if let Err(error) = shell::open_uri(uri) {
            log_error!("{uri} could not be opened: {error}");
        }
    });
    if let Err(error) = opened {
        log_error!("{uri} could not be opened: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_with_a_working_uri_open_by_it() {
        assert_eq!(
            SystemPage::AvailableNetworks.opener(),
            Opener::Uri("ms-availablenetworks:")
        );
        assert_eq!(
            SystemPage::NetworkSettings.opener(),
            Opener::Uri("ms-settings:network")
        );
        assert_eq!(
            SystemPage::PowerSettings.opener(),
            Opener::Uri("ms-settings:powersleep")
        );
    }

    #[test]
    fn pages_of_the_shell_are_told_apart_from_apps() {
        assert!(is_shell_page("ControlCenterWindow", 0));
        assert!(is_shell_page("Windows.UI.Core.CoreWindow", WS_EX_TOPMOST.0));
        assert!(!is_shell_page("Windows.UI.Core.CoreWindow", 0));
        assert!(!is_shell_page(
            "CASCADIA_HOSTING_WINDOW_CLASS",
            WS_EX_TOPMOST.0
        ));
    }

    #[test]
    fn shell_pages_open_with_their_windows_key() {
        assert_eq!(SystemPage::QuickSettings.opener(), Opener::WindowsKey(VK_A));
        assert_eq!(SystemPage::Notifications.opener(), Opener::WindowsKey(VK_N));
        assert_eq!(SystemPage::Start.opener(), Opener::WindowsKeyAlone);
    }
}
