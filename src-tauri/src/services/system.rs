//! Windows settings that decide whether Pane may draw glass.

use std::sync::Arc;

use windows::Foundation::{EventHandler, TypedEventHandler};
use windows::System::Power::{EnergySaverStatus, PowerManager};
use windows::UI::ViewManagement::UISettings;
use windows::core::{IInspectable, Result};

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
}
