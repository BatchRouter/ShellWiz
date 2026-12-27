//! Downloads with the curl of Windows, and archives that nobody has to trust.
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Seek},
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows_sys::Win32::System::{
    SystemInformation::GetSystemDirectoryW, Threading::CREATE_NO_WINDOW,
};
use zip::ZipArchive;

const MAX_EXPANDED_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ENTRIES: usize = 4_096;

pub fn curl(url: &str, limit: u64, seconds: u32) -> Result<Command, String> {
    let mut directory = [0; 260];
    let length = unsafe { GetSystemDirectoryW(directory.as_mut_ptr(), directory.len() as u32) };
    if length == 0 || length as usize >= directory.len() {
        return Err("Windows could not locate its system directory.".into());
    }
    let curl = PathBuf::from(OsString::from_wide(&directory[..length as usize])).join("curl.exe");
    let mut command = Command::new(curl);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--globoff",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--connect-timeout",
            "10",
            "--max-time",
            &seconds.to_string(),
            "--max-filesize",
            &limit.to_string(),
            "--user-agent",
            "ShellWiz",
            "--url",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    Ok(command)
}

/// Runs a download into `to`. More than `limit` is refused.
pub fn copy(command: &mut Command, limit: u64, to: &mut impl io::Write) -> Result<u64, String> {
    let mut child = command
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start the download ({error})."))?;
    let copied = match child.stdout.take() {
        Some(output) => io::copy(&mut output.take(limit + 1), to),
        None => Err(io::Error::other("no output")),
    };
    match copied {
        Ok(size) if size <= limit => {
            if child.wait().is_ok_and(|status| status.success()) {
                Ok(size)
            } else {
                Err("The download failed.".into())
            }
        }
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            Err("The download failed or is larger than allowed.".into())
        }
    }
}

pub fn sha256(mut reader: impl Read) -> io::Result<[u8; 32]> {
    let mut digest = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    loop {
        match reader.read(&mut buffer)? {
            0 => return Ok(digest.finalize().into()),
            read => digest.update(&buffer[..read]),
        }
    }
}

/// Unpacks into an empty folder and names every file.
pub fn unpack(
    input: impl Read + Seek,
    root: &Path,
    mut found: impl FnMut(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let mut archive =
        ZipArchive::new(input).map_err(|error| format!("Invalid ZIP archive ({error})."))?;
    if archive.is_empty() || archive.len() > MAX_ENTRIES {
        return Err("The ZIP entry count is outside the supported range.".into());
    }
    if archive.has_duplicate_names() {
        return Err("The ZIP contains repeated paths.".into());
    }
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| format!("Could not read a ZIP entry ({error})."))?;
        let mode = entry.unix_mode().unwrap_or(0) & 0o170000;
        if entry.is_symlink() || !matches!(mode, 0 | 0o040000 | 0o100000) {
            return Err("The ZIP contains a link or special file.".into());
        }
        let directory = entry.is_dir();
        let relative = entry_path(
            &entry
                .name()
                .map_err(|e| format!("Invalid archive entry name: {e}"))?,
            directory,
        )?;
        if !seen.insert(relative.to_string_lossy().to_lowercase()) {
            return Err("The ZIP contains repeated paths.".into());
        }
        let destination = root.join(&relative);
        if directory {
            fs::create_dir_all(&destination)
                .map_err(|error| format!("Could not extract a ZIP directory ({error})."))?;
            continue;
        }
        let size = entry.size();
        total = total
            .checked_add(size)
            .filter(|bytes| *bytes <= MAX_EXPANDED_BYTES)
            .ok_or("The ZIP exceeds the supported uncompressed size.")?;
        let parent = destination
            .parent()
            .ok_or("The ZIP contains an invalid entry path.")?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not prepare a ZIP directory ({error})."))?;
        let mut file = File::create_new(&destination)
            .map_err(|error| format!("Could not extract a ZIP file ({error})."))?;
        let copied = io::copy(&mut entry.take(size + 1), &mut file)
            .map_err(|error| format!("Could not read verified ZIP contents ({error})."))?;
        if copied != size {
            return Err("A ZIP entry did not match its declared size.".into());
        }
        found(&relative)?;
    }
    Ok(())
}

fn entry_path(name: &str, directory: bool) -> Result<PathBuf, String> {
    let name = if directory {
        name.trim_end_matches(['/', '\\'])
    } else {
        name
    };
    let components: Vec<_> = name.split(['/', '\\']).collect();
    if components.len() > 32 || components.iter().any(|name| !safe_part(name)) {
        return Err("The ZIP contains an unsafe Windows entry path.".into());
    }
    Ok(components.into_iter().collect())
}

pub fn safe_part(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name.encode_utf16().count() > 255
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/' | '\\')
        })
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    !stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_entry_paths_reject_traversal_devices_and_streams() {
        for name in [
            "../escape",
            "folder/../../escape",
            "/absolute.exe",
            r"\\server\share",
            r"C:\escape",
            "foo:stream",
            "dir/NUL.txt",
            "COM¹.log",
            "foo. /bar",
            "folder//file",
            "./file",
            "dir/aux .txt",
            "foo\0.exe",
        ] {
            assert!(entry_path(name, false).is_err(), "{name:?}");
        }
        assert_eq!(
            entry_path("tool/bin/app.exe", false).unwrap(),
            PathBuf::from(r"tool\bin\app.exe")
        );
        assert_eq!(
            entry_path("tool/bin/", true).unwrap(),
            PathBuf::from(r"tool\bin")
        );
    }
}
