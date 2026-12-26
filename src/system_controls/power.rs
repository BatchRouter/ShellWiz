use std::{
    io, mem,
    ptr::{null, null_mut},
};

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Power::*;
use windows_sys::Win32::System::SystemServices::{
    GUID_LIDCLOSE_ACTION, GUID_POWERBUTTON_ACTION, GUID_SLEEP_SUBGROUP, GUID_STANDBY_TIMEOUT,
    GUID_SYSTEM_BUTTON_SUBGROUP, GUID_VIDEO_POWERDOWN_TIMEOUT, GUID_VIDEO_SUBGROUP,
};
use windows_sys::core::{GUID, s, w};

#[derive(Clone, Copy)]
pub(super) enum Source {
    PluggedIn,
    Battery,
}

#[derive(Clone, Copy)]
pub(super) enum Timeout {
    Screen,
    Sleep,
    /// What closing the lid does.
    Lid,
    /// What the power button does.
    Button,
}

pub(super) struct Plan {
    id: GUID,
    pub(super) name: Option<String>,
}

impl Plan {
    pub(super) fn read() -> Result<Self, String> {
        let id = active_plan()?;
        let mut buffer = [0u16; 256];
        let mut size = mem::size_of_val(&buffer) as u32;
        let status = unsafe {
            PowerReadFriendlyName(
                null_mut(),
                &id,
                null(),
                null(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        let name = (status == ERROR_SUCCESS)
            .then(|| {
                let end = buffer
                    .iter()
                    .position(|&unit| unit == 0)
                    .unwrap_or(buffer.len());
                String::from_utf16_lossy(&buffer[..end])
            })
            .filter(|name| !name.is_empty());
        Ok(Self { id, name })
    }

    pub(super) fn require_active(&self) -> Result<(), String> {
        if same_guid(&self.id, &active_plan()?) {
            Ok(())
        } else {
            Err("The active power plan changed. Discard changes to load the new plan.".into())
        }
    }

    pub(super) fn read_timeout(&self, source: Source, timeout: Timeout) -> Result<u32, String> {
        let (subgroup, setting) = timeout.guids();
        let read = match source {
            Source::PluggedIn => PowerReadACValueIndex,
            Source::Battery => PowerReadDCValueIndex,
        };
        let mut value = 0;
        status(unsafe { read(null_mut(), &self.id, subgroup, setting, &mut value) })?;
        Ok(value)
    }

    pub(super) fn set_timeout(
        &self,
        source: Source,
        timeout: Timeout,
        before: u32,
        after: u32,
    ) -> Result<(), String> {
        self.require_active()?;
        let (subgroup, setting) = timeout.guids();
        let access = match source {
            Source::PluggedIn => ACCESS_AC_POWER_SETTING_INDEX,
            Source::Battery => ACCESS_DC_POWER_SETTING_INDEX,
        };
        let write = match source {
            Source::PluggedIn => PowerWriteACValueIndex,
            Source::Battery => PowerWriteDCValueIndex,
        };
        status(unsafe { PowerSettingAccessCheck(access, setting) })?;
        status(unsafe { write(null_mut(), &self.id, subgroup, setting, after) })?;
        // PowrProf saves the value first. Only reactivate the same plan the user edited.
        let activation = self
            .require_active()
            .and_then(|()| status(unsafe { PowerSetActiveScheme(null_mut(), &self.id) }));
        if let Err(error) = activation {
            return match self.read_timeout(source, timeout) {
                Ok(current) if current == after => {
                    match status(unsafe { write(null_mut(), &self.id, subgroup, setting, before) })
                    {
                        Ok(()) => Err(format!(
                            "Could not apply the setting. The previous value was restored. {error}"
                        )),
                        Err(restore) => Err(format!(
                            "Could not apply the setting or restore the previous value. {error} {restore}"
                        )),
                    }
                }
                _ => Err(format!("Could not apply or verify the setting. {error}")),
            };
        }
        Ok(())
    }
}

impl Timeout {
    fn guids(self) -> (&'static GUID, &'static GUID) {
        match self {
            Self::Screen => (&GUID_VIDEO_SUBGROUP, &GUID_VIDEO_POWERDOWN_TIMEOUT),
            Self::Sleep => (&GUID_SLEEP_SUBGROUP, &GUID_STANDBY_TIMEOUT),
            Self::Lid => (&GUID_SYSTEM_BUTTON_SUBGROUP, &GUID_LIDCLOSE_ACTION),
            Self::Button => (&GUID_SYSTEM_BUTTON_SUBGROUP, &GUID_POWERBUTTON_ACTION),
        }
    }
}

pub(super) fn has_battery() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    let read = unsafe { GetSystemPowerStatus(&mut power) } != 0;
    // 128 means there is no system battery. An unknown status leaves battery
    // settings available so the user can still inspect the saved plan value.
    !read || power.BatteryFlag != 128
}

pub(super) fn has_lid() -> bool {
    let mut can = SYSTEM_POWER_CAPABILITIES::default();
    // SAFETY: a room of this function.
    unsafe { GetPwrCapabilities(&mut can) && can.LidPresent }
}

const POWER_MODES: [GUID; 3] = [
    GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a), // Best power efficiency
    GUID::from_u128(0),                                      // Balanced
    GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238), // Best performance
];

