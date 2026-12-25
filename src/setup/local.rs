use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
};
use windows_core::{Interface, PCWSTR};
use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;
use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

pub const APPS: &[&str] = &["ShellWiz.exe", "FileWiz.exe", "KeyWiz.exe"];
const README: &str = "README.md";
const NOTICES: &str = "notices";
const PRODUCT: &str = "ShellWiz";
const MANIFEST: &str = ".shellwiz-install.json";
const SCRATCH: &str = ".shellwiz-setup";
const REPARSE_POINT: u32 = 0x400;

#[derive(Deserialize, Serialize)]
struct Manifest {
    format: u32,
    #[serde(default)]
    signin: bool,
    files: BTreeMap<String, String>,
    shortcuts: String,
}

fn describe(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}

fn metadata(path: &Path) -> Result<Option<Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_attributes() & REPARSE_POINT != 0 => Err(describe(
            path,
            "a link or junction cannot be used for setup",
        )),
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(describe(path, error)),
    }
}

fn required(path: &Path) -> Result<Metadata, String> {
    metadata(path)?.ok_or_else(|| describe(path, "required package item is missing"))
}

fn directory(path: &Path) -> Result<(), String> {
    if required(path)?.is_dir() {
        Ok(())
    } else {
        Err(describe(path, "expected a directory"))
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn move_new(from: &Path, to: &Path) -> Result<(), String> {
    let (source, destination) = (wide(from), wide(to));
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 0) } == 0 {
        let error = io::Error::last_os_error();
        Err(format!(
            "Moving {} to {}: {error}",
            from.display(),
            to.display()
        ))
    } else {
        Ok(())
    }
}

pub fn target() -> Result<PathBuf, String> {
    shellwiz::signin::installation_root()
}

fn check_signin_policy() -> Result<(), String> {
    if shellwiz::signin::current_policy()? == shellwiz::signin::PolicyState::ShellWiz {
        return Err("ShellWiz is your sign-in shell. Set Custom User Interface to Not Configured for your account and refresh policy before updating. Keep your current installation until then.".into());
    }
    Ok(())
}

pub fn install(source: &Path) -> Result<PathBuf, String> {
    check_signin_policy()?;
    let root = target()?;
    let app_data = root
        .ancestors()
        .nth(2)
        .ok_or("The local app data path is incomplete.")?;
    directory(app_data)?;
    let programs = unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None)
            .map_err(|error| format!("Finding your Start menu Programs folder: {error}"))?;
        let path = PathBuf::from(OsString::from_wide(raw.as_wide()));
        CoTaskMemFree(Some(raw.0.cast()));
        path
    };
    install_to(source, &root, &programs)?;
    Ok(root)
}

struct WorkDir {
    path: PathBuf,
    clean: bool,
}

impl WorkDir {
    fn new(path: PathBuf) -> Result<Self, String> {
        fs::create_dir(&path).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                describe(
                    &path,
                    "setup is already running or an earlier setup left files here",
                )
            } else {
                describe(&path, error)
            }
        })?;
        Ok(Self { path, clean: true })
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if self.clean {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

pub fn with_fixture<T>(
    name: &str,
    operation: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let path = std::env::temp_dir().join(format!("ShellWiz-{name}-{}-{stamp}", std::process::id()));
    let mut work = WorkDir::new(path)?;
    let result = operation(&work.path);
    let cleanup = fs::remove_dir_all(&work.path).map_err(|error| describe(&work.path, error));
    work.clean = cleanup.is_err();
    match (result, cleanup) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(cleanup)) => Err(format!("{error}\nTemporary fixture cleanup: {cleanup}")),
    }
}

fn verify_pe(path: &Path) -> Result<(), String> {
    let validate = || -> io::Result<bool> {
        let mut file = File::open(path)?;
        let mut dos = [0; 64];
        file.read_exact(&mut dos)?;
        let offset = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]);
        if dos[..2] != *b"MZ" || offset < 64 {
            return Ok(false);
        }
        file.seek(SeekFrom::Start(u64::from(offset)))?;
        let mut pe = [0; 26];
        file.read_exact(&mut pe)?;
        let flags = u16::from_le_bytes([pe[22], pe[23]]);
        Ok(pe[..4] == *b"PE\0\0"
            && pe[4..6] == [0x64, 0x86]
            && flags & 0x2002 == 0x0002
            && pe[24..26] == [0x0b, 0x02])
    };
    if validate().map_err(|error| describe(path, error))? {
        Ok(())
    } else {
        Err(describe(path, "expected an x64 Windows executable"))
    }
}

