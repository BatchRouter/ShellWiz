//! Read-only status and guidance for the Windows per-user sign-in shell policy.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::null_mut;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS};
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, GetDriveTypeW};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_NOEXPAND, RRF_RT_ANY, RegGetValueW,
};
use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath};
use windows_sys::core::{PCWSTR, w};

pub const POLICY_STEPS: &str = "In an administrator’s Microsoft Management Console (MMC), add \
    Group Policy Object Editor. Choose Browse, open Users, and select the specific Windows \
    account that will use ShellWiz. Under User Configuration → Administrative Templates → \
    System → Custom User Interface, choose Enabled and paste the installed ShellWiz path. \
    The setting takes effect at sign-in after Windows applies the user policy.";
pub const RECOVERY_NOW: &str = "In standalone mode, press Ctrl+Alt+F11 to return to Explorer. \
    If your desktop is blank, press Ctrl+Alt+Del, open Task Manager, choose Run new task, \
    and enter explorer.exe.";
pub const RECOVERY_POLICY: &str = "To restore Explorer at sign-in, return to Custom User \
    Interface for the same Windows account and choose Not Configured. Sign out and back in \
    after Windows applies the change.";

const EXE: &str = "ShellWiz.exe";
const MANIFEST: &str = ".shellwiz-install.json";
const SETUP_WORK: &str = ".shellwiz-setup";
const POLICY_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Policies\System");
const POLICY_VALUE: PCWSTR = w!("Shell");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyState {
    Unset,
    ShellWiz,
    Other,
}

#[derive(Clone, Debug)]
pub struct SignInStatus {
    pub install: Result<PathBuf, String>,
    pub policy: Result<PolicyState, String>,
}

impl SignInStatus {
    /// Supplies the documented executable-only value for the Windows policy editor.
    pub fn policy_command(&self) -> Option<String> {
        if matches!(self.policy, Ok(PolicyState::Unset | PolicyState::ShellWiz)) {
            let path = self.install.as_ref().ok()?.to_str()?;
            Some(format!("\"{path}\""))
        } else {
            None
        }
    }
}

/// Returns the shared per-user Setup destination from the process account's known folder.
pub fn installation_root() -> Result<PathBuf, String> {
    let mut raw = null_mut();
    let status = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, null_mut(), &mut raw) };
    if status < 0 || raw.is_null() {
        unsafe { CoTaskMemFree(raw.cast()) };
        return Err("Windows could not locate local app data for this account.".into());
    }
    let folder = unsafe {
        let mut len = 0;
        while *raw.add(len) != 0 {
            len += 1;
        }
        let folder = OsString::from_wide(std::slice::from_raw_parts(raw, len));
        CoTaskMemFree(raw.cast());
        PathBuf::from(folder)
    };
    if !folder.is_absolute() {
        return Err("Windows returned an invalid local app data path for this account.".into());
    }
    Ok(folder.join("Programs").join("ShellWiz"))
}

pub fn installed_executable() -> Result<PathBuf, String> {
    verify_installation(&installation_root()?)
}

/// Check the same installation record during Setup's disposable update probe.
/// Only status() uses the account's known folder to supply a sign-in command.
pub fn verify_installation(root: &Path) -> Result<PathBuf, String> {
    Windows.install_at(root)
}

/// Returns the currently applied policy value for the process account.
pub fn current_policy() -> Result<PolicyState, String> {
    policy_state(Windows.read_policy(), &installation_root())
}

pub fn status() -> SignInStatus {
    status_with(&Windows)
}

enum AppliedPolicy {
    Unset,
    Text(String),
    Other,
}

trait Backend {
    fn installation_root(&self) -> Result<PathBuf, String>;
    fn install_at(&self, root: &Path) -> Result<PathBuf, String>;
    fn read_policy(&self) -> Result<AppliedPolicy, String>;
}

fn status_with(backend: &impl Backend) -> SignInStatus {
    let root = backend.installation_root();
    SignInStatus {
        install: root
            .as_deref()
            .map_err(Clone::clone)
            .and_then(|root| backend.install_at(root)),
        policy: policy_state(backend.read_policy(), &root),
    }
}

