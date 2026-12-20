//! The volume of the default output device, which the volume keys, the Windows volume flyout and
//! apps change too, and the output devices to choose from. Core Audio calls back on every change,
//! so nothing polls.

use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use ts_rs::TS;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{ERROR_NOT_FOUND, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole, IMMDevice,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
    eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::core::{GUID, HRESULT, PCWSTR, Result, implement};

use super::audio_policy;
use super::com::{CoString, Com, string_property};

/// Marks the changes Pane makes, so that their notifications are not read twice: the watch reads
/// the volume right after making a change.
const PANE_CHANGE: GUID = GUID::from_u128(0xb1d94528_929c_42d3_b675_a60d2a4f07fe);
/// A device that has just become the default can refuse to be followed for a moment.
const RETRY_AFTER: Duration = Duration::from_secs(1);
const RETRIES: u32 = 5;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Volume {
    /// Percent, from 0 to 100.
    pub level: u8,
    pub muted: bool,
    /// The name Windows gives the device, such as "Speakers (Realtek(R) Audio)". Null when it
    /// has none.
    pub device: Option<String>,
    /// Every output device that can be chosen, sorted by name. The current one is `device`.
    pub outputs: Vec<AudioOutput>,
}

/// An output device that is on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AudioOutput {
    /// Windows' id for the device, to choose it with.
    pub id: String,
    pub name: String,
    /// Whether it is the default output, the one whose volume this is.
    pub current: bool,
}

/// Follows the default output device for the rest of the app's life.
pub struct AudioWatch {
    sender: Sender<Message>,
    current: Arc<Mutex<Option<Volume>>>,
}

impl AudioWatch {
    /// `on_change` runs on the watch's own thread, with `None` while there is no output device.
    pub fn start(on_change: impl Fn(Option<Volume>) + Send + 'static) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let current = Arc::new(Mutex::new(None));
        let watch = Watch {
            sender: sender.clone(),
            receiver,
            current: Arc::clone(&current),
            on_change: Box::new(on_change),
        };
        thread::Builder::new().name("audio".into()).spawn(move || {
            if let Err(error) = watch.run() {
                eprintln!("the volume cannot be followed: {error}");
            }
        })?;
        Ok(Self { sender, current })
    }

    pub fn current(&self) -> Option<Volume> {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Sets the volume to `level` percent. The new volume arrives through `on_change`.
    pub fn set_level(&self, level: u8) {
        let _ = self.sender.send(Message::SetLevel(level));
    }

    pub fn set_muted(&self, muted: bool) {
        let _ = self.sender.send(Message::SetMuted(muted));
    }

    /// Makes the output device with this id the default. The change arrives through `on_change`.
    pub fn set_output(&self, id: String) {
        let _ = self.sender.send(Message::SetOutput(id));
    }
}

enum Message {
    /// Something other than Pane changed the volume or the mute of the followed device.
    VolumeChanged,
    /// Windows picked another default output device, or none.
    DefaultChanged,
    /// The device with this id got another name.
    Renamed(String),
    /// An output device came, went, or was turned on or off.
    DevicesChanged,
    SetLevel(u8),
    SetMuted(bool),
    SetOutput(String),
}

/// What a burst of messages asks for. Only the last level and mute the page set count: while
/// the user drags the slider, the ones before are already out of date.
#[derive(Debug, Default, PartialEq)]
struct Burst {
    device_changed: bool,
    outputs_changed: bool,
    level: Option<u8>,
    muted: Option<bool>,
    output: Option<String>,
}

impl Burst {
    /// Everything read again, as at the start.
    fn everything() -> Self {
        Self {
            device_changed: true,
            outputs_changed: true,
            ..Self::default()
        }
    }

