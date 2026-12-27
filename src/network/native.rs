use std::mem::{offset_of, size_of};
use std::net::Ipv4Addr;
use std::ptr::{null, null_mut};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_BUFFER_OVERFLOW, ERROR_INVALID_DATA, ERROR_INVALID_STATE,
    ERROR_NDIS_DOT11_POWER_STATE_INVALID, ERROR_NO_DATA, ERROR_SERVICE_NOT_ACTIVE, HANDLE,
};
use windows_sys::Win32::NetworkManagement::{IpHelper::*, Ndis::*, WiFi::*};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_UNSPEC, SOCKADDR_IN, SOCKET_ADDRESS};
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
use windows_sys::core::{GUID, w};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Kind {
    Ethernet,
    Wifi,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ethernet => "Ethernet",
            Self::Wifi => "Wi-Fi",
        }
    }
}

pub(super) struct Adapter {
    pub index: u32,
    pub name: String,
    pub kind: Kind,
    pub connected: bool,
    pub status: &'static str,
    pub addresses: Vec<Ipv4Addr>,
    pub gateways: Vec<Ipv4Addr>,
    pub receive_speed: u64,
    pub transmit_speed: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct InterfaceId(u128);

impl From<GUID> for InterfaceId {
    fn from(guid: GUID) -> Self {
        Self(
            (u128::from(guid.data1) << 96)
                | (u128::from(guid.data2) << 80)
                | (u128::from(guid.data3) << 64)
                | u128::from(u64::from_be_bytes(guid.data4)),
        )
    }
}

impl InterfaceId {
    fn guid(self) -> GUID {
        GUID::from_u128(self.0)
    }
}

pub(super) struct Wifi {
    pub id: InterfaceId,
    pub name: String,
    pub status: &'static str,
    pub networks: Result<Vec<Nearby>, WifiError>,
    pub scan_error: Option<WifiError>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct NetworkKey {
    ssid: Vec<u8>,
    profile: Vec<u16>,
    bss_type: DOT11_BSS_TYPE,
    secure: bool,
    auth: DOT11_AUTH_ALGORITHM,
    cipher: DOT11_CIPHER_ALGORITHM,
}

pub(super) struct Nearby {
    pub key: NetworkKey,
    pub name: String,
    pub connected: bool,
    pub signal: u32,
    connectable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WifiAction {
    Disconnect,
    Connect,
    WindowsSettings,
}

impl Nearby {
    pub fn action(&self) -> WifiAction {
        if self.connected {
            WifiAction::Disconnect
        } else if self.connectable && !self.key.profile.is_empty() {
            WifiAction::Connect
        } else {
            WifiAction::WindowsSettings
        }
    }

    pub fn security(&self) -> &'static str {
        if self.key.secure { "Secured" } else { "Open" }
    }

    pub fn is_saved(&self) -> bool {
        !self.key.profile.is_empty()
    }

