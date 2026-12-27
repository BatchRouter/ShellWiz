//! Looks for a newer release of ShellWiz and leaves it ready for the next start.
use super::{Record, State, Turn, newer, signed};
use crate::fetched;
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::Seek,
    path::Path,
};

const RELEASES: &str = "https://api.github.com/repos/BatchRouter/ShellWiz/releases?per_page=20";
const FILES: &str = "https://github.com/BatchRouter/ShellWiz/releases/download";
const ARCHIVE: &str = "ShellWiz-windows-x64.zip";
const LIST_LIMIT: u64 = 4 * 1024 * 1024;
const TEXT_LIMIT: u64 = 64 * 1024;
const ARCHIVE_LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

/// The newest version worth fetching. Previews count until there is a first
/// release that is none.
fn choose(releases: &[Release], here: &str) -> Option<String> {
    let previews = releases.iter().all(|it| it.draft || it.prerelease);
    releases
        .iter()
        .filter(|release| !release.draft && (previews || !release.prerelease))
        .filter_map(|release| release.tag_name.strip_prefix('v'))
        .filter(|version| newer(version, here))
        .reduce(|best, version| if newer(version, best) { version } else { best })
        .map(str::to_owned)
}

/// Whether a version may take the place of what is noted.
fn wanted(record: Option<&Record>, version: &str) -> bool {
    match record {
        // The way back must not be lost while setup watches.
        Some(record) if record.state == State::Trying => false,
        Some(record) if record.state == State::Kept => true,
        Some(record) => newer(version, &record.version),
        None => true,
    }
}

fn text(url: &str, limit: u64) -> Result<String, String> {
    let mut bytes = Vec::new();
    let mut command = fetched::curl(url, limit, 30)?;
    fetched::copy(
        command.args(["--location", "--max-redirs", "4"]),
        limit,
        &mut bytes,
    )?;
    String::from_utf8(bytes).map_err(|_| "The answer is no text.".into())
}

/// Fetches a newer version, when there is one. Returns its number.
pub fn look(folder: &Path, here: &str) -> Result<Option<String>, String> {
    let Some(key) = signed::KEY else {
        return Ok(None);
    };
    if !super::wanted(folder) {
        return Ok(None);
    }
    // Setup and this must not work on the same folder.
    let Some(_turn) = Turn::take() else {
        return Ok(None);
    };
    let releases: Vec<Release> = serde_json::from_str(&text(RELEASES, LIST_LIMIT)?)
        .map_err(|error| format!("The list of releases is damaged ({error})."))?;
    let Some(version) = choose(&releases, here) else {
        return Ok(None);
    };
    if !wanted(super::read(folder).as_ref(), &version) {
        return Ok(None);
    }
    let base = format!("{FILES}/v{version}");
    let sums = text(&format!("{base}/{}", signed::SUMS), TEXT_LIMIT)?;
    let signature = text(&format!("{base}/{}", signed::SIGNATURE), TEXT_LIMIT)?;
    let sum = signed::checksum(&key, &version, &sums, &signature, ARCHIVE)?;

    let problem = |error: std::io::Error| format!("Could not save the new version ({error}).");
    let place = folder.join(&version);
    let draft = folder.join("new");
    clear(folder, |name| name == "new")?;
    fs::create_dir_all(&draft).map_err(problem)?;
    let archive = folder.join("new.zip");
    let mut file = File::options()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&archive)
        .map_err(problem)?;
    let mut command = fetched::curl(&format!("{base}/{ARCHIVE}"), ARCHIVE_LIMIT, 1800)?;
    fetched::copy(
        command.args(["--location", "--max-redirs", "4"]),
        ARCHIVE_LIMIT,
        &mut file,
    )?;
    unpack(file, &sum, &draft)?;
    // Only now, so that a download that fails leaves a waiting version alone.
    clear(folder, |name| super::numbers(name).is_some())?;
    fs::rename(&draft, &place).map_err(problem)?;
    let _ = fs::remove_file(&archive);
    super::write(
        folder,
        &Record {
            version: version.clone(),
            state: State::Waiting,
        },
    )?;
    Ok(Some(version))
}

/// The same open file is checked and unpacked, so nobody can change it between.
fn unpack(mut file: File, sum: &[u8; 32], to: &Path) -> Result<(), String> {
    let problem = |error: std::io::Error| format!("Could not read the new version ({error}).");
    file.rewind().map_err(problem)?;
    if fetched::sha256(&mut file).map_err(problem)? != *sum {
        return Err("The new version is not what was signed.".into());
    }
    file.rewind().map_err(problem)?;
    fetched::unpack(file, to, |_| Ok(()))?;
    if !to.join("ShellWizSetup.exe").is_file() {
        return Err("The new version has no setup program.".into());
    }
    Ok(())
}

