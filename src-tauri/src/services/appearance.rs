//! How Windows looks: dark or light mode, which the control center switches, and the accent
//! colour that it paints what is turned on with.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use serde::Serialize;
use ts_rs::TS;
use windows::Foundation::TypedEventHandler;
use windows::UI::Color;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, RegSetKeyValueW};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows::core::{IInspectable, PCWSTR, Result, w};

const PERSONALIZE_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
/// How long each window may take to hear of the new mode: a hung one is not waited for.
const BROADCAST_TIMEOUT_MS: u32 = 500;

/// The mode asked for last, and the lock that lets one switch at a time write it, so that quick
/// clicks always end on the last one and never leave the two values apart.
static WANTED_DARK: AtomicBool = AtomicBool::new(false);
static SWITCHING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Appearance {
    pub dark: bool,
    /// The accent that fills what is on over dark surfaces, with dark text, as `#rrggbb`. It is
    /// the light accent of WinUI's dark mode.
    pub accent_on_dark: String,
    /// The accent that fills what is on over light surfaces, with light text.
    pub accent_on_light: String,
}

/// Follows the appearance while it lives.
pub struct AppearanceWatch {
    current: Arc<Mutex<Option<Appearance>>>,
    // UISettings only raises its events while this instance is alive.
    settings: UISettings,
    token: i64,
}

impl AppearanceWatch {
    /// `on_change` runs on a Windows thread pool thread.
    pub fn start(on_change: impl Fn(Appearance) + Send + Sync + 'static) -> Result<Self> {
        let current = Arc::new(Mutex::new(None));
        let on_change = Arc::new(on_change);
        let report = {
            let current = Arc::clone(&current);
            move || {
                // Held from the read to the call, so that two reports that come together cannot
                // send an older appearance after a newer one.
                let mut current = current.lock().unwrap_or_else(PoisonError::into_inner);
                match read() {
                    Ok(appearance) if current.as_ref() != Some(&appearance) => {
                        *current = Some(appearance.clone());
                        on_change(appearance);
                    }
                    Ok(_) => {}
                    Err(error) => eprintln!("the appearance could not be read: {error}"),
                }
                Ok(())
            }
        };

        let settings = UISettings::new()?;
        let on_colors = report.clone();
        // Before the first read, so that no change falls between the two.
        let token = settings.ColorValuesChanged(
            &TypedEventHandler::<UISettings, IInspectable>::new(move |_, _| on_colors()),
        )?;
        report()?;
        Ok(Self {
            current,
            settings,
            token,
        })
    }

    pub fn current(&self) -> Option<Appearance> {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for AppearanceWatch {
    fn drop(&mut self) {
        let _ = self.settings.RemoveColorValuesChanged(self.token);
    }
}

fn read() -> Result<Appearance> {
    let settings = UISettings::new()?;
    Ok(Appearance {
        dark: is_dark(settings.GetColorValue(UIColorType::Foreground)?),
        accent_on_dark: css(settings.GetColorValue(UIColorType::AccentLight2)?),
        accent_on_light: css(settings.GetColorValue(UIColorType::AccentDark1)?),
    })
}

/// Light text is how Windows tells an app that it is in dark mode. The weights are the ones
/// Microsoft gives to tell a light colour from a dark one.
fn is_dark(text: Color) -> bool {
    5 * u32::from(text.G) + 2 * u32::from(text.R) + u32::from(text.B) > 8 * 128
}

fn css(color: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color.R, color.G, color.B)
}

/// Switches apps and Windows itself to dark or light mode, as Settings does. The change comes
/// back as a report once Windows has made it.
pub fn set_dark(dark: bool) {
    WANTED_DARK.store(dark, Ordering::SeqCst);
    // Every window gets the broadcast in turn, so it does not wait on the caller's thread.
    let spawned = thread::Builder::new().name("appearance".into()).spawn(|| {
        let _switching = SWITCHING.lock().unwrap_or_else(PoisonError::into_inner);
        let light = u32::from(!WANTED_DARK.load(Ordering::SeqCst));
        for value in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let written = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    PERSONALIZE_KEY,
                    value,
                    REG_DWORD.0,
                    Some((&raw const light).cast()),
                    size_of::<u32>() as u32,
                )
            };
            if let Err(error) = written.ok() {
                eprintln!("the dark mode could not be saved: {error}");
                return;
            }
        }
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                BROADCAST_TIMEOUT_MS,
                None,
            )
        };
    });
    if let Err(error) = spawned {
        eprintln!("the dark mode cannot be switched: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(r: u8, g: u8, b: u8) -> Color {
        Color {
            A: 255,
            R: r,
            G: g,
            B: b,
        }
    }

    #[test]
    fn white_text_means_dark_mode() {
        assert!(is_dark(color(255, 255, 255)));
        assert!(!is_dark(color(0, 0, 0)));
    }

    #[test]
    fn colours_as_css() {
        assert_eq!(css(color(0, 120, 212)), "#0078d4");
        assert_eq!(css(color(255, 8, 0)), "#ff0800");
    }
}