    pub fn profile_label(&self) -> Option<String> {
        self.is_saved()
            .then(|| ssid_label(&[], &self.key.profile))
            .filter(|profile| *profile != self.name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WifiError {
    AccessDenied,
    RadioOff,
    ServiceUnavailable,
    Windows(u32),
}

impl From<u32> for WifiError {
    fn from(code: u32) -> Self {
        match code {
            ERROR_ACCESS_DENIED => Self::AccessDenied,
            ERROR_NDIS_DOT11_POWER_STATE_INVALID => Self::RadioOff,
            ERROR_SERVICE_NOT_ACTIVE => Self::ServiceUnavailable,
            code => Self::Windows(code),
        }
    }
}

impl WifiError {
    pub fn message(self) -> String {
        match self {
            Self::AccessDenied => {
                "Windows blocked Wi-Fi access. Check Location settings or use Windows Wi-Fi.".into()
            }
            Self::RadioOff => "Wi-Fi is turned off. Turn it on in Windows Wi-Fi settings.".into(),
            Self::ServiceUnavailable => {
                "The Windows WLAN AutoConfig service is unavailable.".into()
            }
            Self::Windows(code) => {
                format!("Windows could not read or change Wi-Fi (error {code}).")
            }
        }
    }
}

pub(super) struct Snapshot {
    pub adapters: Result<Vec<Adapter>, u32>,
    pub wifi: Result<Vec<Wifi>, WifiError>,
}

/// Private screenshot fixtures must never enumerate or publish nearby networks.
pub(super) fn sample() -> Snapshot {
    let networks = [
        ("Studio", 96, true),
        ("Guest", 81, false),
        ("Library", 63, false),
    ]
    .into_iter()
    .map(|(name, signal, connected)| Nearby {
        name: name.to_string(),
        signal,
        connected,
        connectable: true,
        key: NetworkKey {
            ssid: name.as_bytes().to_vec(),
            profile: if signal > 70 {
                name.encode_utf16().collect()
            } else {
                vec![]
            },
            bss_type: dot11_BSS_type_infrastructure,
            secure: true,
            auth: 0,
            cipher: 0,
        },
    })
    .collect();
    Snapshot {
        adapters: Ok(vec![Adapter {
            index: 1,
            name: "Wi-Fi".into(),
            kind: Kind::Wifi,
            connected: true,
            status: "Connected",
            addresses: vec![Ipv4Addr::new(192, 0, 2, 12)],
            gateways: vec![Ipv4Addr::new(192, 0, 2, 1)],
            receive_speed: 1_000_000_000,
            transmit_speed: 1_000_000_000,
        }]),
        wifi: Ok(vec![Wifi {
            id: InterfaceId(0),
            name: "Wi-Fi".into(),
            status: "Connected",
            networks: Ok(networks),
            scan_error: None,
        }]),
    }
}

pub(super) enum Request {
    Adapters,
    Read,
    Refresh,
    Connect(InterfaceId, NetworkKey),
    Disconnect(InterfaceId, NetworkKey),
}

impl Request {
    pub fn progress(&self) -> &'static str {
        match self {
            Self::Adapters | Self::Read => "Reading network status…",
            Self::Refresh => "Refreshing network status and nearby Wi-Fi…",
            Self::Connect(..) => "Connecting to Wi-Fi…",
            Self::Disconnect(..) => "Disconnecting from Wi-Fi…",
        }
    }
}

pub(super) struct Update {
    pub snapshot: Snapshot,
    pub message: Option<String>,
}

pub(super) fn run(request: Request) -> Update {
    let wlan = Wlan::open();
    let mut message = None;
    let connect = matches!(request, Request::Connect(..));
    let wifi = match request {
        // WlanGetAvailableNetworkList and WlanScan can raise a Windows consent
        // dialog. Even a manual adapter refresh must not issue either call.
        Request::Adapters => wlan
            .and_then(|client| client.interfaces())
            .map(|interfaces| {
                interfaces
                    .into_iter()
                    .map(|interface| Wifi {
                        id: InterfaceId::from(interface.InterfaceGuid),
                        name: String::from_utf16_lossy(wide_prefix(
                            &interface.strInterfaceDescription,
                        )),
                        status: wlan_status(interface.isState),
                        networks: Ok(Vec::new()),
                        scan_error: None,
                    })
                    .collect()
            }),
        Request::Read => wlan.and_then(|client| client.read_wifi(false)),
        Request::Refresh => wlan.and_then(|client| client.read_wifi(true)),
        Request::Connect(id, key) | Request::Disconnect(id, key) => {
            let result = wlan
                .as_ref()
                .map_err(|error| error.message())
                .and_then(|client| client.change_connection(id, &key, connect));
            message = Some(match result {
                Ok(()) if connect => "Wi-Fi connected.".into(),
                Ok(()) => "Wi-Fi disconnected.".into(),
                Err(error) => error,
            });
            wlan.and_then(|client| client.read_wifi(false))
        }
    };
    Update {
        snapshot: Snapshot {
            adapters: read_adapters(),
            wifi,
        },
        message,
    }
}

fn read_adapters() -> Result<Vec<Adapter>, u32> {
    let mut size = 15 * 1024;
    for _ in 0..3 {
        // The returned pointers stay within the caller-owned, correctly aligned buffer.
        let mut buffer = vec![
            IP_ADAPTER_ADDRESSES_LH::default();
            (size as usize).div_ceil(size_of::<IP_ADAPTER_ADDRESSES_LH>())
        ];
        let result = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_UNSPEC),
                GAA_FLAG_INCLUDE_GATEWAYS
                    | GAA_FLAG_SKIP_ANYCAST
                    | GAA_FLAG_SKIP_MULTICAST
                    | GAA_FLAG_SKIP_DNS_SERVER,
                null(),
                buffer.as_mut_ptr(),
                &mut size,
            )
        };
        match result {
            0 => {
                let mut adapters = Vec::new();
                let mut next = buffer.as_mut_ptr();
                // The linked list, including its names and socket addresses, is valid
                // until the GetAdaptersAddresses output buffer is released.
                while let Some(row) = unsafe { next.as_ref() } {
                    if let Some(adapter) = unsafe { read_adapter(row) } {
                        adapters.push(adapter);
                    }
                    next = row.Next;
                }
                adapters.sort_by_key(|row| {
                    (!row.connected, row.gateways.is_empty(), row.kind, row.index)
                });
                return Ok(adapters);
            }
            ERROR_NO_DATA => return Ok(Vec::new()),
            ERROR_BUFFER_OVERFLOW => continue,
            code => return Err(code),
        }
    }
    Err(ERROR_BUFFER_OVERFLOW)
}

/// All pointers in the adapter row must belong to a live IP Helper result.
#[allow(non_upper_case_globals)] // Match the native IfOperStatus constants.
unsafe fn read_adapter(row: &IP_ADAPTER_ADDRESSES_LH) -> Option<Adapter> {
    let kind = match row.IfType {
        IF_TYPE_ETHERNET_CSMACD => Kind::Ethernet,
        IF_TYPE_IEEE80211 => Kind::Wifi,
        _ => return None,
    };
    let status = match row.OperStatus {
        IfOperStatusUp => "Connected",
        IfOperStatusDown | IfOperStatusLowerLayerDown => "Disconnected",
        IfOperStatusDormant => "Waiting for connection",
        IfOperStatusNotPresent => "Unavailable",
        _ => "Status unknown",
    };
    let (addresses, gateways, index, name) = unsafe {
        let mut addresses = Vec::new();
        let mut next = row.FirstUnicastAddress;
        while let Some(address) = next.as_ref() {
            if let Some(ip) = ipv4(address.Address) {
                addresses.push(ip);
            }
            next = address.Next;
        }
        let mut gateways = Vec::new();
        let mut next = row.FirstGatewayAddress;
        while let Some(gateway) = next.as_ref() {
            if let Some(ip) = ipv4(gateway.Address) {
                gateways.push(ip);
            }
            next = gateway.Next;
        }
        let name = wide_name(row.FriendlyName);
        (addresses, gateways, row.Anonymous1.Anonymous.IfIndex, name)
    };
    Some(Adapter {
        index,
        name: name.unwrap_or_else(|| kind.label().into()),
        kind,
        connected: row.OperStatus == IfOperStatusUp,
        status,
        addresses,
        gateways,
        receive_speed: row.ReceiveLinkSpeed,
        transmit_speed: row.TransmitLinkSpeed,
    })
}

unsafe fn wide_name(name: *const u16) -> Option<String> {
    if name.is_null() || unsafe { *name } == 0 {
        return None;
    }
    let len = (0..)
        .take_while(|&offset| unsafe { *name.add(offset) != 0 })
        .count();
    Some(String::from_utf16_lossy(unsafe {
        std::slice::from_raw_parts(name, len)
    }))
}

unsafe fn ipv4(address: SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    if address.lpSockaddr.is_null() || address.iSockaddrLength < size_of::<SOCKADDR_IN>() as i32 {
        return None;
    }
    // Both sockaddr layouts start with the family. Read the IPv4 payload only if
    // the length and family match. S_addr contains bytes in network order.
    unsafe {
        ((*address.lpSockaddr).sa_family == AF_INET)
            .then(|| {
                let inet = &*address.lpSockaddr.cast::<SOCKADDR_IN>();
                Ipv4Addr::from(inet.sin_addr.S_un.S_addr.to_ne_bytes())
            })
            .filter(|ip| !ip.is_unspecified())
    }
}

struct Wlan(HANDLE);

impl Wlan {
    fn open() -> Result<Self, WifiError> {
        let mut handle = null_mut();
        let mut version = 0;
        wlan_result(unsafe { WlanOpenHandle(2, null(), &mut version, &mut handle) })?;
        Ok(Self(handle))
    }