fn copy_item(source: &Path, to: &Path) -> Result<(), String> {
    let meta = required(source)?;
    if meta.is_dir() {
        fs::create_dir(to).map_err(|error| describe(to, error))?;
        for item in fs::read_dir(source).map_err(|error| describe(source, error))? {
            let item = item.map_err(|error| describe(source, error))?;
            copy_item(&item.path(), &to.join(item.file_name()))?;
        }
        return Ok(());
    }
    if !meta.is_file() {
        return Err(describe(source, "expected a regular file"));
    }
    fs::copy(source, to).map_err(|error| describe(source, error))?;
    Ok(())
}

fn fingerprint(path: &Path) -> Result<String, String> {
    fn hash_item(path: &Path, hash: &mut Sha256) -> Result<(), String> {
        let meta = required(path)?;
        if meta.is_dir() {
            let mut names = fs::read_dir(path)
                .and_then(|entries| {
                    entries
                        .map(|item| item.map(|item| item.file_name()))
                        .collect::<io::Result<Vec<_>>>()
                })
                .map_err(|error| describe(path, error))?;
            names.sort_unstable();
            hash.update(b"d");
            hash.update((names.len() as u64).to_le_bytes());
            for name in names {
                let encoded: Vec<_> = name.encode_wide().collect();
                hash.update((encoded.len() as u64).to_le_bytes());
                for unit in encoded {
                    hash.update(unit.to_le_bytes());
                }
                hash_item(&path.join(name), hash)?;
            }
        } else if meta.is_file() {
            hash.update(b"f");
            hash.update(meta.len().to_le_bytes());
            let mut file = File::open(path).map_err(|error| describe(path, error))?;
            let mut buffer = [0u8; 8192];
            loop {
                let used = file
                    .read(&mut buffer)
                    .map_err(|error| describe(path, error))?;
                if used == 0 {
                    break;
                }
                hash.update(&buffer[..used]);
            }
        } else {
            return Err(describe(path, "expected a regular file or directory"));
        }
        Ok(())
    }

    let mut hash = Sha256::new();
    hash_item(path, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn slots() -> impl Iterator<Item = &'static str> {
    APPS.iter().copied().chain([README, NOTICES])
}

fn check_package(source: &Path) -> Result<(), String> {
    directory(source)?;
    for name in APPS.iter().copied().chain([README]) {
        let path = source.join(name);
        let meta = required(&path)?;
        if !meta.is_file() || meta.len() == 0 {
            return Err(describe(&path, "expected a nonempty regular file"));
        }
        if APPS.contains(&name) {
            verify_pe(&path)?;
        }
    }
    let notices = source.join(NOTICES);
    directory(&notices)?;
    if fs::read_dir(&notices)
        .map_err(|error| describe(&notices, error))?
        .next()
        .is_none()
    {
        return Err(describe(&notices, "the package notices directory is empty"));
    }
    Ok(())
}

fn stage_package(source: &Path, stage: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut files = BTreeMap::new();
    for name in slots() {
        let staged = stage.join(name);
        copy_item(&source.join(name), &staged)?;
        if APPS.contains(&name) {
            verify_pe(&staged)?;
        }
        files.insert(name.to_owned(), fingerprint(&staged)?);
    }
    Ok(files)
}

fn read_manifest(path: &Path) -> Result<Option<Manifest>, String> {
    let Some(meta) = metadata(path)? else {
        return Ok(None);
    };
    if !meta.is_file() || meta.len() > 8192 {
        return Err(describe(path, "installation record is invalid"));
    }
    let bytes = fs::read(path).map_err(|error| describe(path, error))?;
    let manifest: Manifest =
        serde_json::from_slice(&bytes).map_err(|error| describe(path, error))?;
    if manifest.format != 1
        || manifest.files.len() != slots().count()
        || !slots().all(|name| manifest.files.contains_key(name))
    {
        return Err(describe(
            path,
            "installation record is unknown or incomplete",
        ));
    }
    Ok(Some(manifest))
}

fn check_owned(path: &Path, expected: Option<&String>) -> Result<bool, String> {
    if metadata(path)?.is_none() {
        return Ok(false);
    }
    if let Some(expected) = expected
        && &fingerprint(path)? == expected
    {
        return Ok(true);
    }
    Err(describe(
        path,
        "already exists and does not match the previous ShellWiz install",
    ))
}

struct Com;

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn create_shortcuts(staged: &Path, root: &Path) -> Result<(), String> {
    fs::create_dir(staged).map_err(|error| describe(staged, error))?;
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|error| format!("Preparing Start menu shortcuts: {error}"))?;
    let _com = Com;
    let working = wide(root);
    for name in APPS {
        let label = name.trim_end_matches(".exe");
        let destination = staged.join(format!("{label}.lnk"));
        let path = wide(&root.join(name));
        let save_path = wide(&destination);
        let description: Vec<_> = label.encode_utf16().chain([0]).collect();
        let result = || -> Result<(), String> {
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("Create link: {e}"))?;
                link.SetPath(PCWSTR(path.as_ptr()))
                    .map_err(|e| format!("Set target: {e}"))?;
                link.SetWorkingDirectory(PCWSTR(working.as_ptr()))
                    .map_err(|e| format!("Set working folder: {e}"))?;
                link.SetDescription(PCWSTR(description.as_ptr()))
                    .map_err(|e| format!("Set label: {e}"))?;
                let file: IPersistFile = link
                    .cast()
                    .map_err(|e| format!("Get link persistence: {e}"))?;
                file.Save(PCWSTR(save_path.as_ptr()), true)
                    .map_err(|e| format!("Save shortcut: {e}"))
            }
        };
        result().map_err(|error| describe(&destination, error))?;
    }
    Ok(())
}

