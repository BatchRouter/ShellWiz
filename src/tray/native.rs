//! Volume, network and battery state for the taskbar.
use super::{Audio, AudioChanges, Battery, BatteryPower, Network, Reach};
use std::ptr::null;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::NetworkManagement::IpHelper::GetNetworkConnectivityHint;
use windows_sys::Win32::Networking::WinSock::{
    NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintConstrainedInternetAccess,
    NetworkConnectivityLevelHintInternetAccess, NetworkConnectivityLevelHintLocalAccess,
    NetworkConnectivityLevelHintNone,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

pub(super) fn network() -> Network {
    reach().into()
}

fn reach() -> Reach {
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    if unsafe { GetNetworkConnectivityHint(&mut hint) } != 0 {
        return Reach::Unknown;
    }
    let level = hint.ConnectivityLevel;
    if level == NetworkConnectivityLevelHintInternetAccess {
        Reach::Online
    } else if level == NetworkConnectivityLevelHintLocalAccess {
        Reach::Local
    } else if level == NetworkConnectivityLevelHintConstrainedInternetAccess {
        Reach::Limited
    } else if level == NetworkConnectivityLevelHintNone {
        Reach::Offline
    } else {
        Reach::Unknown
    }
}

pub(super) fn battery() -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return None;
    }
    from_status(status)
}

fn from_status(status: SYSTEM_POWER_STATUS) -> Option<Battery> {
    const NO_BATTERY: u8 = 0x80;
    const CHARGING: u8 = 0x08;
    // The unknown battery flag (255) also has NO_BATTERY set.
    if status.BatteryFlag & NO_BATTERY != 0 {
        return None;
    }
    let power = if status.BatteryFlag & CHARGING != 0 {
        BatteryPower::Charging
    } else {
        match status.ACLineStatus {
            0 => BatteryPower::OnBattery,
            1 => BatteryPower::PluggedIn,
            _ => BatteryPower::Unknown,
        }
    };
    Some(Battery {
        percent: (status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent),
        power,
        // Windows counts all batteries together, and says -1 for no time.
        minutes: Some(status.BatteryLifeTime)
            .filter(|&seconds| seconds != u32::MAX && seconds >= 60)
            .map(|seconds| seconds / 60),
    })
}

/// The default output. The apartment must outlive its audio interfaces.
pub(super) struct Speakers {
    devices: Option<IMMDeviceEnumerator>,
    com: bool,
}

impl Speakers {
    pub(super) fn open() -> Self {
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let devices = if com {
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()
        } else {
            None
        };
        Self { devices, com }
    }

    /// Applies pending edits and returns the resulting state.
    pub(super) fn sync(&self, pending: AudioChanges) -> Option<Audio> {
        read_audio(self.devices.as_ref()?, pending)
    }
}

impl Drop for Speakers {
    fn drop(&mut self) {
        self.devices = None;
        if self.com {
            unsafe { CoUninitialize() };
        }
    }
}

fn read_audio(devices: &IMMDeviceEnumerator, pending: AudioChanges) -> Option<Audio> {
    let device = unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }.ok()?;
    let endpoint: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?;
    if let Some(volume) = pending.volume {
        let _ = unsafe { endpoint.SetMasterVolumeLevelScalar(f32::from(volume) / 100.0, null()) };
    }
    if let Some(mute) = pending.mute {
        let _ = unsafe { endpoint.SetMute(mute, null()) };
    }
    let volume = unsafe { endpoint.GetMasterVolumeLevelScalar() }.ok()?;
    let muted = unsafe { endpoint.GetMute() }.ok()?.as_bool();
    Some(Audio {
        volume: (volume.clamp(0.0, 1.0) * 100.0).round() as u8,
        muted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_is_hidden_when_windows_reports_absent_or_unknown() {
        for flags in [128, 255] {
            let status = SYSTEM_POWER_STATUS {
                BatteryFlag: flags,
                BatteryLifePercent: 255,
                ..Default::default()
            };
            assert!(from_status(status).is_none());
        }
    }

    #[test]
    fn battery_distinguishes_charging_plugged_in_and_unknown_level() {
        let mut status = SYSTEM_POWER_STATUS {
            ACLineStatus: 1,
            BatteryFlag: 8,
            BatteryLifePercent: 78,
            ..Default::default()
        };
        assert_eq!(from_status(status).unwrap().detail(), "78% · Charging");
        status.BatteryFlag = 1;
        assert_eq!(from_status(status).unwrap().detail(), "78% · Plugged in");
        status.ACLineStatus = 0;
        status.BatteryLifePercent = 255;
        assert_eq!(
            from_status(status).unwrap().detail(),
            "Level unavailable · On battery",
        );
    }
}
