use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::ptr::null;

use windows::Win32::Foundation::{PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
    IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::core::{GUID, HSTRING, Interface, PWSTR, Result};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};

use super::{Changes, DeviceMix, Level, Output, OutputView, Session, Snapshot, Target};

// PKEY_Device_FriendlyName from the Windows SDK.
const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

/// The apartment must outlive the audio interfaces on its worker thread.
pub(super) struct Apartment;

impl Apartment {
    pub(super) fn enter() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub(super) struct Backend {
    devices: IMMDeviceEnumerator,
}

impl Backend {
    pub(super) fn new() -> Result<Self> {
        Ok(Self {
            devices: unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? },
        })
    }

    fn outputs(&self) -> Result<Vec<Output>> {
        let devices = unsafe {
            self.devices
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?
        };
        let mut outputs = Vec::new();
        for index in 0..unsafe { devices.GetCount()? } {
            let Ok(device) = (unsafe { devices.Item(index) }) else {
                continue;
            };
            if let Some(id) = device_id(&device) {
                let name = output_name(&device).unwrap_or_else(|| format!("Output {}", index + 1));
                outputs.push(Output { id, name });
            }
        }
        outputs.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
        Ok(outputs)
    }

    fn default_device(&self) -> Option<IMMDevice> {
        unsafe { self.devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }.ok()
    }

    fn exact_device(&self, id: &str) -> Option<IMMDevice> {
        let device = unsafe { self.devices.GetDevice(&HSTRING::from(id)) }.ok()?;
        (unsafe { device.GetState() }.ok()? == DEVICE_STATE_ACTIVE).then_some(device)
    }

    pub(super) fn snapshot(&self, view: &OutputView) -> Snapshot {
        let Ok(outputs) = self.outputs() else {
            return Snapshot {
                unavailable: true,
                ..Snapshot::default()
            };
        };
        let default = self.default_device();
        let default_id = default.as_ref().and_then(device_id);
        let device = match view {
            OutputView::Default => default,
            OutputView::Device(id) => self.exact_device(id),
        };
        let mix = device.and_then(|device| {
            Some(DeviceMix {
                id: device_id(&device)?,
                master: master_level(&device),
                sessions: read_sessions(&device).ok(),
            })
        });
        Snapshot {
            default_id,
            outputs,
            mix,
            ..Snapshot::default()
        }
    }

    pub(super) fn apply(&self, view: &OutputView, edits: &HashMap<Target, Changes>) -> bool {
        let device = match view {
            OutputView::Default => self.default_device(),
            OutputView::Device(id) => self.exact_device(id),
        };
        let Some(device) = device else {
            return false;
        };
        let Some(id) = device_id(&device) else {
            return false;
        };
        apply_edits(&id, edits, |target, changes| {
            match &target.session_instance {
                None => change_master(&device, changes),
                Some(instance) => change_session(&device, instance, changes),
            }
        })
    }
}

fn apply_edits(
    endpoint: &str,
    edits: &HashMap<Target, Changes>,
    mut apply: impl FnMut(&Target, Changes) -> bool,
) -> bool {
    let mut succeeded = true;
    for (target, changes) in edits {
        // Even in the system-default view an edit is tied to the endpoint shown
        // when the user made it. A changed default never inherits the edit.
        succeeded &= target.endpoint == endpoint && apply(target, *changes);
    }
    succeeded
}

/// Copies strings returned by Core Audio before releasing their COM allocation.
fn take_string(ptr: PWSTR) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let value = unsafe { ptr.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(ptr.0.cast())) };
    value.filter(|text| !text.is_empty())
}

fn device_id(device: &IMMDevice) -> Option<String> {
    take_string(unsafe { device.GetId() }.ok()?)
}

fn output_name(device: &IMMDevice) -> Option<String> {
    let properties = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    let mut value = unsafe { properties.GetValue(&FRIENDLY_NAME) }.ok()?;
    let name = unsafe { PropVariantToStringAlloc(&value) };
    let _ = unsafe { PropVariantClear(&mut value) };
    take_string(name.ok()?)
}

fn master_level(device: &IMMDevice) -> Option<Level> {
    let volume: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?;
    let scalar = unsafe { volume.GetMasterVolumeLevelScalar() }.ok()?;
    let muted = unsafe { volume.GetMute() }.ok()?.as_bool();
    Some(Level::new(scalar, muted))
}

