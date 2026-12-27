use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, MoveFileExW};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath};

use shellwiz::fetched;

use super::catalog::{self, Release, Tool};

pub const MANIFEST_NAME: &str = ".shellwiz-tool.json";
const INSTALL_COMPONENTS: &[&str] = &["Programs", "ShellWiz", "Tools"];
static STAGE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub struct Installed {
    pub directory: PathBuf,
    pub launch_path: Option<PathBuf>,
}

#[derive(Serialize)]
struct Manifest<'a> {
    tool_id: &'a str,
    release_tag: &'a str,
    asset_sha256: &'a str,
    launch_path: Option<&'a Path>,
}

pub fn install(tool: &Tool, release: &Release) -> Result<Installed, String> {
    catalog::validate_release(tool, release)?;
    let parent = installation_root(tool)?;
    let destination = parent.join(&release.tag);
    match fs::symlink_metadata(&destination) {
        Ok(_) => {
            return Err(format!(
                "{} {} already has an installation directory.",
                tool.name, release.tag
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "Could not check the installation directory ({error})."
            ));
        }
    }

    let stage = Stage::create(&parent)?;
    let staged = stage_release(tool, release, &stage)?;
    let manifest = Manifest {
        tool_id: tool.id,
        release_tag: &release.tag,
        asset_sha256: &release.sha256,
        launch_path: staged.launch_path.as_deref(),
    };
    let mut file = File::create_new(staged.payload.join(MANIFEST_NAME))
        .map_err(|error| format!("Could not create the installation manifest ({error})."))?;
    serde_json::to_writer_pretty(&mut file, &manifest)
        .map_err(|error| format!("Could not write the installation manifest ({error})."))?;
    file.write_all(b"\n")
        .and_then(|_| file.sync_all())
        .map_err(|error| format!("Could not commit the installation manifest ({error})."))?;
    drop(file);
    publish(&staged.payload, &destination)?;
    Ok(Installed {
        launch_path: staged.launch_path.map(|path| destination.join(path)),
        directory: destination,
    })
}

/// Exercise the production download, digest, and archive checks without publishing or launching.
pub fn verify_download(tool: &Tool, release: &Release, scratch: &Path) -> Result<(), String> {
    catalog::validate_release(tool, release)?;
    check_directory(scratch)?;
    let stage = Stage::create(scratch)?;
    stage_release(tool, release, &stage)?;
    Ok(())
}

struct Staged {
    payload: PathBuf,
    launch_path: Option<PathBuf>,
}

fn stage_release(tool: &Tool, release: &Release, stage: &Stage) -> Result<Staged, String> {
    let mut archive = File::options()
        .create_new(true)
        .read(true)
        .write(true)
        .open(stage.0.join("download.zip"))
        .map_err(|error| format!("Could not create the download file ({error})."))?;
    download(release, &mut archive)?;
    let payload = stage.0.join("payload");
    fs::create_dir(&payload)
        .map_err(|error| format!("Could not create the extraction directory ({error})."))?;
    let executables = shellwiz::catalog::desktop_executables(tool.id, &release.tag);
    let launch_path = extract(archive, &payload, executables)?;
    Ok(Staged {
        payload,
        launch_path,
    })
}

fn download(release: &Release, archive: &mut File) -> Result<(), String> {
    let mut command = fetched::curl(&release.url, release.size, 120)?;
    let size = fetched::copy(
        command.args(["--location", "--max-redirs", "4"]),
        release.size,
        archive,
    )?;
    if size != release.size {
        return Err("The release download did not match its published size.".into());
    }
    archive
        .rewind()
        .map_err(|error| format!("Could not read the downloaded archive ({error})."))?;
    verify_digest(&mut *archive, &release.sha256)?;
    archive
        .rewind()
        .map_err(|error| format!("Could not read the verified archive ({error})."))
}

fn verify_digest(reader: impl Read, expected: &str) -> Result<(), String> {
    let found = fetched::sha256(reader)
        .map_err(|error| format!("Could not hash the release archive ({error})."))?;
    let found: String = found.iter().map(|byte| format!("{byte:02x}")).collect();
    if found.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err("The download failed SHA-256 verification.".into())
    }
}

fn extract(
    input: impl Read + Seek,
    root: &Path,
    executables: &[&str],
) -> Result<Option<PathBuf>, String> {
    let mut launch_paths = vec![None; executables.len()];
    fetched::unpack(input, root, |file| {
        let known = executables.iter().position(|name| {
            file.file_name()
                .is_some_and(|found| found.eq_ignore_ascii_case(name))
        });
        match known.map(|at| launch_paths[at].replace(file.to_owned())) {
            Some(Some(_)) => {
                Err("The ZIP contains more than one matching desktop executable.".into())
            }
            _ => Ok(()),
        }
    })?;
    let launch_path = launch_paths.into_iter().flatten().next();
    if !executables.is_empty() && launch_path.is_none() {
        return Err("The verified ZIP does not contain its expected desktop executable.".into());
    }
    Ok(launch_path)
}