    fn interfaces(&self) -> Result<Vec<WLAN_INTERFACE_INFO>, WifiError> {
        let mut list = null_mut();
        wlan_result(unsafe { WlanEnumInterfaces(self.0, null(), &mut list) })?;
        let list = WlanBuffer::new(list)?;
        // Win32 declares a trailing one-element array. Use the actual count and
        // byte offset to read the variable-length API allocation.
        let items = unsafe {
            list.items::<WLAN_INTERFACE_INFO>(
                offset_of!(WLAN_INTERFACE_INFO_LIST, InterfaceInfo),
                (*list.0).dwNumberOfItems,
            )
        };
        Ok(items.to_vec())
    }

    fn nearby(&self, id: InterfaceId) -> Result<Vec<Nearby>, WifiError> {
        let mut list = null_mut();
        wlan_result(unsafe {
            WlanGetAvailableNetworkList(
                self.0,
                &id.guid(),
                WLAN_AVAILABLE_NETWORK_INCLUDE_ALL_MANUAL_HIDDEN_PROFILES,
                null(),
                &mut list,
            )
        })?;
        let list = WlanBuffer::new(list)?;
        let items = unsafe {
            list.items::<WLAN_AVAILABLE_NETWORK>(
                offset_of!(WLAN_AVAILABLE_NETWORK_LIST, Network),
                (*list.0).dwNumberOfItems,
            )
        };
        let mut networks: Vec<_> = items.iter().map(nearby_network).collect();
        networks.sort_by(|a, b| {
            b.connected
                .cmp(&a.connected)
                .then_with(|| b.signal.cmp(&a.signal))
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(networks)
    }

    fn read_wifi(&self, scan: bool) -> Result<Vec<Wifi>, WifiError> {
        let interfaces = self.interfaces()?;
        let mut scan_results = Vec::new();
        if scan {
            for interface in &interfaces {
                scan_results.push(wlan_result(unsafe {
                    WlanScan(self.0, &interface.InterfaceGuid, null(), null(), null())
                }));
            }
            if scan_results.iter().any(Result::is_ok) {
                // WlanScan is asynchronous. Read the list after the documented
                // four-second scan window. This entire request runs off the UI thread.
                thread::sleep(Duration::from_secs(4));
            }
        }
        self.interfaces().map(|latest| {
            latest
                .into_iter()
                .map(|interface| {
                    let id = interface.InterfaceGuid.into();
                    let scan_error = interfaces
                        .iter()
                        .position(|earlier| InterfaceId::from(earlier.InterfaceGuid) == id)
                        .and_then(|index| scan_results.get(index))
                        .and_then(|result| result.as_ref().err().copied());
                    Wifi {
                        id,
                        name: String::from_utf16_lossy(wide_prefix(
                            &interface.strInterfaceDescription,
                        )),
                        status: wlan_status(interface.isState),
                        networks: self.nearby(id),
                        scan_error,
                    }
                })
                .collect()
        })
    }

    fn change_connection(
        &self,
        id: InterfaceId,
        key: &NetworkKey,
        connect: bool,
    ) -> Result<(), String> {
        let current = self.nearby(id).map_err(WifiError::message)?;
        let target = current.iter().find(|row| row.key == *key);
        let wanted = if connect {
            WifiAction::Connect
        } else {
            WifiAction::Disconnect
        };
        if target.is_none_or(|row| row.action() != wanted) {
            return Err(
                "The Wi-Fi network changed. Review the refreshed list and try again.".into(),
            );
        }

        let guid = id.guid();
        if connect {
            let name: Vec<_> = key.profile.iter().copied().chain([0]).collect();
            let parameters = WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: name.as_ptr(),
                dot11BssType: key.bss_type,
                ..WLAN_CONNECTION_PARAMETERS::default()
            };
            wlan_result(unsafe { WlanConnect(self.0, &guid, &parameters, null()) })
                .map_err(WifiError::message)?;
        } else {
            if !self.connected_to(id, key).map_err(WifiError::message)? {
                return Err(
                    "The Wi-Fi connection changed. Review the refreshed list and try again.".into(),
                );
            }
            wlan_result(unsafe { WlanDisconnect(self.0, &guid, null()) })
                .map_err(WifiError::message)?;
        }

        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            let connected = self.connected_to(id, key).map_err(WifiError::message)?;
            if connected == connect {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(
                    "Windows has not confirmed the change. Check the connection in Windows Wi-Fi."
                        .into(),
                );
            }
            thread::sleep(Duration::from_millis(350));
        }
    }

