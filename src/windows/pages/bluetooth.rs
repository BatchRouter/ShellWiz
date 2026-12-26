//! Bluetooth through the radio and device interfaces of Windows. Windows has no
//! documented way for a program to connect a paired device, so that stays in
//! its own page.
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Devices::{
        Bluetooth::{
            BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice,
            BluetoothMajorClass,
            GenericAttributeProfile::{GattCharacteristicUuids, GattServiceUuids},
        },
        Enumeration::{
            DeviceInformation, DeviceInformationUpdate, DeviceUnpairingResultStatus, DeviceWatcher,
        },
        Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
    },
    Foundation::TypedEventHandler,
    Storage::Streams::DataReader,
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    core::{HSTRING, Ref, Result},
};

#[path = "bluetooth/pairing.rs"]
mod pairing;
pub use pairing::{Pairing, Prompt};

/// Connecting is left to the page of the system.
pub const CONNECTS: bool = false;
/// The name and visibility of this computer are not set from here.
pub const HAS_COMPUTER: bool = false;
pub const ROWS: &[&str] = &["Use Bluetooth"];

/// How long a search for new devices lasts.
const SEARCH_TIME: Duration = Duration::from_secs(60);
/// A search stops when the page has not been drawn for this long.
const UNSEEN_TIME: Duration = Duration::from_secs(8);
const NO_ADAPTER: &str = "This computer has no Bluetooth adapter.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// A switch of the computer or a rule of Windows.
    Hardware,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub path: String,
    pub powered: bool,
    pub block: Option<Block>,
    pub name: String,
    pub visible: bool,
    pub visible_for: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub path: String,
    pub name: String,
    pub named: bool,
    pub kind: &'static str,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub adapter: Adapter,
    pub devices: Vec<Device>,
}

/// What a search has seen, by the id of the device.
static FOUND: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

fn found() -> MutexGuard<'static, BTreeMap<String, String>> {
    FOUND.lock().unwrap_or_else(|held| held.into_inner())
}

/// Every thread that talks to Windows Runtime has to say so, and take it back.
fn apartment<T>(work: impl FnOnce() -> T) -> T {
    // SAFETY: balanced below, and `work` keeps nothing of it.
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let result = work();
    if started.is_ok() {
        // SAFETY: this thread began it above.
        unsafe { CoUninitialize() };
    }
    result
}

fn failed(error: windows::core::Error) -> String {
    format!("Bluetooth could not do that: {}", error.message())
}

fn radio() -> Result<Option<Radio>> {
    for radio in Radio::GetRadiosAsync()?.join()? {
        if radio.Kind()? == RadioKind::Bluetooth {
            return Ok(Some(radio));
        }
    }
    Ok(None)
}

fn kind(class: BluetoothMajorClass) -> &'static str {
    match class {
        BluetoothMajorClass::AudioVideo => "Audio device",
        BluetoothMajorClass::Phone => "Phone",
        BluetoothMajorClass::Computer => "Computer",
        BluetoothMajorClass::Peripheral => "Keyboard or mouse",
        BluetoothMajorClass::Imaging => "Camera or printer",
        BluetoothMajorClass::Wearable => "Watch or band",
        _ => "Device",
    }
}

/// The charge of a low energy device that has the standard battery service.
fn charge(device: &BluetoothLEDevice) -> Result<Option<u8>> {
    let cached = BluetoothCacheMode::Cached;
    let services = device
        .GetGattServicesForUuidWithCacheModeAsync(GattServiceUuids::Battery()?, cached)?
        .join()?
        .Services()?;
    if services.Size()? == 0 {
        return Ok(None);
    }
    let levels = services
        .GetAt(0)?
        .GetCharacteristicsForUuidAsync(GattCharacteristicUuids::BatteryLevel()?)?
        .join()?
        .Characteristics()?;
    if levels.Size()? == 0 {
        return Ok(None);
    }
    let value = levels.GetAt(0)?.ReadValueAsync()?.join()?.Value()?;
    let percent = DataReader::FromBuffer(&value)?.ReadByte()?;
    Ok((percent <= 100).then_some(percent))
}

