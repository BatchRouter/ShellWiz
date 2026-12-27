use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Graphics::Gdi::{
    CDS_FULLSCREEN, CDS_TEST, CDS_TYPE, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW, DEVMODEW,
    DISP_CHANGE_BADMODE, DISP_CHANGE_NOTUPDATED, DISP_CHANGE_RESTART, DISP_CHANGE_SUCCESSFUL,
    DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICE_MIRRORING_DRIVER,
    DISPLAY_DEVICEW, DM_DISPLAYFLAGS, DM_DISPLAYFREQUENCY, DM_DISPLAYORIENTATION, DM_PELSHEIGHT,
    DM_PELSWIDTH, ENUM_CURRENT_SETTINGS, ENUM_REGISTRY_SETTINGS, EnumDisplayDevicesW,
    EnumDisplaySettingsExW,
};
use windows_sys::core::PCWSTR;

use super::{Mode, Resolution, display_number};

/// The complete mode Windows reported, kept to restore it exactly.
pub(super) type NativeMode = DEVMODEW;

const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 1;
const MODE_FIELDS: u32 = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub device: String,
    monitor_path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Monitor {
    name: String,
    path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Screen {
    pub device: String,
    pub primary: bool,
    position: (i32, i32),
    monitors: Vec<Monitor>,
    active: ModeState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ModeState {
    pub mode: Mode,
    depth: u32,
    orientation: Option<u32>,
    scan_flags: Option<u32>,
}

impl ModeState {
    fn from_native(mode: &DEVMODEW) -> Self {
        Self {
            mode: Mode {
                resolution: Resolution {
                    width: mode.dmPelsWidth,
                    height: mode.dmPelsHeight,
                },
                hz: mode.dmDisplayFrequency,
            },
            depth: mode.dmBitsPerPel,
            // These integer fields are initialized by the zeroed DEVMODE buffer.
            orientation: (mode.dmFields & DM_DISPLAYORIENTATION != 0)
                .then_some(unsafe { mode.Anonymous1.Anonymous2.dmDisplayOrientation }),
            scan_flags: (mode.dmFields & DM_DISPLAYFLAGS != 0)
                .then_some(unsafe { mode.Anonymous2.dmDisplayFlags }),
        }
    }

    pub fn with_mode(self, mode: Mode) -> Self {
        Self { mode, ..self }
    }
}

impl Screen {
    pub fn target(&self) -> Option<Target> {
        unique_target(&self.device, &self.monitors)
    }

    pub fn active(&self) -> ModeState {
        self.active
    }

    pub fn label(&self) -> String {
        let mut label = display_number(&self.device)
            .map_or_else(|| self.device.clone(), |index| format!("Display {index}"));
        if self.primary {
            label.push_str(" · Primary");
        }
        if let [monitor] = self.monitors.as_slice()
            && !monitor.name.is_empty()
        {
            label.push_str(" · ");
            label.push_str(&monitor.name);
        }
        label
    }

    // Windows may reposition displays when a resolution changes.
    pub fn same_outputs(&self, other: &Self) -> bool {
        self.device == other.device
            && self.primary == other.primary
            && self.monitors == other.monitors
    }
}

pub(super) fn snapshot() -> Result<Vec<Screen>, String> {
    let displays = crate::displays::all()?;
    let adapters = adapters();
    let mut screens = Vec::with_capacity(displays.len());
    for display in displays {
        let name = wide(&display.device);
        let mode = query_mode(&name, ENUM_CURRENT_SETTINGS)
            .ok_or("Windows could not read the active display modes.")?;
        screens.push(Screen {
            device: display.device.clone(),
            primary: display.primary,
            position: (display.bounds.left, display.bounds.top),
            monitors: active_monitors(&adapters, &display.device),
            active: ModeState::from_native(&mode),
        });
    }
    screens.sort_by(|a, b| {
        display_number(&a.device)
            .unwrap_or(u32::MAX)
            .cmp(&display_number(&b.device).unwrap_or(u32::MAX))
            .then_with(|| a.device.cmp(&b.device))
    });
    if screens
        .windows(2)
        .any(|pair| pair[0].device == pair[1].device)
    {
        return Err("Windows returned an ambiguous display layout.".into());
    }
    Ok(screens)
}

fn unique_target(device: &str, monitors: &[Monitor]) -> Option<Target> {
    let [monitor] = monitors else {
        return None;
    };
    (!monitor.path.is_empty()).then(|| Target {
        device: device.into(),
        monitor_path: monitor.path.clone(),
    })
}

fn adapters() -> Vec<DISPLAY_DEVICEW> {
    enum_devices(null(), 0)
        .filter(|device| {
            device.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0
                && device.StateFlags & DISPLAY_DEVICE_MIRRORING_DRIVER == 0
        })
        .collect()
}

fn active_monitors(adapters: &[DISPLAY_DEVICEW], device: &str) -> Vec<Monitor> {
    let mut matches = adapters
        .iter()
        .filter(|adapter| text(&adapter.DeviceName) == device);
    let Some(adapter) = matches.next() else {
        return Vec::new();
    };
    if matches.next().is_some() {
        return Vec::new();
    }
    let mut monitors = enum_devices(adapter.DeviceName.as_ptr(), EDD_GET_DEVICE_INTERFACE_NAME)
        .filter(|monitor| monitor.StateFlags & DISPLAY_DEVICE_ACTIVE != 0)
        .map(|monitor| Monitor {
            name: text(&monitor.DeviceString),
            path: text(&monitor.DeviceID),
        })
        .collect::<Vec<_>>();
    monitors.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.name.cmp(&b.name)));
    monitors
}

