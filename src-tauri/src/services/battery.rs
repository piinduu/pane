//! The battery the menu bar shows: its charge and whether it is charging. Windows reports every
//! change, so nothing polls.

use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use ts_rs::TS;
use windows::Foundation::EventHandler;
use windows::System::Power::{BatteryStatus, PowerManager, PowerSupplyStatus};
use windows::core::{IInspectable, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Battery {
    /// Percent, from 0 to 100.
    pub percent: u8,
    pub charging: bool,
    /// On mains power, also while it is full or the charger is too weak to charge it.
    pub plugged: bool,
}

/// Follows the battery while it lives.
pub struct BatteryWatch {
    current: Arc<Mutex<Option<Battery>>>,
    _handlers: Handlers,
}

impl BatteryWatch {
    /// `on_change` runs on a Windows thread pool thread, with `None` if there is no battery.
    pub fn start(on_change: impl Fn(Option<Battery>) + Send + Sync + 'static) -> Result<Self> {
        let current = Arc::new(Mutex::new(None));
        let on_change = Arc::new(on_change);
        let report = {
            let current = Arc::clone(&current);
            move || {
                // The lock is held from the read to the call, so that two reports that come
                // together cannot send an older battery after a newer one.
                let mut current = current.lock().unwrap_or_else(PoisonError::into_inner);
                match read() {
                    Ok(battery) => {
                        if replace_if_changed(&mut current, battery) {
                            on_change(battery);
                        }
                    }
                    // The last battery stays until a read works.
                    Err(error) => eprintln!("the battery could not be read: {error}"),
                }
                Ok(())
            }
        };

        let mut handlers = Handlers::default();
        let handler = || {
            EventHandler::<IInspectable>::new({
                let report = report.clone();
                move |_, _| report()
            })
        };
        // Before the first read, so that no change falls between the two.
        handlers.status = Some(PowerManager::BatteryStatusChanged(&handler())?);
        handlers.supply = Some(PowerManager::PowerSupplyStatusChanged(&handler())?);
        handlers.percent = Some(PowerManager::RemainingChargePercentChanged(&handler())?);
        report()?;

        Ok(Self {
            current,
            _handlers: handlers,
        })
    }

    pub fn current(&self) -> Option<Battery> {
        *self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Removed on drop, also when `start` fails halfway.
#[derive(Default)]
struct Handlers {
    status: Option<i64>,
    supply: Option<i64>,
    percent: Option<i64>,
}

impl Drop for Handlers {
    fn drop(&mut self) {
        if let Some(token) = self.status {
            let _ = PowerManager::RemoveBatteryStatusChanged(token);
        }
        if let Some(token) = self.supply {
            let _ = PowerManager::RemovePowerSupplyStatusChanged(token);
        }
        if let Some(token) = self.percent {
            let _ = PowerManager::RemoveRemainingChargePercentChanged(token);
        }
    }
}

/// `true` if `read` differs from `current`, which then holds it.
fn replace_if_changed(current: &mut Option<Battery>, read: Option<Battery>) -> bool {
    if *current == read {
        return false;
    }
    *current = read;
    true
}

fn read() -> Result<Option<Battery>> {
    Ok(battery(
        PowerManager::BatteryStatus()?,
        PowerManager::PowerSupplyStatus()?,
        PowerManager::RemainingChargePercent()?,
    ))
}

fn battery(status: BatteryStatus, supply: PowerSupplyStatus, percent: i32) -> Option<Battery> {
    if status == BatteryStatus::NotPresent {
        return None;
    }
    Some(Battery {
        percent: percent.clamp(0, 100) as u8,
        charging: status == BatteryStatus::Charging,
        plugged: supply != PowerSupplyStatus::NotPresent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machines_without_a_battery_have_none() {
        assert_eq!(
            battery(BatteryStatus::NotPresent, PowerSupplyStatus::Adequate, 100),
            None
        );
    }

    #[test]
    fn a_battery_on_its_own_is_discharging() {
        assert_eq!(
            battery(
                BatteryStatus::Discharging,
                PowerSupplyStatus::NotPresent,
                57
            ),
            Some(Battery {
                percent: 57,
                charging: false,
                plugged: false,
            })
        );
    }

    #[test]
    fn a_plugged_battery_charges() {
        assert_eq!(
            battery(BatteryStatus::Charging, PowerSupplyStatus::Adequate, 80),
            Some(Battery {
                percent: 80,
                charging: true,
                plugged: true,
            })
        );
    }

    #[test]
    fn a_full_battery_stays_plugged_without_charging() {
        assert_eq!(
            battery(BatteryStatus::Idle, PowerSupplyStatus::Adequate, 100),
            Some(Battery {
                percent: 100,
                charging: false,
                plugged: true,
            })
        );
    }

    #[test]
    fn a_weak_charger_still_counts_as_plugged() {
        let weak = battery(
            BatteryStatus::Discharging,
            PowerSupplyStatus::Inadequate,
            40,
        );
        assert!(weak.is_some_and(|battery| battery.plugged && !battery.charging));
    }

    #[test]
    fn only_a_different_battery_is_reported() {
        let mut current = None;
        let half = battery(
            BatteryStatus::Discharging,
            PowerSupplyStatus::NotPresent,
            50,
        );

        assert!(replace_if_changed(&mut current, half));
        assert!(!replace_if_changed(&mut current, half));
        assert_eq!(current, half);
        assert!(replace_if_changed(&mut current, None));
        assert!(!replace_if_changed(&mut current, None));
    }

    #[test]
    fn charge_stays_within_percent() {
        let low = battery(
            BatteryStatus::Discharging,
            PowerSupplyStatus::NotPresent,
            -1,
        );
        let high = battery(BatteryStatus::Charging, PowerSupplyStatus::Adequate, 130);
        assert_eq!(low.map(|battery| battery.percent), Some(0));
        assert_eq!(high.map(|battery| battery.percent), Some(100));
    }
}