/// Removes the folders in ours whose names are `old`.
fn clear(folder: &Path, old: impl Fn(&str) -> bool) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let ours = name.to_str().is_some_and(&old);
        if ours && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            fs::remove_dir_all(entry.path())
                .map_err(|error| format!("Could not remove an earlier version ({error})."))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn releases(list: &[(&str, bool, bool)]) -> Vec<Release> {
        list.iter()
            .map(|&(tag, draft, prerelease)| Release {
                tag_name: tag.into(),
                draft,
                prerelease,
            })
            .collect()
    }

    #[test]
    fn the_newest_release_is_chosen_and_previews_only_before_the_first() {
        let previews = [
            ("v0.1.17", false, true),
            ("v0.1.18", false, true),
            ("v0.1.9", false, true),
        ];
        let found = |list: &[_], here| choose(&releases(list), here);
        assert_eq!(found(&previews, "0.1.16").as_deref(), Some("0.1.18"));
        assert_eq!(found(&previews, "0.1.18"), None);
        let mixed = [
            ("v0.3.0", false, true),
            ("v0.2.0", false, false),
            ("v0.9.0", true, false),
        ];
        assert_eq!(found(&mixed, "0.1.16").as_deref(), Some("0.2.0"));
        assert_eq!(
            found(&[("nightly", false, true), ("v1.0", false, true)], "0.1.16"),
            None
        );
    }

    #[test]
    fn a_broken_version_is_not_fetched_again_and_a_trial_is_left_alone() {
        let noted = |state| Record {
            version: "0.1.17".into(),
            state,
        };
        assert!(wanted(None, "0.1.17"));
        assert!(!wanted(Some(&noted(State::Broken)), "0.1.17"));
        assert!(wanted(Some(&noted(State::Broken)), "0.1.18"));
        assert!(!wanted(Some(&noted(State::Waiting)), "0.1.17"));
        assert!(!wanted(Some(&noted(State::Trying)), "0.1.18"));
    }

    #[test]
    #[ignore = "fetches a release from GitHub"]
    fn a_real_release_can_be_fetched() {
        use ed25519_dalek::{Signer, SigningKey};
        let releases: Vec<Release> =
            serde_json::from_str(&text(RELEASES, LIST_LIMIT).unwrap()).unwrap();
        let version = choose(&releases, "0.1.0").expect("a newer version");
        let base = format!("{FILES}/v{version}");
        let sums = text(&format!("{base}/{}", signed::SUMS), TEXT_LIMIT).unwrap();
        // Releases from before the key have no signature.
        let ours = SigningKey::from_bytes(&[7; 32]);
        let signature = ours.sign(format!("ShellWiz {version}\n{sums}").as_bytes());
        let signature: String = signature
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let key = ours.verifying_key().to_bytes();
        let sum = signed::checksum(&key, &version, &sums, &signature, ARCHIVE).unwrap();

        let folder = std::env::temp_dir().join(format!("shellwiz-real-{}", std::process::id()));
        let files = folder.join("files");
        fs::create_dir_all(&files).unwrap();
        let mut archive = File::options()
            .create_new(true)
            .read(true)
            .write(true)
            .open(folder.join("a.zip"))
            .unwrap();
        let url = format!("{base}/{ARCHIVE}");
        let mut command = fetched::curl(&url, ARCHIVE_LIMIT, 300).unwrap();
        command.args(["--location", "--max-redirs", "4"]);
        fetched::copy(&mut command, ARCHIVE_LIMIT, &mut archive).unwrap();
        unpack(archive, &sum, &files).unwrap();
        assert!(files.join("ShellWiz.exe").is_file());
        fs::remove_dir_all(&folder).unwrap();
        assert!(text(&format!("{base}/nothing"), TEXT_LIMIT).is_err());
    }

    #[test]
    fn only_the_signed_archive_is_unpacked() {
        let folder = std::env::temp_dir().join(format!("shellwiz-fetch-{}", std::process::id()));
        fs::create_dir_all(folder.join("0.1.2")).unwrap();
        fs::create_dir_all(folder.join("mine")).unwrap();
        clear(&folder, |name| super::super::numbers(name).is_some()).unwrap();
        assert!(!folder.join("0.1.2").exists() && folder.join("mine").exists());
        let archive = |name: &str| {
            let path = folder.join("a.zip");
            let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"setup").unwrap();
            writer.finish().unwrap();
            File::open(path).unwrap()
        };
        let sum = |file: &mut File| fetched::sha256(file).unwrap();
        let to = |name: &str| {
            let place = folder.join(name);
            fs::create_dir(&place).unwrap();
            place
        };
        let mut good = archive("ShellWizSetup.exe");
        let right = sum(&mut good);
        assert!(unpack(good, &[0; 32], &to("wrong")).is_err());
        assert!(!folder.join("wrong/ShellWizSetup.exe").exists());
        unpack(archive("ShellWizSetup.exe"), &right, &to("right")).unwrap();
        assert!(folder.join("right/ShellWizSetup.exe").is_file());
        let mut other = archive("Other.exe");
        let sum = sum(&mut other);
        assert!(unpack(other, &sum, &to("other")).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