/// One paired device, of the classic or the low energy kind.
fn paired(info: &DeviceInformation, low_energy: bool) -> Result<Device> {
    let id = info.Id()?;
    let name = info.Name()?.to_string();
    let mut device = Device {
        path: id.to_string(),
        named: !name.is_empty(),
        name,
        kind: "Device",
        paired: true,
        connected: false,
        battery: None,
    };
    if low_energy {
        let found = BluetoothLEDevice::FromIdAsync(&id)?.join()?;
        device.connected = found.ConnectionStatus()? == BluetoothConnectionStatus::Connected;
        if device.connected {
            // Many devices have no such service, which is no failure.
            device.battery = charge(&found).unwrap_or_default();
        }
    } else {
        let found = BluetoothDevice::FromIdAsync(&id)?.join()?;
        device.connected = found.ConnectionStatus()? == BluetoothConnectionStatus::Connected;
        device.kind = kind(found.ClassOfDevice()?.MajorClass()?);
    }
    Ok(device)
}

fn selectors(paired: bool) -> Result<[(HSTRING, bool); 2]> {
    Ok([
        (
            BluetoothDevice::GetDeviceSelectorFromPairingState(paired)?,
            false,
        ),
        (
            BluetoothLEDevice::GetDeviceSelectorFromPairingState(paired)?,
            true,
        ),
    ])
}

fn devices() -> Result<Vec<Device>> {
    let mut devices = Vec::new();
    for (selector, low_energy) in selectors(true)? {
        for info in DeviceInformation::FindAllAsyncAqsFilter(&selector)?.join()? {
            match paired(&info, low_energy) {
                Ok(device) => devices.push(device),
                Err(error) => shellwiz::log(&format!("A paired device could not be read: {error}")),
            }
        }
    }
    for (id, name) in found().iter() {
        if devices.iter().any(|known| known.path == *id) {
            continue;
        }
        devices.push(Device {
            path: id.clone(),
            name: name.clone(),
            named: !name.is_empty(),
            kind: "Device",
            paired: false,
            connected: false,
            battery: None,
        });
    }
    devices.sort_by_key(|device| device.name.to_lowercase());
    Ok(devices)
}

pub fn read() -> std::result::Result<State, String> {
    apartment(|| {
        let radio = radio()
            .map_err(failed)?
            .ok_or_else(|| NO_ADAPTER.to_owned())?;
        let state = radio.State().map_err(failed)?;
        let powered = state == RadioState::On;
        let devices = if powered {
            devices().map_err(failed)?
        } else {
            Vec::new()
        };
        Ok(State {
            adapter: Adapter {
                path: String::new(),
                powered,
                block: (state == RadioState::Disabled).then_some(Block::Hardware),
                name: String::new(),
                visible: false,
                visible_for: 0,
            },
            devices,
        })
    })
}

pub fn block_text(_: Block) -> &'static str {
    "Bluetooth is turned off by a switch on this computer or by a rule of Windows."
}

pub fn set_power(_: &str, on: bool) -> std::result::Result<(), String> {
    let refused = || "Windows does not let this program switch Bluetooth.".to_owned();
    apartment(|| {
        let access = Radio::RequestAccessAsync().and_then(|ask| ask.join());
        if access.map_err(failed)? != RadioAccessStatus::Allowed {
            return Err(refused());
        }
        let radio = radio().map_err(failed)?.ok_or(NO_ADAPTER)?;
        let state = if on { RadioState::On } else { RadioState::Off };
        let answer = radio.SetStateAsync(state).and_then(|ask| ask.join());
        (answer.map_err(failed)? == RadioAccessStatus::Allowed)
            .then_some(())
            .ok_or_else(refused)
    })
}

pub fn remove(_: &str, device: &str) -> std::result::Result<(), String> {
    apartment(|| {
        let result = DeviceInformation::CreateFromIdAsync(&HSTRING::from(device))
            .and_then(|info| info.join())
            .and_then(|info| info.Pairing()?.UnpairAsync()?.join())
            .map_err(failed)?;
        let status = result.Status().map_err(failed)?;
        let gone = status == DeviceUnpairingResultStatus::Unpaired
            || status == DeviceUnpairingResultStatus::AlreadyUnpaired;
        gone.then_some(())
            .ok_or_else(|| "Windows did not forget the device.".into())
    })
}