fn policy_state(
    policy: Result<AppliedPolicy, String>,
    root: &Result<PathBuf, String>,
) -> Result<PolicyState, String> {
    match policy? {
        AppliedPolicy::Unset => Ok(PolicyState::Unset),
        AppliedPolicy::Other => Ok(PolicyState::Other),
        AppliedPolicy::Text(value) => {
            let target = root.as_ref().map_err(Clone::clone)?.join(EXE);
            let target = target
                .to_str()
                .ok_or("The installed ShellWiz path cannot be read as text.")?;
            let value = value.trim();
            let quoted = format!("\"{target}\"");
            let legacy = format!("{quoted} --desktop");
            if [target, &quoted, &legacy]
                .iter()
                .any(|entry| value.eq_ignore_ascii_case(entry))
            {
                Ok(PolicyState::ShellWiz)
            } else {
                Ok(PolicyState::Other)
            }
        }
    }
}

struct Windows;

impl Backend for Windows {
    fn installation_root(&self) -> Result<PathBuf, String> {
        installation_root()
    }

    fn install_at(&self, root: &Path) -> Result<PathBuf, String> {
        let executable = root.join(EXE);
        let source = executable
            .to_str()
            .ok_or("The installed ShellWiz path cannot be copied as text.")?;
        let Some(Component::Prefix(prefix)) = root.components().next() else {
            return Err("Sign-in requires ShellWiz installed on a local Windows drive.".into());
        };
        let Prefix::Disk(letter) = prefix.kind() else {
            return Err("Sign-in requires ShellWiz installed on a local Windows drive.".into());
        };
        let drive = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
        const DRIVE_FIXED: u32 = 3;
        if unsafe { GetDriveTypeW(drive.as_ptr()) } != DRIVE_FIXED
            || source.contains(['\"', '%', ',', '\r', '\n'])
        {
            return Err("Windows sign-in requires an installed ShellWiz path on a fixed drive that can be used as a single command.".into());
        }
        for folder in root.ancestors() {
            if !regular_metadata(folder)?.is_dir() {
                return Err("A folder in the ShellWiz installation path is unavailable.".into());
            }
        }
        match fs::symlink_metadata(root.join(SETUP_WORK)) {
            Ok(_) => {
                return Err("Finish or repair ShellWiz Setup before configuring sign-in.".into());
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("Checking ShellWiz Setup status: {error}")),
        }
        let record_path = root.join(MANIFEST);
        let record_meta = regular_metadata(&record_path)?;
        if !record_meta.is_file() || record_meta.len() > 8192 {
            return Err("The ShellWiz installation record is invalid. Run ShellWiz Setup.".into());
        }
        let record: InstallRecord = serde_json::from_reader(
            File::open(record_path)
                .map_err(|error| error.to_string())?
                .take(8193),
        )
        .map_err(|error| format!("Reading the ShellWiz installation record: {error}"))?;
        if record.format != 1 || !record.signin {
            return Err(
                "Install a ShellWiz package with sign-in support using ShellWiz Setup.".into(),
            );
        }
        let Some(expected) = record.files.get(EXE) else {
            return Err(
                "The installation record is missing ShellWiz.exe. Run ShellWiz Setup.".into(),
            );
        };
        if &fingerprint(&executable)? != expected {
            return Err("The installed ShellWiz.exe differs from the Setup record. Repair it with ShellWiz Setup.".into());
        }
        Ok(executable)
    }

    fn read_policy(&self) -> Result<AppliedPolicy, String> {
        let mut data = vec![0u16; 32_768];
        let mut size = (data.len() * size_of::<u16>()) as u32;
        let mut kind = 0;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                POLICY_KEY,
                POLICY_VALUE,
                RRF_RT_ANY | RRF_NOEXPAND,
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut size,
            )
        };
        match status {
            ERROR_FILE_NOT_FOUND => Ok(AppliedPolicy::Unset),
            ERROR_MORE_DATA => Ok(AppliedPolicy::Other),
            ERROR_SUCCESS if kind == REG_SZ && size.is_multiple_of(2) => {
                let data = &data[..size as usize / size_of::<u16>()];
                let text = data.strip_suffix(&[0]).unwrap_or(data);
                match String::from_utf16(text) {
                    Ok(text) if !text.contains('\0') => Ok(AppliedPolicy::Text(text)),
                    _ => Ok(AppliedPolicy::Other),
                }
            }
            ERROR_SUCCESS => Ok(AppliedPolicy::Other),
            _ => Err(format!(
                "Reading Custom User Interface for this Windows account: {}",
                io::Error::from_raw_os_error(status as i32)
            )),
        }
    }
}