fn session_controls(device: &IMMDevice) -> Result<Vec<(String, IAudioSessionControl2)>> {
    let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None)? };
    let sessions = unsafe { manager.GetSessionEnumerator()? };
    let mut controls = Vec::new();
    let mut seen = HashSet::new();
    // Take a fresh enumeration on each refresh so newly started and expired
    // sessions are reflected without holding old session references in the UI.
    for index in 0..unsafe { sessions.GetCount()? } {
        let Some(control) = (unsafe { sessions.GetSession(index) })
            .ok()
            .and_then(|session| session.cast::<IAudioSessionControl2>().ok())
        else {
            continue;
        };
        if unsafe { control.GetState() }.is_ok_and(|state| state != AudioSessionStateExpired)
            && let Some(id) = (unsafe { control.GetSessionInstanceIdentifier() })
                .ok()
                .and_then(take_string)
            && seen.insert(id.clone())
        {
            controls.push((id, control));
        }
    }
    Ok(controls)
}

fn read_sessions(device: &IMMDevice) -> Result<Vec<Session>> {
    let mut sessions: Vec<_> = session_controls(device)?
        .into_iter()
        .filter_map(|(id, control)| {
            let volume = control.cast::<ISimpleAudioVolume>().ok()?;
            let scalar = unsafe { volume.GetMasterVolume() }.ok()?;
            let muted = unsafe { volume.GetMute() }.ok()?.as_bool();
            Some(Session {
                id,
                name: session_name(&control),
                level: Level::new(scalar, muted),
            })
        })
        .collect();
    sessions.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
    Ok(sessions)
}

fn session_name(control: &IAudioSessionControl2) -> String {
    if unsafe { control.IsSystemSoundsSession() } == S_OK {
        return "System Sounds".into();
    }
    if let Some(name) = unsafe { control.GetDisplayName() }
        .ok()
        .and_then(take_string)
        && let Some(name) = display_name(&name)
    {
        return name;
    }
    let pid = unsafe { control.GetProcessId() }
        .ok()
        .filter(|&pid| pid != 0);
    pid.and_then(process_name).unwrap_or_else(|| {
        pid.map_or_else(|| "Unknown app".into(), |pid| format!("App (PID {pid})"))
    })
}

fn display_name(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if !name.starts_with('@') {
        return Some(name.to_owned());
    }
    if !local_reference(name) {
        return None;
    }
    let mut buffer = [0; 1024];
    unsafe { SHLoadIndirectString(&HSTRING::from(name), &mut buffer, None) }.ok()?;
    let length = buffer.iter().position(|&unit| unit == 0)?;
    (length != 0).then(|| String::from_utf16_lossy(&buffer[..length]))
}

/// Any app can choose its session name, so a resource reference in it must not
/// make Windows open a file on another computer. Accept only an installed
/// package or a file on a local drive.
fn local_reference(name: &str) -> bool {
    let Some(reference) = name.strip_prefix('@') else {
        return false;
    };
    if let Some(reference) = reference.strip_prefix('{') {
        return reference
            .strip_suffix('}')
            .and_then(|reference| reference.split_once('?'))
            .is_some_and(|(source, resource)| {
                resource.trim_start().starts_with("ms-resource:")
                    && (package_name(source) || local_file(source))
            });
    }
    reference
        .split_once(',')
        .is_some_and(|(path, _)| local_file(path))
}

fn package_name(source: &str) -> bool {
    !source.is_empty()
        && source
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-~".contains(&c))
}

fn local_file(path: &str) -> bool {
    let path = ["%SystemRoot%", "%windir%"]
        .iter()
        .find_map(|root| {
            let (start, rest) = path.split_at_checked(root.len())?;
            start
                .eq_ignore_ascii_case(root)
                .then(|| std::env::var("SystemRoot").unwrap_or_default() + rest)
        })
        .unwrap_or_else(|| path.to_owned());
    // Windows expands any other variable after this check.
    !path.contains('%') && crate::tasks::local_icon_file(Path::new(&path)).is_some()
}

fn process_name(pid: u32) -> Option<String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut buffer = vec![0; 32_768];
    let mut length = buffer.len() as u32;
    let read = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            buffer.as_mut_ptr(),
            &mut length,
        )
    };
    unsafe { CloseHandle(process) };
    if read == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    Some(Path::new(&path).file_stem()?.to_string_lossy().into_owned())
}

fn change_master(device: &IMMDevice, changes: Changes) -> bool {
    let Ok(volume) = (unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }) else {
        return false;
    };
    write_changes(
        changes,
        |value| unsafe { volume.SetMasterVolumeLevelScalar(value, null()) },
        |value| unsafe { volume.SetMute(value, null()) },
    )
}

fn change_session(device: &IMMDevice, instance: &str, changes: Changes) -> bool {
    let Some(volume) = session_controls(device).ok().and_then(|sessions| {
        sessions
            .into_iter()
            .find(|(id, _)| id == instance)
            .and_then(|(_, control)| control.cast::<ISimpleAudioVolume>().ok())
    }) else {
        return false;
    };
    write_changes(
        changes,
        |value| unsafe { volume.SetMasterVolume(value, null()) },
        |value| unsafe { volume.SetMute(value, null()) },
    )
}