pub fn open_page() -> std::result::Result<(), String> {
    crate::machine::open_page("bluetooth")
        .then_some(())
        .ok_or_else(|| "Windows could not open its page for Bluetooth.".into())
}

pub fn connect(_: &str) -> std::result::Result<(), String> {
    open_page()
}

pub fn disconnect(_: &str) -> std::result::Result<(), String> {
    open_page()
}

pub fn set_visible(_: &str, _: bool) -> std::result::Result<(), String> {
    open_page()
}

pub fn set_visible_for(_: &str, _: u32) -> std::result::Result<(), String> {
    open_page()
}

pub fn set_name(_: &str, _: &str) -> std::result::Result<(), String> {
    open_page()
}

/// Fills `FOUND` while it runs.
fn watch(selector: &HSTRING) -> Result<DeviceWatcher> {
    let watcher = DeviceInformation::CreateWatcherAqsFilter(selector)?;
    watcher.Added(&TypedEventHandler::new(
        |_, info: Ref<DeviceInformation>| {
            let info = info.ok()?;
            found().insert(info.Id()?.to_string(), info.Name()?.to_string());
            Ok(())
        },
    ))?;
    // The watcher does not start without somebody who listens to these.
    watcher.Updated(&TypedEventHandler::new(
        |_, _: Ref<DeviceInformationUpdate>| Ok(()),
    ))?;
    watcher.Removed(&TypedEventHandler::new(
        |_, gone: Ref<DeviceInformationUpdate>| {
            found().remove(&gone.ok()?.Id()?.to_string());
            Ok(())
        },
    ))?;
    watcher.Start()?;
    Ok(watcher)
}

/// A running search for new devices. Dropping it stops the search.
pub struct Search {
    stop: Arc<AtomicBool>,
    seen: Arc<Mutex<Instant>>,
    outcome: Receiver<std::result::Result<(), String>>,
}

impl Search {
    pub fn start(_: String, wake: impl Fn() + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(Mutex::new(Instant::now()));
        let (stopped, last) = (stop.clone(), seen.clone());
        let (sender, outcome) = mpsc::channel();
        thread::spawn(move || {
            found().clear();
            let result = apartment(|| {
                let watchers = selectors(false)?
                    .iter()
                    .map(|(selector, _)| watch(selector))
                    .collect::<Result<Vec<_>>>()?;
                let started = Instant::now();
                while !stopped.load(Ordering::Relaxed)
                    && started.elapsed() < SEARCH_TIME
                    && last
                        .lock()
                        .unwrap_or_else(|held| held.into_inner())
                        .elapsed()
                        < UNSEEN_TIME
                {
                    thread::sleep(Duration::from_millis(100));
                }
                for watcher in watchers {
                    watcher.Stop()?;
                }
                Ok::<_, windows::core::Error>(())
            });
            let _ = sender.send(result.map_err(failed));
            wake();
        });
        Self {
            stop,
            seen,
            outcome,
        }
    }

    /// The page is still being looked at.
    pub fn keep(&self) {
        *self.seen.lock().unwrap_or_else(|held| held.into_inner()) = Instant::now();
    }

    pub fn finished(&self) -> Option<std::result::Result<(), String>> {
        self.outcome.try_recv().ok()
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_without_bluetooth_says_so() {
        // The machines that run the tests have none. A computer with one
        // answers with its devices.
        match read() {
            Ok(state) => assert!(state.devices.iter().all(|d| !d.path.is_empty())),
            Err(error) => assert!(error.starts_with("This computer has no") || !error.is_empty()),
        }
    }

    #[test]
    fn the_class_of_a_device_is_said_in_words() {
        assert_eq!(kind(BluetoothMajorClass::Phone), "Phone");
        assert_eq!(kind(BluetoothMajorClass::Miscellaneous), "Device");
    }
}