fn installation_root(tool: &Tool) -> Result<PathBuf, String> {
    if !catalog::TOOLS.iter().any(|known| known.id == tool.id) || !fetched::safe_part(tool.id) {
        return Err("The selected tool has an unsupported installation name.".into());
    }
    let mut current = local_app_data()?;
    check_directory(&current)?;
    for component in INSTALL_COMPONENTS.iter().copied().chain([tool.id]) {
        current.push(component);
        match fs::create_dir(&current) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(format!(
                    "Could not prepare the per-user installation directory ({error})."
                ));
            }
        }
        check_directory(&current)?;
    }
    Ok(current)
}

fn local_app_data() -> Result<PathBuf, String> {
    let mut path = null_mut();
    let status = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, null_mut(), &mut path) };
    if status < 0 || path.is_null() {
        unsafe { CoTaskMemFree(path.cast()) };
        return Err("Windows could not locate local application data.".into());
    }
    let mut len = 0;
    unsafe {
        while *path.add(len) != 0 {
            len += 1;
        }
        let folder = PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
            path, len,
        )));
        CoTaskMemFree(path.cast());
        Ok(folder)
    }
}

fn check_directory(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("The setup directory path must be absolute.".into());
    }
    let meta = fs::symlink_metadata(path)
        .map_err(|error| format!("Could not check a setup directory ({error})."))?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(
            "The setup directory must be a regular directory without a reparse point.".into(),
        );
    }
    Ok(())
}

fn publish(from: &Path, to: &Path) -> Result<(), String> {
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    // Omit MOVEFILE_REPLACE_EXISTING so a concurrent install cannot be overwritten.
    if unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), 0) } == 0 {
        return Err(format!(
            "Could not publish the installation ({}).",
            io::Error::last_os_error()
        ));
    }
    Ok(())
}

struct Stage(PathBuf);

impl Stage {
    fn create(parent: &Path) -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        for _ in 0..16 {
            let sequence = STAGE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".setup-{}-{stamp}-{sequence}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!(
                        "Could not create a private setup directory ({error})."
                    ));
                }
            }
        }
        Err("Could not create a unique setup directory.".into())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn test_zip(names: &[&str]) -> Cursor<Vec<u8>> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for &name in names {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"fixture").unwrap();
        }
        let mut result = writer.finish().unwrap();
        result.rewind().unwrap();
        result
    }

    #[test]
    fn checksum_must_match_exactly() {
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify_digest(&b"abc"[..], expected).is_ok());
        assert!(verify_digest(&b"abcd"[..], expected).is_err());
    }

    #[test]
    fn extracts_the_expected_relative_desktop_path_into_scoped_staging() {
        let stage = Stage::create(&std::env::temp_dir()).unwrap();
        let input = test_zip(&["package/app.exe", "package/README.txt"]);
        let entry = extract(input, &stage.0, &["app.exe"]).unwrap();
        assert_eq!(entry, Some(PathBuf::from(r"package\app.exe")));
        assert_eq!(
            fs::read(stage.0.join(entry.unwrap())).unwrap().as_slice(),
            b"fixture"
        );
    }

    #[test]
    fn prefers_the_short_desktop_name_and_still_extracts_the_legacy_name() {
        let stage = Stage::create(&std::env::temp_dir()).unwrap();
        let input = test_zip(&["package/apiwiz.exe", "package/awz.exe"]);
        let candidates = shellwiz::catalog::desktop_executables("apiwiz", "v0.2.0");
        let entry = extract(input, &stage.0, candidates).unwrap();
        assert_eq!(entry, Some(PathBuf::from(r"package\awz.exe")));
        assert!(stage.0.join("package/apiwiz.exe").is_file());

        let stage = Stage::create(&std::env::temp_dir()).unwrap();
        let input = test_zip(&["package/apiwiz.exe"]);
        let entry = extract(input, &stage.0, candidates).unwrap();
        assert_eq!(entry, Some(PathBuf::from(r"package\apiwiz.exe")));
    }

    #[test]
    fn taskwiz_archive_prefers_twz_and_accepts_the_long_alias() {
        let candidates = shellwiz::catalog::desktop_executables("taskwiz", "v0.1.0");
        for (contents, expected) in [
            (&["taskwiz.exe", "twz.exe", "README.md"][..], "twz.exe"),
            (&["taskwiz.exe"][..], "taskwiz.exe"),
        ] {
            let stage = Stage::create(&std::env::temp_dir()).unwrap();
            assert_eq!(
                extract(test_zip(contents), &stage.0, candidates).unwrap(),
                Some(PathBuf::from(expected))
            );
        }
        let stage = Stage::create(&std::env::temp_dir()).unwrap();
        assert!(extract(test_zip(&["README.md"]), &stage.0, candidates).is_err());
    }

    #[test]
    fn installs_an_older_terminal_package_without_a_desktop_entry() {
        let stage = Stage::create(&std::env::temp_dir()).unwrap();
        let input = test_zip(&["grepwiz.exe"]);
        let candidates = shellwiz::catalog::desktop_executables("grepwiz", "v0.1.4");
        assert_eq!(extract(input, &stage.0, candidates).unwrap(), None);
        assert!(stage.0.join("grepwiz.exe").is_file());
    }

    #[test]
    fn refuses_case_aliases_in_a_zip() {
        let stage = Stage::create(&std::env::temp_dir()).unwrap();
        let input = test_zip(&["APP.exe", "app.exe"]);
        assert!(extract(input, &stage.0, &["app.exe"]).is_err());
    }
}
