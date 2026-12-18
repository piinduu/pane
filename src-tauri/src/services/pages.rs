//! Windows' own pages for what Pane does not do itself, such as choosing a Wi-Fi network.

use serde::Deserialize;
use ts_rs::TS;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use super::shell;

/// A closed list, so that a page cannot open any URI.
#[derive(Clone, Copy, Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SystemPage {
    /// The Wi-Fi and other networks to connect to, from the Windows quick settings.
    AvailableNetworks,
    NetworkSettings,
}

impl SystemPage {
    fn uri(self) -> &'static str {
        match self {
            Self::AvailableNetworks => "ms-availablenetworks:",
            Self::NetworkSettings => "ms-settings:network",
        }
    }

    /// Opens the page on a shell thread of its own. Call it while Pane still has the click that
    /// asked for it: that is what lets the page come to the front, and it is gone once the
    /// flyout that had the focus closes.
    pub fn open(self) {
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        let opened = shell::spawn("system-page", move || {
            if let Err(error) = shell::open_uri(self.uri()) {
                eprintln!("{} could not be opened: {error}", self.uri());
            }
        });
        if let Err(error) = opened {
            eprintln!("{} could not be opened: {error}", self.uri());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_page_opens_a_windows_uri() {
        assert_eq!(SystemPage::AvailableNetworks.uri(), "ms-availablenetworks:");
        assert_eq!(SystemPage::NetworkSettings.uri(), "ms-settings:network");
    }
}