    fn connected_to(&self, id: InterfaceId, key: &NetworkKey) -> Result<bool, WifiError> {
        let mut size = 0;
        let mut data = null_mut();
        let result = unsafe {
            WlanQueryInterface(
                self.0,
                &id.guid(),
                wlan_intf_opcode_current_connection,
                null(),
                &mut size,
                &mut data,
                null_mut(),
            )
        };
        if result == ERROR_INVALID_STATE {
            return Ok(false);
        }
        wlan_result(result)?;
        let data = WlanBuffer::<WLAN_CONNECTION_ATTRIBUTES>::new(data.cast())?;
        if (size as usize) < size_of::<WLAN_CONNECTION_ATTRIBUTES>() {
            return Err(ERROR_INVALID_DATA.into());
        }
        Ok(matches_connection(unsafe { &*data.0 }, key))
    }
}

impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.0, null()) };
    }
}

struct WlanBuffer<T>(*mut T);

impl<T> WlanBuffer<T> {
    fn new(pointer: *mut T) -> Result<Self, WifiError> {
        if pointer.is_null() {
            return Err(ERROR_INVALID_DATA.into());
        }
        Ok(Self(pointer))
    }

    /// The caller obtains the offset and count from the corresponding Win32
    /// buffer's trailing array definition and its returned item count.
    unsafe fn items<E>(&self, offset: usize, count: u32) -> &[E] {
        unsafe {
            std::slice::from_raw_parts(self.0.cast::<u8>().add(offset).cast(), count as usize)
        }
    }
}

