//! The mouse pointer as a theme in `~/.icons`, where every version of
//! libXcursor looks for it.
use super::{Kind, OURS, Rgb, Status, kind_of, name};
use crate::control::{self, Desktop};
use shellwiz_pictures::pointer::{Colors, FORMS, files};
use std::{
    collections::BTreeSet,
    fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

const KEY: &str = "cursor-theme";
const THEME: &str = "XCURSOR_THEME";
/// The one from before ours, in the settings folder.
const BEFORE: &str = "pointer-before";
/// The sizes that can be chosen, also on displays with 200 %.
const SIZES: [u32; 11] = [16, 20, 24, 28, 32, 36, 40, 48, 56, 64, 96];
/// Those that move have many pictures, so fewer sizes.
const MOVING: [u32; 4] = [24, 32, 48, 64];
const INDEX: &str = "index.theme";

fn schema() -> Option<&'static str> {
    match control::desktop() {
        Desktop::Cinnamon => Some("org.cinnamon.desktop.interface"),
        Desktop::Gnome => Some("org.gnome.desktop.interface"),
        _ => None,
    }
}

fn own_folder() -> Option<PathBuf> {
    Some(shellwiz::native::absolute("HOME")?.join(".icons"))
}

pub fn read() -> Option<Status> {
    let current = control::get(schema()?, KEY).ok()?;
    let names: BTreeSet<_> = shellwiz::catalog::data_dirs()
        .into_iter()
        .map(|folder| folder.join("icons"))
        .chain(own_folder())
        .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
        .filter(|entry| entry.path().join("cursors").is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| kind_of(name).is_none())
        .collect();
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_key(|name| name.to_lowercase());
    Some(Status {
        ours: kind_of(&current),
        others: Some((current, names)),
    })
}

pub fn choose_other(name: &str) -> Result<(), String> {
    let schema = schema().ok_or(ELSEWHERE)?;
    control::set(schema, KEY, &control::text(name))
}

const ELSEWHERE: &str = "This desktop keeps its mouse pointer somewhere else.";

pub fn choose(ours: Option<(Kind, Rgb)>) -> Result<(), String> {
    let schema = schema().ok_or(ELSEWHERE)?;
    let chosen = control::get(schema, KEY)?;
    let settings = shellwiz::settings_dir().ok_or("There is no settings folder.")?;
    let before = settings.join(BEFORE);
    let icons = own_folder().ok_or("There is no home folder.")?;
    // Programs that run may still read the one until now, and older apps in our
    // own session the one from the start.
    let first = std::env::var(THEME).unwrap_or_default();
    let Some((kind, accent)) = ours else {
        give_back(schema, &before)?;
        remove_old(&icons, &[&chosen, &first]);
        return Ok(());
    };
    let save = |error: io::Error| format!("The mouse pointer could not be saved: {error}");
    if kind_of(&chosen).is_none() {
        fs::create_dir_all(settings).map_err(save)?;
        fs::write(before, &chosen).map_err(save)?;
    }
    let name = name(kind, accent);
    let folder = icons.join(&name);
    if !folder.join(INDEX).is_file() {
        write(&folder, kind.colors(accent)).map_err(save)?;
    }
    if name != chosen {
        control::set(schema, KEY, &control::text(&name))?;
    }
    remove_old(&icons, &[&chosen, &name, &first]);
    Ok(())
}

fn give_back(schema: &str, before: &Path) -> Result<(), String> {
    match fs::read_to_string(before) {
        Ok(name) if !name.is_empty() => control::set(schema, KEY, &control::text(&name)),
        _ => control::reset(schema, KEY),
    }
}

fn write(folder: &Path, colors: Colors) -> io::Result<()> {
    let cursors = folder.join("cursors");
    fs::create_dir_all(&cursors)?;
    for &(form, names) in FORMS {
        let sizes: &[u32] = if form.moves() { &MOVING } else { &SIZES };
        let (first, others) = names.split_first().expect("a form has a name");
        fs::write(cursors.join(first), files::xcursor(form, sizes, colors))?;
        for name in others {
            match symlink(first, cursors.join(name)) {
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
                _ => {}
            }
        }
    }
    // The last file, so a folder that has it is whole.
    fs::write(
        folder.join(INDEX),
        "[Icon Theme]\nName=Wiz\nInherits=Adwaita\n",
    )
}

fn remove_old(icons: &Path, keep: &[&str]) {
    for entry in fs::read_dir(icons).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with(OURS) || kind_of(name).is_none() || keep.contains(&name) {
            continue;
        }
        // Only what `write` made, so nothing else can be lost.
        let folder = entry.path();
        for name in FORMS.iter().flat_map(|(_, names)| *names) {
            let _ = fs::remove_file(folder.join("cursors").join(name));
        }
        let _ = fs::remove_dir(folder.join("cursors"));
        let _ = fs::remove_file(folder.join(INDEX));
        let _ = fs::remove_dir(folder);
    }
}

/// What older apps in our own session read once, when they start.
pub fn session_env() -> Vec<(&'static str, String)> {
    let schema = "org.gnome.desktop.interface";
    [(THEME, KEY), ("XCURSOR_SIZE", "cursor-size")]
        .into_iter()
        .filter(|(variable, _)| std::env::var_os(variable).is_none())
        .filter_map(|(variable, key)| Some((variable, control::get(schema, key).ok()?)))
        .collect()
}

/// Puts the pointer back that was changed during a trial, which kept its
/// settings in this folder.
pub fn end_trial(settings: &Path) -> Result<(), String> {
    let before = settings.join(BEFORE);
    let Some(schema) = schema().filter(|_| before.is_file()) else {
        return Ok(());
    };
    if kind_of(&control::get(schema, KEY)?).is_some() {
        give_back(schema, &before)?;
    }
    if let (Some(icons), Ok(before)) = (own_folder(), fs::read_to_string(before)) {
        remove_old(&icons, &[&before]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_is_written_whole_and_removed_without_a_trace() {
        let icons = std::env::temp_dir().join(format!("wiz-pointer-{}", std::process::id()));
        let [old, new] = [[1, 2, 3], [4, 5, 6]].map(|accent| name(Kind::Dark, accent));
        for name in [&old, &new] {
            write(&icons.join(name), Kind::Dark.colors([1, 2, 3])).unwrap();
        }
        fs::create_dir_all(icons.join("Wiz-1234abcd")).unwrap();
        for name in ["default", "left_ptr", "size_ver", "watch"] {
            let file = fs::read(icons.join(&new).join("cursors").join(name)).unwrap();
            assert_eq!(&file[..4], b"Xcur", "{name}");
        }
        remove_old(&icons, &[&new]);
        assert!(!icons.join(old).exists());
        assert!(icons.join(new).join(INDEX).is_file());
        assert!(icons.join("Wiz-1234abcd").is_dir());
        fs::remove_dir_all(icons).unwrap();
    }
}