fn enum_devices(device: PCWSTR, flags: u32) -> impl Iterator<Item = DISPLAY_DEVICEW> {
    (0..).map_while(move |index| {
        let mut info = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        (unsafe { EnumDisplayDevicesW(device, index, &raw mut info, flags) } != 0).then_some(info)
    })
}

fn text(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn query_mode(name: &[u16], index: u32) -> Option<DEVMODEW> {
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // Default flags keep modes compatible with both the monitor and its current orientation.
    (unsafe { EnumDisplaySettingsExW(name.as_ptr(), index, &raw mut mode, 0) } != 0).then_some(mode)
}

fn modes(name: &[u16], active: ModeState) -> impl Iterator<Item = (Mode, DEVMODEW)> {
    // Index zero initializes the Windows enumeration cache.
    (0..)
        .map_while(move |index| query_mode(name, index))
        .filter(move |native| {
            let state = ModeState::from_native(native);
            native.dmFields & MODE_FIELDS == MODE_FIELDS
                && state.mode.resolution.width != 0
                && state.mode.resolution.height != 0
                && state.mode.hz > 1
                && state == active.with_mode(state.mode)
        })
        .map(|native| (ModeState::from_native(&native).mode, native))
}

pub(super) fn supported_modes(target: &Target, active: ModeState) -> Vec<Mode> {
    let mut result = modes(&wide(&target.device), active)
        .map(|(mode, _)| mode)
        .collect::<Vec<_>>();
    result.sort_unstable();
    result.dedup();
    result
}

pub(super) fn supported_mode(
    target: &Target,
    active: ModeState,
    requested: Mode,
) -> Result<DEVMODEW, String> {
    modes(&wide(&target.device), active)
        .find_map(|(mode, native)| (mode == requested).then_some(native))
        .ok_or_else(|| "Windows no longer lists this resolution and refresh rate.".into())
}

pub(super) fn saved_mode(target: &Target) -> Result<ModeState, String> {
    query_mode(&wide(&target.device), ENUM_REGISTRY_SETTINGS)
        .map(|native| ModeState::from_native(&native))
        .ok_or_else(|| "Windows could not read this display’s saved mode.".into())
}

pub(super) fn current_mode(target: &Target) -> Result<DEVMODEW, String> {
    let current = unique_target(
        &target.device,
        &active_monitors(&adapters(), &target.device),
    );
    if current.as_ref() != Some(target) {
        return Err("The selected display’s connection changed.".into());
    }
    query_mode(&wide(&target.device), ENUM_CURRENT_SETTINGS)
        .ok_or_else(|| "Windows could not read this display’s current mode.".into())
}

pub(super) fn state(mode: &DEVMODEW) -> ModeState {
    ModeState::from_native(mode)
}

#[cfg(test)]
pub(super) fn fixture(width: u32) -> NativeMode {
    NativeMode {
        dmPelsWidth: width,
        dmPelsHeight: 1080,
        dmDisplayFrequency: 60,
        ..Default::default()
    }
}

pub(super) enum Change {
    Test,
    Preview,
    Keep,
    Restore,
}

pub(super) fn set_mode(target: &Target, mut mode: DEVMODEW, change: Change) -> Result<(), String> {
    let flags: CDS_TYPE = match change {
        Change::Test => CDS_TEST,
        Change::Preview | Change::Restore => CDS_FULLSCREEN,
        Change::Keep => CDS_UPDATEREGISTRY,
    };
    // These are the only fields the driver should apply. Preserve orientation,
    // desktop placement, color depth and scan mode.
    mode.dmFields = MODE_FIELDS;
    mode.dmDriverExtra = 0;
    let name = wide(&target.device);
    let status = unsafe {
        ChangeDisplaySettingsExW(name.as_ptr(), &raw const mode, null_mut(), flags, null())
    };
    match status {
        DISP_CHANGE_SUCCESSFUL => Ok(()),
        DISP_CHANGE_BADMODE => Err("Windows rejected this display mode.".into()),
        DISP_CHANGE_NOTUPDATED => Err("Windows could not save this display mode.".into()),
        DISP_CHANGE_RESTART => Err("Windows reports that this mode requires a restart.".into()),
        other => Err(format!(
            "Windows could not change the display mode (code {other})."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_single_known_display_output_can_be_targeted() {
        let original = Monitor {
            name: "Monitor".into(),
            path: "output-a".into(),
        };
        let replacement = Monitor {
            name: "Monitor".into(),
            path: "output-b".into(),
        };
        let other_output = Monitor {
            name: "Monitor".into(),
            path: "output-c".into(),
        };
        let selected = unique_target("source", std::slice::from_ref(&original)).unwrap();
        assert_ne!(
            Some(selected.clone()),
            unique_target("source", std::slice::from_ref(&replacement))
        );
        assert_ne!(
            Some(selected),
            unique_target("new source", std::slice::from_ref(&original))
        );
        assert!(unique_target("source", &[original, other_output]).is_none());
        assert!(
            unique_target(
                "source",
                &[Monitor {
                    name: String::new(),
                    path: String::new()
                }]
            )
            .is_none()
        );
        assert!(unique_target("source", &[]).is_none());
    }

    #[test]
    #[ignore = "read-only probe for an interactive Windows desktop"]
    fn reads_active_display_modes() {
        let screens = snapshot().expect("display enumeration succeeds");
        assert!(
            !screens.is_empty(),
            "at least one active display is present"
        );
        for screen in screens {
            let active = screen.active();
            assert!(active.mode.resolution.width > 0 && active.mode.resolution.height > 0);
            if let Some(target) = screen.target() {
                let modes = supported_modes(&target, active);
                assert!(modes.windows(2).all(|pair| pair[0] < pair[1]));
                assert!(current_mode(&target).is_ok(), "active mode is readable");
            }
        }
    }
}