impl<T> Drop for WlanBuffer<T> {
    fn drop(&mut self) {
        unsafe { WlanFreeMemory(self.0.cast()) };
    }
}

fn wlan_result(status: u32) -> Result<(), WifiError> {
    if status == 0 {
        Ok(())
    } else {
        Err(status.into())
    }
}

#[allow(non_upper_case_globals)] // Match the native WLAN state constants.
fn wlan_status(status: WLAN_INTERFACE_STATE) -> &'static str {
    match status {
        wlan_interface_state_connected | wlan_interface_state_ad_hoc_network_formed => "Connected",
        wlan_interface_state_disconnected => "Disconnected",
        wlan_interface_state_disconnecting => "Disconnecting",
        wlan_interface_state_not_ready => "Unavailable",
        wlan_interface_state_associating | wlan_interface_state_authenticating => "Connecting",
        wlan_interface_state_discovering => "Searching",
        _ => "Status unknown",
    }
}

fn wide_prefix(text: &[u16]) -> &[u16] {
    &text[..text
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(text.len())]
}

fn ssid_label(ssid: &[u8], profile: &[u16]) -> String {
    // SSIDs are byte strings and may contain invalid UTF-8 or control codes.
    if ssid.is_empty() && profile.is_empty() {
        return "Hidden network".into();
    }
    let label = if ssid.is_empty() {
        String::from_utf16_lossy(profile)
    } else {
        String::from_utf8_lossy(ssid).into_owned()
    };
    label
        .chars()
        .map(|ch| if ch.is_control() { '\u{fffd}' } else { ch })
        .collect()
}

