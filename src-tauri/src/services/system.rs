//! Windows settings that Pane follows: whether it may draw glass and how the user writes the
//! time.

use std::sync::Arc;

use serde::Serialize;
use ts_rs::TS;
use windows::Foundation::{EventHandler, TypedEventHandler};
use windows::System::Power::{EnergySaverStatus, PowerManager};
use windows::UI::ViewManagement::UISettings;
use windows::Win32::Globalization::{GetLocaleInfoEx, GetUserDefaultLocaleName, LOCALE_SSHORTTIME};
use windows::core::{IInspectable, PCWSTR, Result};

/// LOCALE_NAME_MAX_LENGTH, which the crate only has behind a much larger feature.
const LOCALE_NAME_LENGTH: usize = 85;

/// How the user's regional format writes dates and times. The page's own language follows the
/// Windows display language instead, which can differ (English Windows set to Spain's format).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClockFormat {
    /// BCP 47 tag such as `es-ES`, or empty if Windows does not give one.
    pub locale: String,
    pub hour12: bool,
}

pub fn clock_format() -> ClockFormat {
    let mut name = [0; LOCALE_NAME_LENGTH];
    let length = unsafe { GetUserDefaultLocaleName(&mut name) };
    let locale = text(&name, length);

    // A null locale name is the user's default.
    let mut pattern = [0; 80];
    let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SSHORTTIME, Some(&mut pattern)) };

    ClockFormat {
        locale: language_tag(&locale).to_owned(),
        hour12: uses_12_hours(&text(&pattern, length)),
    }
}

/// The text of a buffer that a Win32 call filled, `length` counting the final null.
fn text(buffer: &[u16], length: i32) -> String {
    let length = usize::try_from(length).unwrap_or(0).saturating_sub(1);
    String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
}

/// Windows can append a sort order (`es-ES_tradnl`), which is not part of a language tag.
fn language_tag(locale: &str) -> &str {
    locale.split('_').next().unwrap_or_default()
}

/// Whether a Windows time pattern (`HH:mm`, `h:mm tt`) counts hours to 12. Text between single
/// quotes is literal, as in the French Canadian `HH 'h' mm`.
fn uses_12_hours(pattern: &str) -> bool {
    pattern
        .split('\'')
        .step_by(2)
        .any(|outside_quotes| outside_quotes.contains('h'))
}

/// Glass is drawn unless the user turned "Transparency effects" off or energy saver is on.
/// Pane's glass does not need DWM, so DWM's own state does not matter here.
pub fn glass_allowed() -> Result<bool> {
    let effects = UISettings::new()?.AdvancedEffectsEnabled()?;
    let saver = PowerManager::EnergySaverStatus()?;
    Ok(allowed(effects, saver))
}

fn allowed(effects: bool, saver: EnergySaverStatus) -> bool {
    effects && saver != EnergySaverStatus::On
}

/// Reports changes to [`glass_allowed`] while it lives.
pub struct GlassWatch {
    // UISettings only raises its events while this instance is alive.
    settings: UISettings,
    effects_token: i64,
    saver_token: i64,
}

impl GlassWatch {
    /// `on_change` runs on a Windows thread pool thread.
    pub fn start(on_change: impl Fn(bool) + Send + Sync + 'static) -> Result<Self> {
        let on_change = Arc::new(on_change);
        let report = move || {
            match glass_allowed() {
                Ok(allowed) => on_change(allowed),
                Err(error) => eprintln!("the glass settings could not be read: {error}"),
            }
            Ok(())
        };

        let settings = UISettings::new()?;
        let on_effects = report.clone();
        let effects_token =
            settings.AdvancedEffectsEnabledChanged(
                &TypedEventHandler::<UISettings, IInspectable>::new(move |_, _| on_effects()),
            )?;
        let saver_token = PowerManager::EnergySaverStatusChanged(
            &EventHandler::<IInspectable>::new(move |_, _| report()),
        )?;

        Ok(Self {
            settings,
            effects_token,
            saver_token,
        })
    }
}

impl Drop for GlassWatch {
    fn drop(&mut self) {
        let _ = self
            .settings
            .RemoveAdvancedEffectsEnabledChanged(self.effects_token);
        let _ = PowerManager::RemoveEnergySaverStatusChanged(self.saver_token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_needs_transparency_effects() {
        assert!(allowed(true, EnergySaverStatus::Off));
        assert!(!allowed(false, EnergySaverStatus::Off));
    }

    #[test]
    fn energy_saver_turns_glass_off() {
        assert!(!allowed(true, EnergySaverStatus::On));
    }

    #[test]
    fn machines_without_energy_saver_keep_glass() {
        assert!(allowed(true, EnergySaverStatus::Disabled));
    }

    #[test]
    fn time_patterns_tell_12_from_24_hours() {
        assert!(!uses_12_hours("H:mm"));
        assert!(!uses_12_hours("HH:mm"));
        assert!(uses_12_hours("h:mm tt"));
        assert!(uses_12_hours("tt hh:mm"));
    }

    #[test]
    fn quoted_text_in_time_patterns_is_literal() {
        assert!(!uses_12_hours("HH 'h' mm"));
        assert!(uses_12_hours("h 'h' mm tt"));
    }

    #[test]
    fn sort_orders_are_not_part_of_the_locale() {
        assert_eq!(language_tag("es-ES_tradnl"), "es-ES");
        assert_eq!(language_tag("en-US"), "en-US");
        assert_eq!(language_tag(""), "");
    }

    #[test]
    fn buffer_text_stops_before_the_final_null() {
        let buffer: Vec<u16> = "es-ES\0".encode_utf16().chain([0; 4]).collect();

        assert_eq!(text(&buffer, 6), "es-ES");
        assert_eq!(text(&buffer, 0), "");
    }
}