fn write_changes(
    changes: Changes,
    set_volume: impl FnOnce(f32) -> Result<()>,
    set_mute: impl FnOnce(bool) -> Result<()>,
) -> bool {
    let volume = changes
        .volume
        .is_none_or(|(value, _)| set_volume(f32::from(value.min(100)) / 100.0).is_ok());
    let mute = changes
        .mute
        .is_none_or(|(value, _)| set_mute(value).is_ok());
    volume && mute
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_names_only_load_resources_from_this_computer() {
        for path in [
            r"\\server\share\names.pri",
            "//server/share/names.pri",
            r"\/server\share\names.pri",
            r"/\server/share/names.pri",
            r" \\server\share\names.pri",
            r#""\\server\share\names.pri""#,
            r"\\?\UNC\server\share\names.pri",
            r"\\.\UNC\server\share\names.pri",
            r"\??\UNC\server\share\names.pri",
            r"%LOGONSERVER%\share\names.pri",
            r"%SystemRoot%\%LOGONSERVER%\names.pri",
            r"%windir%\%LOGONSERVER%\names.pri",
            "%SystemRoot%",
            "",
        ] {
            for name in [
                format!("@{path},-1"),
                format!("@{path}"),
                format!("@{{{path}?ms-resource://Example/Resources/Name}}"),
                format!("@{{ {path}?ms-resource://Example/Resources/Name}}"),
            ] {
                assert!(!local_reference(&name), "{name}");
                assert_eq!(display_name(&name), None, "{name}");
            }
        }
        let windows = std::env::var("SystemRoot").unwrap();
        for name in [
            r"@%SystemRoot%\System32\kernel32.dll,-202".to_owned(),
            r"@%windir%\System32\kernel32.dll,-202".to_owned(),
            format!(r"@{windows}\System32\kernel32.dll,-202"),
            format!(r"@{{{windows}\System32\kernel32.dll?ms-resource://Example/Name}}"),
            "@{Example_1.0.0.0_x64__test?ms-resource://Example/Resources/Name}".to_owned(),
            "@{Example_1.0.0.0_x64__test? ms-resource://Example/Resources/Name}".to_owned(),
        ] {
            assert!(local_reference(&name), "{name}");
        }
    }

    #[test]
    fn edits_keep_the_rendered_endpoint_and_session() {
        let target = Target {
            endpoint: "fixture-speakers".into(),
            session_instance: Some("fixture-player-instance-1".into()),
        };
        let edits = HashMap::from([(target.clone(), Changes::default())]);
        assert!(!apply_edits("fixture-headset", &edits, |_, _| {
            panic!("a new default endpoint must never receive the old edit");
        }));
        let mut received = Vec::new();
        assert!(apply_edits("fixture-speakers", &edits, |target, _| {
            received.push(target.clone());
            true
        }));
        assert_eq!(received, [target]);
    }

    #[test]
    fn writing_volume_keeps_mute_and_writing_mute_keeps_volume() {
        let changes = Changes {
            volume: Some((75, 1)),
            mute: None,
        };
        assert!(write_changes(
            changes,
            |scalar| {
                assert_eq!(scalar, 0.75);
                Ok(())
            },
            |_| panic!("volume adjustment changed mute"),
        ));
        let changes = Changes {
            volume: None,
            mute: Some((true, 2)),
        };
        assert!(write_changes(
            changes,
            |_| panic!("mute changed volume"),
            |muted| {
                assert!(muted);
                Ok(())
            },
        ));
    }

    #[test]
    #[ignore = "queries local Windows playback devices and sessions without writing levels"]
    fn native_enumeration_is_read_only() {
        let _apartment = Apartment::enter().expect("could not initialize COM");
        let backend = Backend::new().expect("could not initialize Windows Core Audio");
        let outputs = backend
            .outputs()
            .expect("could not enumerate playback devices");
        let mut session_count = 0;
        let mut inspected_outputs = 0;
        for output in &outputs {
            if let Some(device) = backend.exact_device(&output.id)
                && let Ok(sessions) = read_sessions(&device)
            {
                inspected_outputs += 1;
                let _ = master_level(&device);
                session_count += sessions.len();
            }
        }
        println!(
            "playback devices: {}, inspected: {inspected_outputs}, sessions: {session_count}",
            outputs.len()
        );
        assert!(
            outputs.is_empty() || inspected_outputs > 0,
            "could not read any playback output"
        );
    }
}