struct Change {
    source: PathBuf,
    target: PathBuf,
    backup: Option<PathBuf>,
    published: bool,
}

#[derive(Default)]
struct Publish(Vec<Change>);

impl Publish {
    fn replace(
        &mut self,
        source: PathBuf,
        target: PathBuf,
        backup: Option<PathBuf>,
    ) -> Result<(), String> {
        if let Some(backup) = &backup {
            move_new(&target, backup)?;
        }
        self.0.push(Change {
            source,
            target,
            backup,
            published: false,
        });
        let change = self.0.last_mut().expect("published change was just queued");
        move_new(&change.source, &change.target)?;
        change.published = true;
        Ok(())
    }

    fn rollback(self) -> Vec<String> {
        let mut errors = Vec::new();
        for change in self.0.into_iter().rev() {
            if change.published
                && let Err(error) = move_new(&change.target, &change.source)
            {
                errors.push(error);
                continue;
            }
            if let Some(backup) = change.backup
                && let Err(error) = move_new(&backup, &change.target)
            {
                errors.push(error);
            }
        }
        errors
    }
}

/// Windows lets a running program be moved aside but not deleted. The files
/// left behind would stop every later update.
fn check_closed(root: &Path) -> Result<(), String> {
    for name in APPS {
        if let Err(error) = fs::OpenOptions::new().write(true).open(root.join(name))
            && error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32)
        {
            let label = name.trim_end_matches(".exe");
            return Err(format!("Close {label} first, then run Setup again."));
        }
    }
    Ok(())
}