    fn add(&mut self, message: Message, followed_id: Option<&str>) {
        match message {
            Message::VolumeChanged => {}
            Message::DefaultChanged => self.device_changed = true,
            Message::Renamed(id) => {
                self.device_changed |= followed_id == Some(id.as_str());
                self.outputs_changed = true;
            }
            Message::DevicesChanged => self.outputs_changed = true,
            Message::SetLevel(level) => self.level = Some(level),
            Message::SetMuted(muted) => self.muted = Some(muted),
            // Followed again at once, so that a level in the same burst goes to the new device.
            Message::SetOutput(id) => {
                self.output = Some(id);
                self.device_changed = true;
            }
        }
    }
}

struct Watch {
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    current: Arc<Mutex<Option<Volume>>>,
    on_change: Box<dyn Fn(Option<Volume>) + Send>,
}

impl Watch {
    fn run(self) -> Result<()> {
        let _com = Com::init()?;
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
        let client: IMMNotificationClient = DeviceClient {
            sender: self.sender.clone(),
        }
        .into();
        unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }?;

        let mut followed: Option<Followed> = None;
        let mut listed = Vec::new();
        let mut failures = 0;
        let mut burst = Burst::everything();
        loop {
            if let Some(id) = &burst.output {
                choose(&listed, id);
            }
            if burst.outputs_changed {
                match active_outputs(&enumerator) {
                    Ok(found) => listed = found,
                    Err(error) => eprintln!("the output devices could not be listed: {error}"),
                }
            }
            if burst.device_changed {
                // The old device's callback goes first, so it cannot report into the new state.
                drop(followed.take());
                match Followed::default_output(&enumerator, &self.sender) {
                    Ok(device) => {
                        followed = device;
                        failures = 0;
                    }
                    Err(error) => {
                        eprintln!("the output device cannot be followed: {error}");
                        failures += 1;
                    }
                }
            }
            if let Some(followed) = &followed {
                followed.apply(burst.level, burst.muted);
            }
            match &followed {
                None => self.publish(None),
                Some(followed) => match followed.read(&listed) {
                    Ok(volume) => self.publish(Some(volume)),
                    // A device that is going away fails until Windows names the next default, which
                    // it then reports, so the last volume stays until then.
                    Err(error) => eprintln!("the volume could not be read: {error}"),
                },
            }

            let retry = (failures > 0 && failures <= RETRIES).then_some(RETRY_AFTER);
            let followed_id = followed.as_ref().map(|followed| followed.id.as_str());
            let Some(next) = self.wait(followed_id, retry) else {
                return Ok(());
            };
            burst = next;
        }
    }

    /// Blocks until something changes, then takes every message already queued, so that a burst
    /// is acted on once. After `retry` with no message, asks to follow the device again. `None`
    /// once the channel is closed.
    fn wait(&self, followed_id: Option<&str>, retry: Option<Duration>) -> Option<Burst> {
        let first = match retry {
            None => self.receiver.recv().ok()?,
            Some(retry) => match self.receiver.recv_timeout(retry) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => return Some(Burst::everything()),
                Err(RecvTimeoutError::Disconnected) => return None,
            },
        };
        let mut burst = Burst::default();
        burst.add(first, followed_id);
        loop {
            match self.receiver.try_recv() {
                Ok(message) => burst.add(message, followed_id),
                Err(TryRecvError::Empty) => return Some(burst),
                Err(TryRecvError::Disconnected) => return None,
            }
        }
    }

    fn publish(&self, volume: Option<Volume>) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if *current == volume {
            return;
        }
        current.clone_from(&volume);
        drop(current);
        (self.on_change)(volume);
    }
}

/// The default output device with our callback on it, which is removed when it is dropped.
struct Followed {
    id: String,
    name: Option<String>,
    endpoint: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}

