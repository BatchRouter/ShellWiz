//! Links to the settings of other desktops. Apps start those programs by name,
//! such as `gnome-control-center wifi`. In our own session a folder at the
//! front of `PATH` has the same names, and they open the right page here.
use crate::current;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs, io,
    os::unix::{fs::symlink, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
};

const CINNAMON: &[(&str, &str)] = &[
    ("accessibility", "access"),
    ("backgrounds", "desktop"),
    ("calendar", "clock"),
    ("color", "color"),
    ("default", "file_kinds"),
    ("desktop", "desktop"),
    ("display", "display"),
    ("effects", "multitasking"),
    ("fonts", "fonts"),
    ("general", "shell"),
    ("gestures", "gestures"),
    ("hotcorner", "multitasking"),
    ("keyboard", "keyboard"),
    ("mouse", "mouse"),
    ("network", "network"),
    ("nightlight", "display"),
    ("notifications", "notifications"),
    ("panel", "taskbar"),
    ("power", "power"),
    ("privacy", "privacy"),
    ("screensaver", "lock"),
    ("sound", "sound"),
    ("startup", "apps"),
    ("themes", "themes"),
    ("thunderbolt", "thunderbolt"),
    ("user", "accounts"),
    ("users", "accounts"),
    ("wacom", "tablet"),
    ("windows", "multitasking"),
    ("workspaces", "multitasking"),
];

const GNOME: &[(&str, &str)] = &[
    ("applications", "apps"),
    ("background", "desktop"),
    ("bluetooth", "bluetooth"),
    ("color", "color"),
    ("datetime", "clock"),
    ("default-apps", "file_kinds"),
    ("display", "display"),
    ("info-overview", "about"),
    ("keyboard", "keyboard"),
    ("mouse", "mouse"),
    ("multitasking", "multitasking"),
    ("network", "network"),
    ("notifications", "notifications"),
    ("online-accounts", "online"),
    ("power", "power"),
    ("printers", "printers"),
    ("privacy", "privacy"),
    ("region", "language"),
    ("sound", "sound"),
    ("system", "about"),
    ("universal-access", "access"),
    ("user-accounts", "accounts"),
    ("wacom", "tablet"),
    ("wifi", "network"),
    ("wwan", "network"),
];

const KDE: &[(&str, &str)] = &[
    ("kcm_about-distro", "about"),
    ("kcm_access", "access"),
    ("kcm_autostart", "apps"),
    ("kcm_bluetooth", "bluetooth"),
    ("kcm_clock", "clock"),
    ("kcm_colors", "themes"),
    ("kcm_componentchooser", "file_kinds"),
    ("kcm_fonts", "fonts"),
    ("kcm_kaccounts", "online"),
    ("kcm_keyboard", "keyboard"),
    ("kcm_kscreen", "display"),
    ("kcm_mouse", "mouse"),
    ("kcm_networkmanagement", "network"),
    ("kcm_notifications", "notifications"),
    ("kcm_powerdevilprofilesconfig", "power"),
    ("kcm_printer_manager", "printers"),
    ("kcm_pulseaudio", "sound"),
    ("kcm_regionandlang", "language"),
    ("kcm_screenlocker", "lock"),
    ("kcm_touchpad", "mouse"),
    ("kcm_users", "accounts"),
    ("kcm_wallpaper", "desktop"),
];

/// The programs with the names of their pages and ours.
const PROGRAMS: &[(&str, &[(&str, &str)])] = &[
    ("cinnamon-settings", CINNAMON),
    ("gnome-control-center", GNOME),
    ("systemsettings", KDE),
    ("systemsettings5", KDE),
];

/// Our page for what such a program was asked to show. A page nobody here
/// knows leads to the first one.
fn page(program: &str, arguments: &[String]) -> Option<&'static str> {
    let (_, pages) = PROGRAMS.iter().find(|(name, _)| *name == program)?;
    let asked = arguments.iter().find(|word| !word.starts_with('-'));
    let known = asked.and_then(|asked| pages.iter().find(|(name, _)| name == asked));
    Some(known.map_or("home", |(_, page)| page))
}