fn ssid_bytes(ssid: &DOT11_SSID) -> &[u8] {
    &ssid.ucSSID[..(ssid.uSSIDLength as usize).min(ssid.ucSSID.len())]
}

#[allow(non_upper_case_globals)] // Match the native WLAN state constants.
fn matches_connection(connection: &WLAN_CONNECTION_ATTRIBUTES, key: &NetworkKey) -> bool {
    matches!(
        connection.isState,
        wlan_interface_state_connected | wlan_interface_state_ad_hoc_network_formed
    ) && (key.profile.is_empty() || wide_prefix(&connection.strProfileName) == key.profile)
        && (key.ssid.is_empty()
            || ssid_bytes(&connection.wlanAssociationAttributes.dot11Ssid) == key.ssid)
        && connection.wlanAssociationAttributes.dot11BssType == key.bss_type
        && (connection.wlanSecurityAttributes.bSecurityEnabled != 0) == key.secure
}

fn nearby_network(row: &WLAN_AVAILABLE_NETWORK) -> Nearby {
    let ssid = ssid_bytes(&row.dot11Ssid);
    let profile = if row.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0 {
        wide_prefix(&row.strProfileName)
    } else {
        &[]
    };
    Nearby {
        key: NetworkKey {
            ssid: ssid.into(),
            profile: profile.into(),
            bss_type: row.dot11BssType,
            secure: row.bSecurityEnabled != 0,
            auth: row.dot11DefaultAuthAlgorithm,
            cipher: row.dot11DefaultCipherAlgorithm,
        },
        name: ssid_label(ssid, profile),
        connected: row.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
        signal: row.wlanSignalQuality.min(100),
        connectable: row.bNetworkConnectable != 0,
    }
}

#[derive(Clone, Copy)]
pub(super) enum Page {
    Network,
    Wifi,
    Location,
}

