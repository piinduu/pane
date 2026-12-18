//! The connection the menu bar shows: what kind it is, how far it reaches, its name and, on
//! Wi-Fi, its signal. Windows reports every change, so nothing polls.

use std::cmp::Ordering;
use std::ffi::c_void;
use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use ts_rs::TS;
use windows::Networking::Connectivity::{
    ConnectionProfile, NetworkConnectivityLevel, NetworkInformation,
    NetworkStatusChangedEventHandler,
};
use windows::Win32::Foundation::{HANDLE, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    ConvertInterfaceGuidToLuid, GetIfEntry2, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211,
    MIB_IF_ROW2,
};
use windows::Win32::NetworkManagement::WiFi::{
    L2_NOTIFICATION_DATA, WLAN_API_VERSION, WLAN_NOTIFICATION_SOURCE_MSM, WlanCloseHandle,
    WlanOpenHandle, WlanRegisterNotification, wlan_notification_msm_signal_quality_change,
};
use windows::core::{GUID, HSTRING, Result};

use super::com::Com;

/// Windows reports a connection coming up or going down several times in a row. The read
/// waits this long after the first report, however many follow.
const SETTLE: Duration = Duration::from_millis(300);
/// The network service can still be starting when Pane does, at sign-in.
const RETRY_AFTER: Duration = Duration::from_secs(1);
const RETRIES: u32 = 5;
/// What Windows calls full signal.
const MAX_BARS: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum NetworkKind {
    Wifi,
    Ethernet,
    Cellular,
    /// A VPN, a tunnel or another adapter that is not a piece of hardware.
    Other,
}

/// How far the connection reaches, as Windows tests it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Reach {
    /// Only the local network.
    Local,
    /// The internet only after signing in, as on a hotel network.
    Limited,
    Internet,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Network {
    pub kind: NetworkKind,
    pub reach: Reach,
    /// The Wi-Fi network, or what Windows calls a wired one ("Ethernet"). Null when it has none.
    pub name: Option<String>,
    /// Bars from 0 to 5, on Wi-Fi and mobile data only.
    pub signal: Option<u8>,
}

/// Follows the connection for the rest of the app's life.
pub struct NetworkWatch {
    current: Arc<Mutex<Option<Network>>>,
}

impl NetworkWatch {
    /// `on_change` runs on the watch's own thread, with `None` while nothing is connected.
    pub fn start(on_change: impl Fn(Option<Network>) + Send + 'static) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let current = Arc::new(Mutex::new(None));
        let watch = Watch {
            receiver,
            current: Arc::clone(&current),
            on_change: Box::new(on_change),
        };
        thread::Builder::new()
            .name("network".into())
            .spawn(move || {
                if let Err(error) = watch.run(sender) {
                    eprintln!("the network cannot be followed: {error}");
                }
            })?;
        Ok(Self { current })
    }