#[derive(Deserialize)]
struct InstallRecord {
    format: u32,
    #[serde(default)]
    signin: bool,
    files: BTreeMap<String, String>,
}

fn regular_metadata(path: &Path) -> Result<Metadata, String> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            "Install or repair ShellWiz with ShellWiz Setup before configuring sign-in.".to_owned()
        } else {
            format!("Checking the ShellWiz installation: {error}")
        }
    })?;
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err("The ShellWiz installation path contains a link or junction.".into());
    }
    Ok(metadata)
}

fn fingerprint(path: &Path) -> Result<String, String> {
    let metadata = regular_metadata(path)?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err("The installed ShellWiz.exe is invalid. Run ShellWiz Setup.".into());
    }
    let mut file =
        File::open(path).map_err(|error| format!("Opening the installed ShellWiz.exe: {error}"))?;
    // Setup uses the same prefix and file length to record its staged file fingerprint.
    let mut hash = Sha256::new();
    hash.update(b"f");
    hash.update(metadata.len().to_le_bytes());
    let mut buffer = [0; 16_384];
    loop {
        let n = file
            .read(&mut buffer)
            .map_err(|error| format!("Reading the installed ShellWiz.exe: {error}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        installed: bool,
        policy: Result<AppliedPolicy, String>,
    }

    impl Backend for Fake {
        fn installation_root(&self) -> Result<PathBuf, String> {
            Ok(PathBuf::from(
                r"C:\Users\Test Account\AppData\Local\Programs\ShellWiz",
            ))
        }

        fn install_at(&self, root: &Path) -> Result<PathBuf, String> {
            self.installed
                .then(|| root.join(EXE))
                .ok_or_else(|| "No verified install".into())
        }

        fn read_policy(&self) -> Result<AppliedPolicy, String> {
            match &self.policy {
                Ok(AppliedPolicy::Unset) => Ok(AppliedPolicy::Unset),
                Ok(AppliedPolicy::Text(text)) => Ok(AppliedPolicy::Text(text.clone())),
                Ok(AppliedPolicy::Other) => Ok(AppliedPolicy::Other),
                Err(error) => Err(error.clone()),
            }
        }
    }

    const COMMAND: &str = r#""C:\Users\Test Account\AppData\Local\Programs\ShellWiz\ShellWiz.exe""#;

    #[test]
    fn qualified_install_offers_a_quoted_executable_without_arguments() {
        let status = status_with(&Fake {
            installed: true,
            policy: Ok(AppliedPolicy::Unset),
        });
        assert_eq!(status.policy, Ok(PolicyState::Unset));
        assert_eq!(status.policy_command().as_deref(), Some(COMMAND));
    }

    #[test]
    fn applied_shellwiz_policy_is_visible_when_the_install_is_missing() {
        for setting in [COMMAND.to_ascii_lowercase(), format!("{COMMAND} --desktop")] {
            let status = status_with(&Fake {
                installed: false,
                policy: Ok(AppliedPolicy::Text(setting)),
            });
            assert_eq!(status.policy, Ok(PolicyState::ShellWiz));
            assert!(status.install.is_err());
            assert!(status.policy_command().is_none());
        }
    }

    #[test]
    fn other_or_unreadable_policy_suppresses_setup() {
        for policy in [
            Ok(AppliedPolicy::Text(r"D:\Portable\ShellWiz.exe".into())),
            Ok(AppliedPolicy::Other),
            Err("Access denied".into()),
        ] {
            let status = status_with(&Fake {
                installed: true,
                policy,
            });
            assert!(status.install.is_ok());
            assert!(!matches!(
                status.policy,
                Ok(PolicyState::Unset | PolicyState::ShellWiz)
            ));
            assert!(status.policy_command().is_none());
        }
    }

    #[test]
    fn legacy_manifest_defaults_to_ineligible() {
        let record: InstallRecord = serde_json::from_str(r#"{"format":1,"files":{}}"#).unwrap();
        assert!(!record.signin);
    }
}