fn install_to(source: &Path, root: &Path, programs: &Path) -> Result<(), String> {
    check_package(source)?;
    let root_parent = root
        .parent()
        .ok_or("The ShellWiz install folder needs a parent folder.")?;
    fs::create_dir_all(root_parent).map_err(|error| describe(root_parent, error))?;
    directory(root_parent)?;
    fs::create_dir_all(root).map_err(|error| describe(root, error))?;
    directory(root)?;
    directory(programs)?;
    check_closed(root)?;
    let mut work = WorkDir::new(root.join(SCRATCH))?;
    let mut link_work = WorkDir::new(programs.join(SCRATCH))?;
    let record = root.join(MANIFEST);
    let previous = read_manifest(&record)?;
    let links = programs.join(PRODUCT);
    let old_shortcuts = check_owned(&links, previous.as_ref().map(|old| &old.shortcuts))?;
    let old_files = slots()
        .map(|name| {
            check_owned(
                &root.join(name),
                previous.as_ref().and_then(|old| old.files.get(name)),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;

    let stage = work.path.join("new");
    let backups = work.path.join("previous");
    for dir in [&stage, &backups] {
        fs::create_dir(dir).map_err(|error| describe(dir, error))?;
    }
    let files = stage_package(source, &stage)?;
    if target().as_deref() == Ok(root) {
        check_signin_policy()?;
    }
    let mut transaction = Publish::default();
    let result = (|| {
        for (name, occupied) in slots().zip(old_files) {
            transaction.replace(
                stage.join(name),
                root.join(name),
                occupied.then(|| backups.join(name)),
            )?;
        }
        let staged_links = link_work.path.join("new");
        create_shortcuts(&staged_links, root)?;
        let shortcuts = fingerprint(&staged_links)?;
        transaction.replace(
            staged_links,
            links,
            old_shortcuts.then(|| link_work.path.join("previous")),
        )?;

        let manifest = Manifest {
            format: 1,
            signin: true,
            files,
            shortcuts,
        };
        let bytes = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
        let staged_record = stage.join(MANIFEST);
        fs::write(&staged_record, bytes).map_err(|error| describe(&staged_record, error))?;
        transaction.replace(
            staged_record,
            record,
            previous.is_some().then(|| backups.join(MANIFEST)),
        )
    })();
    if let Err(error) = result {
        let rollback = transaction.rollback();
        if !rollback.is_empty() {
            work.clean = false;
            link_work.clean = false;
            return Err(format!(
                "{error}\nRollback was incomplete. Recovery files remain in {} and {}.\n{}",
                work.path.display(),
                link_work.path.display(),
                rollback.join("\n")
            ));
        }
        return Err(error);
    }
    Ok(())
}

pub fn verify() -> Result<(), String> {
    with_fixture("setup-check", |fixture| {
        let (source, root, programs) = (
            fixture.join("package"),
            fixture.join("install"),
            fixture.join("Start Menu"),
        );
        for path in [&source, &root, &programs] {
            fs::create_dir(path).map_err(|error| describe(path, error))?;
        }
        let exe = fs::read(std::env::current_exe().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let write = |path: &Path, bytes: &[u8]| {
            fs::write(path, bytes).map_err(|error| describe(path, error))
        };
        for name in APPS {
            write(&source.join(name), &exe)?;
        }
        write(&source.join(README), b"fixture one")?;
        let notices = source.join(NOTICES);
        fs::create_dir(&notices).map_err(|error| describe(&notices, error))?;
        write(&notices.join("LICENSE.txt"), b"fixture notice")?;
        let tools = root.join("Tools");
        fs::create_dir(&tools).map_err(|error| describe(&tools, error))?;
        write(&tools.join("keep.txt"), b"existing tool")?;
        install_to(&source, &root, &programs)?;
        if shellwiz::signin::verify_installation(&root)? != root.join("ShellWiz.exe") {
            return Err("The Setup fixture could not verify the sign-in target.".into());
        }
        write(&source.join(README), b"fixture two")?;
        install_to(&source, &root, &programs)?;
        let read = |path: &Path| fs::read(path).map_err(|error| describe(path, error));
        if read(&root.join(README))? != b"fixture two"
            || read(&tools.join("keep.txt"))? != b"existing tool"
            || !programs.join(PRODUCT).join("ShellWiz.lnk").is_file()
        {
            return Err(
                "The setup fixture did not publish the package and preserve existing tools.".into(),
            );
        }

        let pkg_exe = source.join("FileWiz.exe");
        let target = root.join("ShellWiz.exe");
        write(&target, b"tampered shell")?;
        if shellwiz::signin::verify_installation(&root).is_ok() {
            return Err("The Setup fixture accepted a changed sign-in target.".into());
        }
        write(&target, &exe)?;
        write(&pkg_exe, b"invalid package")?;
        if install_to(&source, &root, &programs).is_ok() || read(&root.join("FileWiz.exe"))? != exe
        {
            return Err(
                "Setup did not preserve the previous executable after validation failed.".into(),
            );
        }
        write(&pkg_exe, &exe)?;
        write(&root.join("KeyWiz.exe"), b"outside setup")?;
        if install_to(&source, &root, &programs).is_ok()
            || read(&root.join("KeyWiz.exe"))? != b"outside setup"
        {
            return Err("Setup accepted an unrelated application collision in the fixture.".into());
        }

        let first = fixture.join("rollback-first");
        let second = fixture.join("rollback-second");
        let backup = fixture.join("rollback-backup");
        write(&first, b"previous")?;
        write(&second, b"staged")?;
        let mut transaction = Publish::default();
        transaction.replace(second, first.clone(), Some(backup))?;
        if transaction
            .replace(fixture.join("missing"), fixture.join("unused"), None)
            .is_ok()
            || !transaction.rollback().is_empty()
            || read(&first)? != b"previous"
        {
            return Err(
                "Setup did not restore the previous file after an interrupted publish.".into(),
            );
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    #[test]
    fn a_program_in_use_stops_setup_before_anything_moves() {
        with_fixture("in-use", |fixture| {
            let (source, root, programs) = (
                fixture.join("package"),
                fixture.join("install"),
                fixture.join("Start Menu"),
            );
            for path in [&source, &source.join(NOTICES), &root, &programs] {
                fs::create_dir(path).map_err(|error| describe(path, error))?;
            }
            let exe = std::env::current_exe().map_err(|error| error.to_string())?;
            for name in APPS {
                fs::copy(&exe, source.join(name)).map_err(|error| error.to_string())?;
            }
            for path in [
                source.join(README),
                source.join(NOTICES).join("LICENSE.txt"),
            ] {
                fs::write(path, b"fixture").map_err(|error| error.to_string())?;
            }
            let installed = root.join("ShellWiz.exe");
            fs::write(&installed, b"old").map_err(|error| error.to_string())?;
            // Others may only read, as with a program that is running.
            let _held = fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&installed)
                .map_err(|error| error.to_string())?;
            let refused = install_to(&source, &root, &programs);
            assert!(refused.is_err_and(|error| error.starts_with("Close ShellWiz")));
            assert!(!root.join(SCRATCH).exists());
            Ok(())
        })
        .unwrap();
    }
}
