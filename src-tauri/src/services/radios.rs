//! The Wi-Fi and Bluetooth radios that the control center turns on and off. Windows reports
//! every change, also a USB adapter plugged in or out, so nothing polls.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationUpdate, DeviceWatcher};
use windows::Devices::Radios::{
    Radio, RadioAccessStatus, RadioKind as WindowsKind, RadioState as WindowsState,
};
use windows::Foundation::TypedEventHandler;
use windows::core::{IInspectable, Result};

use super::com::{Com, finish};

/// Turning Bluetooth on can take a second or two while the adapter starts.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Right after signing in, the radio stack may not answer yet.
const ATTEMPTS: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum RadioKind {
    Wifi,
    Bluetooth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum RadioPower {
    On,
    Off,
    /// Off by a hardware switch or the adapter's driver: Pane cannot turn it on.
    Disabled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Radios {
    /// `None` on a machine without that radio.
    pub wifi: Option<RadioPower>,
    pub bluetooth: Option<RadioPower>,
}

enum Message {
    /// A radio came or went: its objects must be read again.
    Devices,
    /// A radio was turned on or off.
    Power,
    Switch(RadioKind, bool),
}

/// Follows the radios for the rest of the app's life.
pub struct RadiosWatch {
    current: Arc<Mutex<Radios>>,
    sender: Sender<Message>,
}

impl RadiosWatch {
    /// `on_change` runs on the watch's own thread.
    pub fn start(on_change: impl Fn(Radios) + Send + 'static) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let current = Arc::new(Mutex::new(Radios::default()));
        let watch = Watch {
            current: Arc::clone(&current),
            on_change: Box::new(on_change),
        };
        let messages = sender.clone();
        thread::Builder::new()
            .name("radios".into())
            .spawn(move || {
                if let Err(error) = watch.run(&messages, &receiver) {
                    eprintln!("the radios cannot be followed: {error}");
                }
            })?;
        Ok(Self { current, sender })
    }

    pub fn current(&self) -> Radios {
        *self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Turns a radio on or off. The change comes back as a report, once Windows has made it.
    pub fn switch(&self, kind: RadioKind, on: bool) {
        let _ = self.sender.send(Message::Switch(kind, on));
    }
}

struct Watch {
    current: Arc<Mutex<Radios>>,
    on_change: Box<dyn Fn(Radios) + Send>,
}

impl Watch {
    fn run(self, sender: &Sender<Message>, receiver: &Receiver<Message>) -> Result<()> {
        let _com = Com::init()?;
        // Without access the radios cannot be switched, so the control center shows none.
        match finish(Radio::RequestAccessAsync()?, TIMEOUT)? {
            RadioAccessStatus::Allowed => {}
            status => {
                eprintln!("Windows does not let Pane switch the radios: {status:?}");
                return Ok(());
            }
        }
        let (_devices, mut followed) = Self::follow(sender)?;
        self.publish(followed.read());

        while let Ok(message) = receiver.recv() {
            match message {
                Message::Devices => match FollowedRadios::new(sender) {
                    Ok(radios) => followed = radios,
                    Err(error) => eprintln!("the radios could not be read again: {error}"),
                },
                Message::Power => {}
                Message::Switch(kind, on) => followed.switch(kind, on),
            }
            self.publish(followed.read());
        }
        Ok(())
    }

    fn follow(sender: &Sender<Message>) -> Result<(DeviceWatch, FollowedRadios)> {
        let mut attempt = 1;
        loop {
            // The adapters first, so that none comes between them and the first read.
            let followed = DeviceWatch::start(sender.clone())
                .and_then(|devices| Ok((devices, FollowedRadios::new(sender)?)));
            match followed {
                Err(error) if attempt < ATTEMPTS => {
                    eprintln!("the radios could not be read, trying again: {error}");
                    attempt += 1;
                    thread::sleep(Duration::from_secs(1));
                }
                followed => return followed,
            }
        }
    }

    fn publish(&self, radios: Radios) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if *current == radios {
            return;
        }
        *current = radios;
        drop(current);
        (self.on_change)(radios);
    }
}

/// The radios Windows has now, each reporting when it is turned on or off.
struct FollowedRadios(Vec<(Radio, i64)>);

impl FollowedRadios {
    fn new(sender: &Sender<Message>) -> Result<Self> {
        let found = finish(Radio::GetRadiosAsync()?, TIMEOUT)?;
        let mut followed = Self(Vec::new());
        for radio in &found {
            let sender = sender.clone();
            let token = radio.StateChanged(&TypedEventHandler::<Radio, IInspectable>::new(
                move |_, _| {
                    let _ = sender.send(Message::Power);
                    Ok(())
                },
            ))?;
            followed.0.push((radio, token));
        }
        Ok(followed)
    }

    fn read(&self) -> Radios {
        radios(
            self.0
                .iter()
                .filter_map(|(radio, _)| match (radio.Kind(), radio.State()) {
                    (Ok(kind), Ok(state)) => Some((kind, state)),
                    (Err(error), _) | (_, Err(error)) => {
                        eprintln!("a radio could not be read: {error}");
                        None
                    }
                }),
        )
    }

    fn switch(&self, kind: RadioKind, on: bool) {
        let radio = self
            .0
            .iter()
            .map(|(radio, _)| radio)
            .find(|radio| radio.Kind().ok().and_then(kind_of) == Some(kind));
        let Some(radio) = radio else {
            eprintln!("there is no {kind:?} radio to switch");
            return;
        };
        let state = if on {
            WindowsState::On
        } else {
            WindowsState::Off
        };
        match radio
            .SetStateAsync(state)
            .and_then(|operation| finish(operation, TIMEOUT))
        {
            Ok(RadioAccessStatus::Allowed) => {}
            Ok(status) => eprintln!("the {kind:?} radio was not switched: {status:?}"),
            Err(error) => eprintln!("the {kind:?} radio could not be switched: {error}"),
        }
    }
}

impl Drop for FollowedRadios {
    fn drop(&mut self) {
        for (radio, token) in &self.0 {
            let _ = radio.RemoveStateChanged(*token);
        }
    }
}

/// Reports adapters that come and go. The ones there at the start are read by `FollowedRadios::new`, so
/// reports only count once Windows has listed those.
struct DeviceWatch(DeviceWatcher);

impl DeviceWatch {
    fn start(sender: Sender<Message>) -> Result<Self> {
        let watcher = DeviceInformation::CreateWatcherAqsFilter(&Radio::GetDeviceSelector()?)?;
        let listed = Arc::new(AtomicBool::new(false));
        let listed_now = Arc::clone(&listed);
        let report = move || {
            if listed.load(Ordering::SeqCst) {
                let _ = sender.send(Message::Devices);
            }
            Ok(())
        };
        let added = report.clone();
        watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(
            move |_, _| added(),
        ))?;
        // Windows only reports adapters added after the first listing to a watcher that also
        // takes updates.
        watcher.Updated(
            &TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(|_, _| Ok(())),
        )?;
        let removed = report.clone();
        watcher.Removed(
            &TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, _| {
                removed()
            }),
        )?;
        watcher.EnumerationCompleted(&TypedEventHandler::<DeviceWatcher, IInspectable>::new(
            move |_, _| {
                listed_now.store(true, Ordering::SeqCst);
                report()
            },
        ))?;
        watcher.Start()?;
        Ok(Self(watcher))
    }
}