/// The links are in the private folder of the account and go away with it.
fn folder() -> Option<PathBuf> {
    Some(shellwiz::native::absolute("XDG_RUNTIME_DIR")?.join("shellwiz/links"))
}

fn link(folder: &Path, program: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    for (name, _) in PROGRAMS {
        let place = folder.join(name);
        if fs::read_link(&place).is_ok_and(|now| now == program) {
            continue;
        }
        match fs::remove_file(&place) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => symlink(program, place)?,
        }
    }
    Ok(())
}

fn first_in(path: &OsStr, folder: &Path) -> Option<OsString> {
    let others = env::split_paths(path).filter(|other| other != folder);
    env::join_paths([folder.to_owned()].into_iter().chain(others)).ok()
}

/// `PATH` for our own session, with the links in front.
pub fn path(program: &Path) -> Option<OsString> {
    let folder = folder()?;
    if let Err(error) = link(&folder, program) {
        crate::log(&format!("Links to old settings: {error}"));
        return None;
    }
    first_in(&env::var_os("PATH")?, &folder)
}

/// Whether this process was started as one of those programs. Then it opens
/// the page, or becomes the real program while no taskbar runs.
pub fn follow() -> Option<Result<(), String>> {
    let mut words = env::args_os();
    let name = PathBuf::from(words.next()?);
    let name = name.file_name()?.to_str()?;
    let arguments: Vec<_> = words.map(|word| word.to_string_lossy().into()).collect();
    let page = page(name, &arguments)?;
    let asked = current::remote(&["--settings".into(), page.into()]);
    Some(asked.map_err(|reason| real(name).map_or(reason, |error| error.to_string())))
}

/// The program of that name which is not one of our links.
pub fn program(name: &str) -> Option<PathBuf> {
    let ours = folder();
    env::split_paths(&env::var_os("PATH")?)
        .filter(|folder| Some(folder) != ours.as_ref())
        .map(|folder| folder.join(name))
        .find(|program| program.is_file())
}

/// Turns this process into the real program. Returns only when there is none
/// or it does not start.
fn real(name: &str) -> Option<io::Error> {
    let mut real = Command::new(program(name)?);
    Some(real.args(env::args_os().skip(1)).exec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(line: &str) -> Option<&'static str> {
        let mut words = line.split(' ').map(str::to_owned);
        let program = words.next().unwrap();
        page(&program, &words.collect::<Vec<_>>())
    }

    #[test]
    fn old_names_lead_to_our_pages() {
        assert_eq!(asked("cinnamon-settings display"), Some("display"));
        assert_eq!(asked("cinnamon-settings backgrounds -t 1"), Some("desktop"));
        assert_eq!(asked("gnome-control-center wifi"), Some("network"));
        assert_eq!(asked("gnome-control-center"), Some("home"));
        assert_eq!(asked("gnome-control-center -v sound"), Some("sound"));
        assert_eq!(asked("systemsettings kcm_unknown"), Some("home"));
        assert_eq!(asked("shellwiz --session"), None);
    }

    #[test]
    fn every_link_has_a_page() {
        for (program, pages) in PROGRAMS {
            for (name, page) in *pages {
                let known = crate::pages::code(page).is_some();
                assert!(known, "{program} {name} leads to {page}");
            }
        }
    }

    #[test]
    fn links_are_made_again_for_another_copy() {
        let folder = env::temp_dir().join(format!("shellwiz-links-{}", std::process::id()));
        for program in ["/one/shellwiz", "/one/shellwiz", "/two/shellwiz"] {
            link(&folder, Path::new(program)).unwrap();
            for (name, _) in PROGRAMS {
                assert_eq!(
                    fs::read_link(folder.join(name)).unwrap(),
                    Path::new(program)
                );
            }
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_folder_is_in_front_once() {
        let folder = Path::new("/run/links");
        let path = first_in(OsStr::new("/usr/bin:/run/links:/bin"), folder).unwrap();
        assert_eq!(path, "/run/links:/usr/bin:/bin");
    }
}
