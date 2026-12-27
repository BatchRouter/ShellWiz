//! Whether this is the first start, which is when the guide opens by itself.
use std::{fs, path::Path};

/// Written when the guide has opened, so it never does so again.
const MARK: &str = "welcomed";

/// Somebody who used the program before has a file in its folder or a log.
fn first(settings: &Path, log: Option<&Path>) -> bool {
    let used = match fs::read_dir(settings) {
        Ok(mut files) => files.next().is_some(),
        // A folder that cannot be read may hold anything.
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    };
    !used && !log.is_some_and(Path::exists)
}

/// True once, on a first start. Call it before anything is written or logged.
pub fn take() -> bool {
    // Tests and pictures use an empty home. Only a release opens it unasked.
    if cfg!(debug_assertions) && std::env::var_os("SHELLWIZ_FIRST_START").is_none() {
        return false;
    }
    #[cfg(target_os = "linux")]
    if shellwiz::native::trial().is_some() {
        return false;
    }
    let Some(settings) = shellwiz::settings_dir() else {
        return false;
    };
    let folder = |name: &str, under: &str| {
        std::env::var_os(name)
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| Some(std::env::home_dir()?.join(under)))
    };
    let log = folder("XDG_STATE_HOME", ".local/state")
        .map(|state| state.join("ShellWiz").join("ShellWiz.log"));
    // Without the mark it would come back every time, so then it stays away.
    first(&settings, log.as_deref())
        && fs::create_dir_all(&settings).is_ok()
        && fs::write(settings.join(MARK), "").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_somebody_without_any_file_is_new() {
        let root = std::env::temp_dir().join(format!("first-start-{}", std::process::id()));
        let settings = root.join("settings");
        let log = root.join("log");
        assert!(first(&settings, Some(&log)));
        fs::create_dir_all(&settings).unwrap();
        assert!(first(&settings, None));
        // Somebody who updates has saved options, or at least a log.
        fs::write(&log, "").unwrap();
        assert!(!first(&settings, Some(&log)));
        for file in ["desktop.json", "desktop-icons.json", MARK] {
            fs::write(settings.join(file), "{}").unwrap();
            assert!(!first(&settings, None), "{file}");
            fs::remove_file(settings.join(file)).unwrap();
        }
        assert!(!first(&log, None));
        fs::remove_dir_all(root).unwrap();
    }
}
