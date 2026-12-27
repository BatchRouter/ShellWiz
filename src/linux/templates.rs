//! The files in the person's Templates folder, and new files made from them.
use super::numbered;
use std::{
    ffi::OsStr,
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// The most files that the menu lists.
const MOST_TEMPLATES: usize = 40;
static TEMPLATES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The files in the person's Templates folder, as of the last look.
pub fn templates() -> Vec<PathBuf> {
    TEMPLATES
        .lock()
        .map(|list| list.clone())
        .unwrap_or_default()
}

/// Looked up away from the drawing, so the menu opens at once.
pub(super) fn follow_templates() {
    let home = shellwiz::native::absolute("HOME");
    let config = shellwiz::native::settings_base()
        .and_then(|folder| fs::read_to_string(folder.join("user-dirs.dirs")).ok())
        .unwrap_or_default();
    let folder = home.and_then(|home| templates_folder(&config, &home));
    let found = folder.map(|folder| files_in(&folder)).unwrap_or_default();
    if let Ok(mut list) = TEMPLATES.lock() {
        *list = found;
    }
}

/// `None` when it is the home folder itself, which means there is none.
fn templates_folder(user_dirs: &str, home: &Path) -> Option<PathBuf> {
    let named = user_dirs.lines().rev().find_map(|line| {
        let value = line.trim().strip_prefix("XDG_TEMPLATES_DIR=")?;
        let value = value.strip_prefix('"')?.strip_suffix('"')?;
        match value.strip_prefix("$HOME") {
            Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
            None => Path::new(value).is_absolute().then(|| value.into()),
        }
    });
    let folder = named.unwrap_or_else(|| home.join("Templates"));
    (folder != home).then_some(folder)
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().as_bytes();
            // Only ordinary files: a pipe would never end.
            !name.starts_with(b".") && !name.ends_with(b"~") && path.is_file()
        })
        .collect();
    files.sort_by_cached_key(|path| path.to_string_lossy().to_lowercase());
    files.truncate(MOST_TEMPLATES);
    files
}

/// Copies a template into `folder` under a free name. Never replaces a file.
pub fn from_template(template: &Path, folder: &Path) -> Result<PathBuf, String> {
    let failed = |error: std::io::Error| format!("The file could not be made: {error}");
    if !fs::metadata(template).map_err(failed)?.is_file() {
        return Err("The template is not a file.".into());
    }
    let mut source = fs::File::open(template).map_err(failed)?;
    let part = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let name = part(template.file_stem());
    let ending = template
        .extension()
        .map_or_else(String::new, |ending| format!(".{}", part(Some(ending))));
    for number in 1..1000 {
        let path = folder.join(numbered(&name, number, &ending));
        match fs::File::create_new(&path) {
            Ok(mut file) => {
                return match std::io::copy(&mut source, &mut file) {
                    Ok(_) => Ok(path),
                    Err(error) => {
                        let _ = fs::remove_file(&path);
                        Err(failed(error))
                    }
                };
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(failed(error)),
        }
    }
    Err("There are too many files with this name.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_templates_folder_is_the_persons_own() {
        let home = Path::new("/home/example");
        let found = |text| templates_folder(text, home);
        assert_eq!(found(""), Some("/home/example/Templates".into()));
        assert_eq!(
            found("XDG_TEMPLATES_DIR=\"$HOME/Vorlagen\""),
            Some("/home/example/Vorlagen".into())
        );
        assert_eq!(found("XDG_TEMPLATES_DIR=\"/srv/t\""), Some("/srv/t".into()));
        assert_eq!(found("XDG_TEMPLATES_DIR=\"$HOME/\""), None);
    }

    #[test]
    fn a_template_never_replaces_a_file() {
        let folder = std::env::temp_dir().join(format!("shellwiz-template-{}", std::process::id()));
        let (from, to) = (folder.join("from"), folder.join("to"));
        fs::create_dir_all(&from).unwrap();
        fs::create_dir_all(&to).unwrap();
        fs::write(from.join("Letter.txt"), "Dear").unwrap();
        fs::write(from.join(".hidden"), "").unwrap();
        fs::write(to.join("Letter.txt"), "mine").unwrap();
        assert_eq!(files_in(&from), [from.join("Letter.txt")]);
        let made = from_template(&from.join("Letter.txt"), &to).unwrap();
        assert_eq!(made, to.join("Letter 2.txt"));
        assert_eq!(fs::read_to_string(made).unwrap(), "Dear");
        assert_eq!(fs::read_to_string(to.join("Letter.txt")).unwrap(), "mine");
        assert!(from_template(&from.join("gone"), &to).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