    pub fn current(&self) -> Option<Network> {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

struct Watch {
    receiver: Receiver<()>,
    current: Arc<Mutex<Option<Network>>>,
    on_change: Box<dyn Fn(Option<Network>) + Send>,
}

impl Watch {
    fn run(self, sender: Sender<()>) -> Result<()> {
        let _com = Com::init()?;
        // The watch starts once, so this is the only sender the WLAN callback ever gets.
        let _ = WLAN_SENDER.set(sender.clone());
        // Before the first read, so that no change falls between the two.
        let token = NetworkInformation::NetworkStatusChanged(
            &NetworkStatusChangedEventHandler::new(move |_| {
                let _ = sender.send(());
                Ok(())
            }),
        )?;
        let _unregister = Unregister(token);

        // The status event does not fire when the signal changes. The WLAN service, which only
        // runs on machines with Wi-Fi, can start later (a USB adapter), so it is tried again on
        // every change until it opens.
        let mut wlan = None;
        let mut failures = 0;
        loop {
            if wlan.is_none() {
                wlan = Wlan::open();
            }
            match read() {
                Ok(network) => {
                    failures = 0;
                    self.publish(network);
                }
                // The last connection stays until a read works.
                Err(error) => {
                    eprintln!("the network could not be read: {error}");
                    failures += 1;
                }
            }
            let retry = (failures > 0 && failures <= RETRIES).then_some(RETRY_AFTER);
            if !settle(&self.receiver, retry, SETTLE) {
                return Ok(());
            }
        }
    }

    fn publish(&self, network: Option<Network>) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if *current == network {
            return;
        }
        current.clone_from(&network);
        drop(current);
        (self.on_change)(network);
    }
}

/// Blocks until something changes (or `retry` passes), then lets `settle` pass from the first
/// change, taking every change that comes meanwhile so that a burst is read once. `false` if
/// every sender is gone, which the watch never lets happen.
fn settle(receiver: &Receiver<()>, retry: Option<Duration>, settle: Duration) -> bool {
    let first = match retry {
        None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
        Some(retry) => receiver.recv_timeout(retry),
    };
    match first {
        Ok(()) => {}
        Err(RecvTimeoutError::Timeout) => return true,
        Err(RecvTimeoutError::Disconnected) => return false,
    }
    let deadline = Instant::now() + settle;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(left) {
            Ok(()) => {}
            Err(RecvTimeoutError::Timeout) => return true,
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

struct Unregister(i64);

impl Drop for Unregister {
    fn drop(&mut self) {
        let _ = NetworkInformation::RemoveNetworkStatusChanged(self.0);
    }
}

/// The connection that reaches furthest, a piece of hardware before a VPN that reaches as far,
/// and the one Windows sends internet traffic through on a tie.
fn read() -> Result<Option<Network>> {
    // Null when no connection reaches the internet.
    let internet = NetworkInformation::GetInternetConnectionProfile().ok();
    let profiles = NetworkInformation::GetConnectionProfiles()?;
    // A profile can go away while it is read; the others still count.
    let mut connections: Vec<Network> = internet
        .into_iter()
        .chain(&profiles)
        .filter_map(|profile| network(&profile).ok().flatten())
        .collect();
    Ok(best(&connections).map(|index| connections.swap_remove(index)))
}

/// `None` for a profile that reaches nothing, such as an adapter with no cable, and for one of
/// a virtual adapter that only reaches its own local network (Hyper-V, WSL, Wi-Fi Direct).
fn network(profile: &ConnectionProfile) -> Result<Option<Network>> {
    let Some(reach) = reach(profile.GetNetworkConnectivityLevel()?) else {
        return Ok(None);
    };
    let adapter = profile.NetworkAdapter().ok();
    let iana = adapter
        .as_ref()
        .and_then(|adapter| adapter.IanaInterfaceType().ok());
    // When Windows cannot say, the adapter is taken as hardware rather than hidden.
    let hardware = adapter
        .as_ref()
        .and_then(|adapter| adapter.NetworkAdapterId().ok())
        .and_then(|id| is_hardware(&id))
        .unwrap_or(true);
    let kind = kind(
        hardware,
        profile.IsWlanConnectionProfile()?,
        profile.IsWwanConnectionProfile()?,
        iana,
    );
    if kind == NetworkKind::Other && reach == Reach::Local {
        return Ok(None);
    }
    let bars = matches!(kind, NetworkKind::Wifi | NetworkKind::Cellular)
        .then(|| profile.GetSignalBars().and_then(|bars| bars.Value()).ok())
        .flatten();
    Ok(Some(Network {
        kind,
        reach,
        name: name(profile, kind),
        signal: bars.map(|bars| bars.min(MAX_BARS)),
    }))
}

/// Whether the interface is a piece of hardware and not a VPN, a tunnel or a virtual switch.
/// `None` when Windows does not know the interface.
fn is_hardware(interface: &GUID) -> Option<bool> {
    let mut row = MIB_IF_ROW2::default();
    if unsafe { ConvertInterfaceGuidToLuid(interface, &mut row.InterfaceLuid) } != NO_ERROR {
        return None;
    }
    if unsafe { GetIfEntry2(&mut row) } != NO_ERROR {
        return None;
    }
    // `HardwareInterface` is the first bit of the flags.
    Some(row.InterfaceAndOperStatusFlags._bitfield & 1 != 0)
}

fn name(profile: &ConnectionProfile, kind: NetworkKind) -> Option<String> {
    // Since Windows 11 24H2 the SSID needs the location permission; the network name Windows
    // keeps for the profile is the SSID too, unless the user renamed it.
    let ssid = (kind == NetworkKind::Wifi)
        .then(|| {
            profile
                .WlanConnectionProfileDetails()
                .and_then(|details| details.GetConnectedSsid())
                .ok()
        })
        .flatten();
    let network_name = || {
        profile
            .GetNetworkNames()
            .ok()?
            .into_iter()
            .find(|name| !name.is_empty())
    };
    [ssid, network_name(), profile.ProfileName().ok()]
        .into_iter()
        .flatten()
        .find(|name| !name.is_empty())
        .map(|name: HSTRING| name.to_string_lossy())
}

fn kind(hardware: bool, is_wlan: bool, is_wwan: bool, iana: Option<u32>) -> NetworkKind {
    match (hardware, is_wlan, is_wwan, iana) {
        (false, ..) => NetworkKind::Other,
        (_, true, ..) | (.., Some(IF_TYPE_IEEE80211)) => NetworkKind::Wifi,
        (_, _, true, _) => NetworkKind::Cellular,
        (.., Some(IF_TYPE_ETHERNET_CSMACD)) => NetworkKind::Ethernet,
        _ => NetworkKind::Other,
    }
}

fn reach(level: NetworkConnectivityLevel) -> Option<Reach> {
    match level {
        NetworkConnectivityLevel::LocalAccess => Some(Reach::Local),
        NetworkConnectivityLevel::ConstrainedInternetAccess => Some(Reach::Limited),
        NetworkConnectivityLevel::InternetAccess => Some(Reach::Internet),
        _ => None,
    }
}

/// The index of the connection that reaches furthest, hardware before the rest, and the first
/// one on a tie.
fn best(connections: &[Network]) -> Option<usize> {
    let rank = |network: &Network| (network.reach, network.kind != NetworkKind::Other);
    let mut best: Option<usize> = None;
    for (index, network) in connections.iter().enumerate() {
        let better = best
            .is_none_or(|best| rank(network).cmp(&rank(&connections[best])) == Ordering::Greater);
        if better {
            best = Some(index);
        }
    }
    best
}

/// The WLAN service's notifications come on its own threads; they only wake the watch.
static WLAN_SENDER: OnceLock<Sender<()>> = OnceLock::new();

struct Wlan(HANDLE);

impl Wlan {
    /// `None` on machines without the WLAN service running, which is every one without Wi-Fi.
    fn open() -> Option<Self> {
        let mut version = 0;
        let mut handle = HANDLE::default();
        if unsafe { WlanOpenHandle(WLAN_API_VERSION, None, &mut version, &mut handle) } != 0 {
            return None;
        }
        let wlan = Self(handle);
        let registered = unsafe {
            WlanRegisterNotification(
                handle,
                WLAN_NOTIFICATION_SOURCE_MSM,
                true,
                Some(on_wlan),
                None,
                None,
                None,
            )
        };
        (registered == 0).then_some(wlan)
    }
}

impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.0, None) };
    }
}