pub(super) fn open_settings(page: Page) -> bool {
    let uri = match page {
        Page::Network => w!("ms-settings:network-status"),
        Page::Wifi => w!("ms-settings:network-wifi"),
        Page::Location => w!("ms-settings:privacy-location"),
    };
    let result =
        unsafe { ShellExecuteW(null_mut(), w!("open"), uri, null(), null(), SW_SHOWNORMAL) };
    result as isize > 32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearby_entries_require_an_available_saved_profile_to_connect() {
        let mut row = WLAN_AVAILABLE_NETWORK {
            bNetworkConnectable: 1,
            bSecurityEnabled: 1,
            ..WLAN_AVAILABLE_NETWORK::default()
        };
        row.strProfileName[..5].copy_from_slice(&[80, 114, 111, 98, 101]);
        assert_eq!(nearby_network(&row).action(), WifiAction::WindowsSettings);
        row.dwFlags = WLAN_AVAILABLE_NETWORK_HAS_PROFILE;
        assert_eq!(nearby_network(&row).action(), WifiAction::Connect);
        row.bNetworkConnectable = 0;
        assert_eq!(nearby_network(&row).action(), WifiAction::WindowsSettings);
        row.dwFlags |= WLAN_AVAILABLE_NETWORK_CONNECTED;
        assert_eq!(nearby_network(&row).action(), WifiAction::Disconnect);
    }

    #[test]
    fn ssid_labels_preserve_plain_names_and_clean_non_text_bytes() {
        assert_eq!(ssid_label(b"Network", &[]), "Network");
        assert_eq!(ssid_label(b"Line\n\xff", &[]), "Line\u{fffd}\u{fffd}");
        assert_eq!(ssid_label(&[], &[]), "Hidden network");
        assert_eq!(ssid_label(&[], &[80]), "P");
    }

    #[test]
    fn connection_confirmation_checks_the_selected_profile_and_network() {
        let mut row = WLAN_AVAILABLE_NETWORK {
            dwFlags: WLAN_AVAILABLE_NETWORK_HAS_PROFILE,
            dot11BssType: dot11_BSS_type_infrastructure,
            bSecurityEnabled: 1,
            ..WLAN_AVAILABLE_NETWORK::default()
        };
        row.strProfileName[0] = u16::from(b'A');
        row.dot11Ssid.uSSIDLength = 1;
        row.dot11Ssid.ucSSID[0] = b'Z';
        let target = nearby_network(&row).key;
        let mut connection = WLAN_CONNECTION_ATTRIBUTES {
            isState: wlan_interface_state_connected,
            strProfileName: row.strProfileName,
            ..WLAN_CONNECTION_ATTRIBUTES::default()
        };
        connection.wlanAssociationAttributes.dot11Ssid = row.dot11Ssid;
        connection.wlanAssociationAttributes.dot11BssType = row.dot11BssType;
        connection.wlanSecurityAttributes.bSecurityEnabled = 1;
        assert!(matches_connection(&connection, &target));
        connection.strProfileName[0] = u16::from(b'B');
        assert!(!matches_connection(&connection, &target));
        connection.strProfileName[0] = u16::from(b'A');
        connection.isState = wlan_interface_state_associating;
        assert!(!matches_connection(&connection, &target));
    }

    #[test]
    fn ipv4_conversion_uses_network_byte_order_and_checks_family() {
        let mut address = SOCKADDR_IN {
            sin_family: AF_INET,
            ..SOCKADDR_IN::default()
        };
        address.sin_addr.S_un.S_addr = u32::from_ne_bytes([192, 0, 2, 1]);
        let pointer = SOCKET_ADDRESS {
            lpSockaddr: (&raw mut address).cast(),
            iSockaddrLength: size_of::<SOCKADDR_IN>() as i32,
        };
        assert_eq!(unsafe { ipv4(pointer) }, Some(Ipv4Addr::new(192, 0, 2, 1)));
        address.sin_family = AF_UNSPEC;
        assert_eq!(
            unsafe {
                ipv4(SOCKET_ADDRESS {
                    lpSockaddr: (&raw mut address).cast(),
                    ..pointer
                })
            },
            None
        );
    }

    #[test]
    #[ignore = "read-only Windows adapter discovery; reports counts only"]
    fn native_network_discovery_counts() {
        let adapters = read_adapters().expect("Windows adapter discovery failed");
        let ethernet = adapters
            .iter()
            .filter(|row| row.kind == Kind::Ethernet)
            .count();
        let wifi = adapters.iter().filter(|row| row.kind == Kind::Wifi).count();
        let wlan = Wlan::open().and_then(|wlan| wlan.interfaces());
        let (wlan_interfaces, wlan_errors) = wlan.map_or((0, 1), |items| (items.len(), 0));
        println!(
            "Ethernet adapters {ethernet}, Wi-Fi adapters {wifi}, WLAN interfaces {wlan_interfaces}, WLAN discovery errors {wlan_errors}"
        );
    }
}