impl Followed {
    /// `None` when there is no output device.
    fn default_output(
        enumerator: &IMMDeviceEnumerator,
        sender: &Sender<Message>,
    ) -> Result<Option<Self>> {
        let device = match unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) } {
            Ok(device) => device,
            Err(error) if error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let id = CoString(unsafe { device.GetId() }?).text();
        let endpoint: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None) }?;
        let callback: IAudioEndpointVolumeCallback = VolumeCallback {
            sender: sender.clone(),
        }
        .into();
        // Before the first read, so that no change falls between the two.
        unsafe { endpoint.RegisterControlChangeNotify(&callback) }?;
        Ok(Some(Self {
            id,
            name: device_name(&device),
            endpoint,
            callback,
        }))
    }

    fn read(&self, listed: &[AudioOutput]) -> Result<Volume> {
        let level = unsafe { self.endpoint.GetMasterVolumeLevelScalar() }?;
        let muted = unsafe { self.endpoint.GetMute() }?;
        Ok(Volume {
            level: percent(level),
            muted: muted.as_bool(),
            device: self.name.clone(),
            outputs: outputs(listed, &self.id),
        })
    }

    /// Makes the changes the page asked for. A level above zero also turns mute off, as the
    /// volume keys and the Windows slider do.
    fn apply(&self, level: Option<u8>, muted: Option<bool>) {
        let apply = || -> Result<()> {
            if let Some(level) = level {
                unsafe {
                    self.endpoint
                        .SetMasterVolumeLevelScalar(scalar(level), &PANE_CHANGE)?;
                    if level > 0 && muted.is_none() && self.endpoint.GetMute()?.as_bool() {
                        self.endpoint.SetMute(false, &PANE_CHANGE)?;
                    }
                }
            }
            if let Some(muted) = muted {
                unsafe { self.endpoint.SetMute(muted, &PANE_CHANGE) }?;
            }
            Ok(())
        };
        if let Err(error) = apply() {
            eprintln!("the volume could not be changed: {error}");
        }
    }
}

impl Drop for Followed {
    fn drop(&mut self) {
        let _ = unsafe { self.endpoint.UnregisterControlChangeNotify(&self.callback) };
    }
}

/// The output devices that are on, sorted by name. One without a name yet is left out: Windows
/// reports the name when it comes, and the list is read again.
fn active_outputs(enumerator: &IMMDeviceEnumerator) -> Result<Vec<AudioOutput>> {
    let devices = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }?;
    let mut found = Vec::new();
    for index in 0..unsafe { devices.GetCount() }? {
        let device = unsafe { devices.Item(index) }?;
        let id = CoString(unsafe { device.GetId() }?).text();
        if let Some(name) = device_name(&device) {
            found.push(AudioOutput {
                id,
                name,
                current: false,
            });
        }
    }
    found.sort_by_key(|output| output.name.to_lowercase());
    Ok(found)
}

/// The listed outputs with the one whose id is `current` marked.
fn outputs(listed: &[AudioOutput], current: &str) -> Vec<AudioOutput> {
    listed
        .iter()
        .map(|output| AudioOutput {
            current: output.id == current,
            ..output.clone()
        })
        .collect()
}

/// Makes `id` the default output, if it is one of the listed outputs. Windows then reports the
/// new default.
fn choose(listed: &[AudioOutput], id: &str) {
    if !listed.iter().any(|output| output.id == id) {
        eprintln!("{id} is not an output device that can be chosen");
        return;
    }
    if let Err(error) = audio_policy::make_default(id) {
        eprintln!("the output device could not be changed: {error}");
    }
}

fn device_name(device: &IMMDevice) -> Option<String> {
    let store = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    string_property(&store, &PKEY_Device_FriendlyName)
}

// Core Audio calls these on its own threads, and they must not call back into it: they only
// tell the watch's thread, which reads the new state itself.

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCallback {
    sender: Sender<Message>,
}

impl IAudioEndpointVolumeCallback_Impl for VolumeCallback_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let by_pane =
            unsafe { data.as_ref() }.is_some_and(|data| data.guidEventContext == PANE_CHANGE);
        if !by_pane {
            let _ = self.sender.send(Message::VolumeChanged);
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceClient {
    sender: Sender<Message>,
}

impl IMMNotificationClient_Impl for DeviceClient_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _id: &PCWSTR) -> Result<()> {
        // Windows reports each role apart; the console role is the one the volume keys follow.
        if flow == eRender && role == eConsole {
            let _ = self.sender.send(Message::DefaultChanged);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, id: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        if *key == PKEY_Device_FriendlyName
            && let Ok(id) = unsafe { id.to_string() }
        {
            let _ = self.sender.send(Message::Renamed(id));
        }
        Ok(())
    }

    fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> Result<()> {
        let _ = self.sender.send(Message::DevicesChanged);
        Ok(())
    }

    fn OnDeviceAdded(&self, _id: &PCWSTR) -> Result<()> {
        let _ = self.sender.send(Message::DevicesChanged);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> Result<()> {
        let _ = self.sender.send(Message::DevicesChanged);
        Ok(())
    }
}

/// Windows keeps the volume as a fraction; the page shows whole percents, as Windows does.
fn percent(scalar: f32) -> u8 {
    (scalar.clamp(0.0, 1.0) * 100.0).round() as u8
}

fn scalar(percent: u8) -> f32 {
    f32::from(percent.min(100)) / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn burst(messages: impl IntoIterator<Item = Message>, followed_id: Option<&str>) -> Burst {
        let mut burst = Burst::default();
        for message in messages {
            burst.add(message, followed_id);
        }
        burst
    }

    #[test]
    fn the_volume_is_rounded_to_whole_percents() {
        assert_eq!(percent(0.0), 0);
        assert_eq!(percent(0.344), 34);
        assert_eq!(percent(0.346), 35);
        assert_eq!(percent(1.0), 100);
    }

    #[test]
    fn levels_out_of_range_are_kept_in_it() {
        assert_eq!(percent(-0.1), 0);
        assert_eq!(percent(1.5), 100);
        assert_eq!(scalar(150), 1.0);
    }

    #[test]
    fn every_percent_comes_back_the_same() {
        for level in 0..=100 {
            assert_eq!(percent(scalar(level)), level);
        }
    }

    #[test]
    fn only_the_last_level_and_mute_of_a_burst_count() {
        let messages = [
            Message::SetLevel(40),
            Message::SetMuted(true),
            Message::SetLevel(42),
            Message::SetMuted(false),
        ];

        let burst = burst(messages, None);

        assert_eq!(burst.level, Some(42));
        assert_eq!(burst.muted, Some(false));
        assert!(!burst.device_changed);
    }

    #[test]
    fn a_new_default_device_is_followed_again() {
        let messages = [Message::VolumeChanged, Message::DefaultChanged];

        assert!(burst(messages, Some("speakers")).device_changed);
    }

    #[test]
    fn only_renaming_the_followed_device_follows_it_again() {
        let renamed = |id: &str| burst([Message::Renamed(id.into())], Some("speakers"));

        assert!(renamed("speakers").device_changed);
        assert!(!renamed("microphone").device_changed);
    }

    #[test]
    fn a_change_from_elsewhere_asks_for_nothing() {
        assert_eq!(burst([Message::VolumeChanged], None), Burst::default());
    }

    #[test]
    fn devices_that_come_go_or_get_another_name_are_listed_again() {
        assert!(burst([Message::DevicesChanged], Some("speakers")).outputs_changed);
        assert!(burst([Message::Renamed("headphones".into())], Some("speakers")).outputs_changed);
        assert!(!burst([Message::VolumeChanged], Some("speakers")).outputs_changed);
    }

    #[test]
    fn the_last_output_asked_for_is_the_one_chosen() {
        let messages = [
            Message::SetOutput("headphones".into()),
            Message::SetOutput("speakers".into()),
        ];

        let burst = burst(messages, None);

        assert_eq!(burst.output.as_deref(), Some("speakers"));
        assert!(burst.device_changed);
    }

    fn listed(id: &str, name: &str) -> AudioOutput {
        AudioOutput {
            id: id.into(),
            name: name.into(),
            current: false,
        }
    }

    #[test]
    fn only_the_followed_output_is_marked_current() {
        let listed = [
            listed("{1}", "Headphones (WH-1000XM4)"),
            listed("{2}", "Speakers (Realtek(R) Audio)"),
        ];

        let outputs = outputs(&listed, "{2}");

        let current: Vec<_> = outputs.iter().map(|output| output.current).collect();
        assert_eq!(current, [false, true]);
    }

    #[test]
    fn none_is_current_when_the_followed_one_is_not_listed() {
        let listed = [listed("{1}", "Speakers")];

        assert!(!outputs(&listed, "{9}")[0].current);
    }
}