unsafe extern "system" fn on_wlan(data: *mut L2_NOTIFICATION_DATA, _context: *mut c_void) {
    let Some(data) = (unsafe { data.as_ref() }) else {
        return;
    };
    let signal = u32::try_from(wlan_notification_msm_signal_quality_change.0);
    if data.NotificationSource == WLAN_NOTIFICATION_SOURCE_MSM
        && signal == Ok(data.NotificationCode)
        && let Some(sender) = WLAN_SENDER.get()
    {
        let _ = sender.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection(kind: NetworkKind, reach: Reach) -> Network {
        Network {
            kind,
            reach,
            name: None,
            signal: None,
        }
    }

    #[test]
    fn the_profile_flags_tell_wifi_and_mobile_data() {
        assert_eq!(kind(true, true, false, Some(71)), NetworkKind::Wifi);
        assert_eq!(kind(true, false, true, Some(243)), NetworkKind::Cellular);
    }

    #[test]
    fn the_adapter_type_tells_the_rest() {
        assert_eq!(kind(true, false, false, Some(6)), NetworkKind::Ethernet);
        assert_eq!(kind(true, false, false, Some(71)), NetworkKind::Wifi);
        assert_eq!(kind(true, false, false, Some(53)), NetworkKind::Other);
        assert_eq!(kind(true, false, false, None), NetworkKind::Other);
    }

    #[test]
    fn an_adapter_that_is_not_hardware_is_never_ethernet() {
        // Hyper-V's virtual switch and many VPNs report the Ethernet type.
        assert_eq!(kind(false, false, false, Some(6)), NetworkKind::Other);
    }

    #[test]
    fn a_profile_that_reaches_nothing_is_not_a_connection() {
        assert_eq!(reach(NetworkConnectivityLevel::None), None);
        assert_eq!(
            reach(NetworkConnectivityLevel::LocalAccess),
            Some(Reach::Local)
        );
        assert_eq!(
            reach(NetworkConnectivityLevel::ConstrainedInternetAccess),
            Some(Reach::Limited)
        );
        assert_eq!(
            reach(NetworkConnectivityLevel::InternetAccess),
            Some(Reach::Internet)
        );
    }

    #[test]
    fn the_connection_that_reaches_furthest_wins() {
        let connections = [
            connection(NetworkKind::Ethernet, Reach::Local),
            connection(NetworkKind::Wifi, Reach::Limited),
        ];

        assert_eq!(best(&connections), Some(1));
    }

    #[test]
    fn hardware_goes_before_a_vpn_that_reaches_as_far() {
        // Windows can send internet traffic through a VPN, which then comes first.
        let connections = [
            connection(NetworkKind::Other, Reach::Internet),
            connection(NetworkKind::Ethernet, Reach::Internet),
        ];

        assert_eq!(best(&connections), Some(1));
    }

    #[test]
    fn the_first_connection_wins_a_tie() {
        let connections = [
            connection(NetworkKind::Ethernet, Reach::Internet),
            connection(NetworkKind::Wifi, Reach::Internet),
        ];

        assert_eq!(best(&connections), Some(0));
    }

    #[test]
    fn nothing_found_is_no_connection() {
        assert_eq!(best(&[]), None);
    }

    #[test]
    fn a_burst_is_read_once() {
        let (sender, receiver) = mpsc::channel();
        for _ in 0..5 {
            sender.send(()).unwrap();
        }

        assert!(settle(&receiver, None, Duration::from_millis(20)));
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn a_steady_stream_of_changes_is_still_read() {
        let (sender, receiver) = mpsc::channel();
        let stream = thread::spawn(move || {
            for _ in 0..50 {
                if sender.send(()).is_err() {
                    return;
                }
                thread::sleep(Duration::from_millis(5));
            }
        });
        let started = Instant::now();

        assert!(settle(&receiver, None, Duration::from_millis(30)));
        assert!(started.elapsed() < Duration::from_millis(200));
        drop(receiver);
        stream.join().unwrap();
    }

    #[test]
    fn a_failed_read_is_tried_again_without_a_change() {
        let (_sender, receiver) = mpsc::channel::<()>();

        assert!(settle(&receiver, Some(Duration::from_millis(10)), SETTLE));
    }

    #[test]
    fn the_same_connection_is_sent_once() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&sent);
        let watch = Watch {
            receiver: mpsc::channel().1,
            current: Arc::default(),
            on_change: Box::new(move |network| record.lock().unwrap().push(network)),
        };
        let ethernet = connection(NetworkKind::Ethernet, Reach::Internet);

        watch.publish(Some(ethernet.clone()));
        watch.publish(Some(ethernet.clone()));
        watch.publish(None);

        assert_eq!(*sent.lock().unwrap(), [Some(ethernet), None]);
    }
}