impl Drop for DeviceWatch {
    fn drop(&mut self) {
        let _ = self.0.Stop();
    }
}

/// The first radio of each kind, as Windows lists them. Radios of other kinds (mobile data, FM)
/// and in a state Windows does not know are left out.
fn radios(found: impl IntoIterator<Item = (WindowsKind, WindowsState)>) -> Radios {
    let mut radios = Radios::default();
    for (kind, state) in found {
        let (Some(kind), Some(power)) = (kind_of(kind), power_of(state)) else {
            continue;
        };
        let slot = match kind {
            RadioKind::Wifi => &mut radios.wifi,
            RadioKind::Bluetooth => &mut radios.bluetooth,
        };
        slot.get_or_insert(power);
    }
    radios
}

fn kind_of(kind: WindowsKind) -> Option<RadioKind> {
    match kind {
        WindowsKind::WiFi => Some(RadioKind::Wifi),
        WindowsKind::Bluetooth => Some(RadioKind::Bluetooth),
        _ => None,
    }
}

fn power_of(state: WindowsState) -> Option<RadioPower> {
    match state {
        WindowsState::On => Some(RadioPower::On),
        WindowsState::Off => Some(RadioPower::Off),
        WindowsState::Disabled => Some(RadioPower::Disabled),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_radios() {
        assert_eq!(radios([]), Radios::default());
    }

    #[test]
    fn bluetooth_only() {
        assert_eq!(
            radios([(WindowsKind::Bluetooth, WindowsState::On)]),
            Radios {
                wifi: None,
                bluetooth: Some(RadioPower::On),
            }
        );
    }

    #[test]
    fn both_radios_with_their_power() {
        assert_eq!(
            radios([
                (WindowsKind::WiFi, WindowsState::Off),
                (WindowsKind::Bluetooth, WindowsState::Disabled),
            ]),
            Radios {
                wifi: Some(RadioPower::Off),
                bluetooth: Some(RadioPower::Disabled),
            }
        );
    }

    #[test]
    fn the_first_radio_of_a_kind_counts() {
        assert_eq!(
            radios([
                (WindowsKind::WiFi, WindowsState::On),
                (WindowsKind::WiFi, WindowsState::Off),
            ])
            .wifi,
            Some(RadioPower::On)
        );
    }

    #[test]
    fn other_kinds_and_unknown_states_are_left_out() {
        assert_eq!(
            radios([
                (WindowsKind::MobileBroadband, WindowsState::On),
                (WindowsKind::FM, WindowsState::On),
                (WindowsKind::Bluetooth, WindowsState::Unknown),
                (WindowsKind::Bluetooth, WindowsState::Off),
            ]),
            Radios {
                wifi: None,
                bluetooth: Some(RadioPower::Off),
            }
        );
    }
}