type GetMode = unsafe extern "system" fn(*mut GUID) -> u32;
type SetMode = unsafe extern "system" fn(*const GUID) -> u32;

fn mode_api(source: Source) -> Result<(GetMode, SetMode), String> {
    let (get, set) = match source {
        Source::PluggedIn => (
            s!("PowerGetUserConfiguredACPowerMode"),
            s!("PowerSetUserConfiguredACPowerMode"),
        ),
        Source::Battery => (
            s!("PowerGetUserConfiguredDCPowerMode"),
            s!("PowerSetUserConfiguredDCPowerMode"),
        ),
    };
    // PowrProf is already loaded through the global imports. Resolve the
    // Windows 11 exports at runtime so older versions can open this page.
    unsafe {
        let library = GetModuleHandleW(w!("powrprof.dll"));
        if !library.is_null()
            && let (Some(get), Some(set)) =
                (GetProcAddress(library, get), GetProcAddress(library, set))
        {
            return Ok((
                mem::transmute::<unsafe extern "system" fn() -> isize, GetMode>(get),
                mem::transmute::<unsafe extern "system" fn() -> isize, SetMode>(set),
            ));
        }
    }
    Err("This version of Windows does not provide power-mode controls.".into())
}

pub(super) fn read_mode(source: Source) -> Result<u32, String> {
    let (get, _) = mode_api(source)?;
    let mut current = GUID::from_u128(0);
    status(unsafe { get(&mut current) })?;
    Ok(POWER_MODES
        .iter()
        .position(|mode| same_guid(mode, &current))
        .unwrap_or(POWER_MODES.len()) as u32)
}

pub(super) fn write_mode(source: Source, value: u32) -> Result<(), String> {
    let (_, set) = mode_api(source)?;
    let mode = POWER_MODES
        .get(value as usize)
        .ok_or("Choose a Windows power mode.")?;
    status(unsafe { set(mode) })
}

fn same_guid(left: &GUID, right: &GUID) -> bool {
    left.data1 == right.data1
        && left.data2 == right.data2
        && left.data3 == right.data3
        && left.data4 == right.data4
}

fn active_plan() -> Result<GUID, String> {
    let mut result = null_mut();
    status(unsafe { PowerGetActiveScheme(null_mut(), &mut result) })?;
    if result.is_null() {
        return Err("Windows did not return an active power plan.".into());
    }
    // Ownership of the returned GUID belongs to the caller.
    let id = unsafe { *result };
    unsafe { LocalFree(result.cast()) };
    Ok(id)
}

fn status(code: u32) -> Result<(), String> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32).to_string())
    }
}
