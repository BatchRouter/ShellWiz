//! Starts the apps that should be there after signing in, when no other
//! desktop's session manager does it.
use shellwiz::catalog::{
    Entry, Kind,
    desktop_entry::{self, Environment},
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// These parts of a session are the shell and the window manager themselves.
const OWN_PHASES: [&str; 4] = ["Initialization", "WindowManager", "Panel", "Desktop"];

/// The helpers of another desktop do what the shell does here.
const OTHER_HELPERS: &str = "org.gnome.SettingsDaemon.";

/// One app to start, and how long to wait before.
#[derive(Debug, PartialEq, Eq)]
struct Start {
    path: PathBuf,
    name: String,
    delay: Duration,
}

/// Starts everything once. Errors are written down and stop nothing else.
pub fn run() {
    let env = Environment::current();
    for start in found(&folders(), &env) {
        std::thread::spawn(move || {
            std::thread::sleep(start.delay);
            let entry = Entry {
                label: start.name,
                path: start.path,
                kind: Kind::App,
            };
            if let Err(error) = shellwiz::catalog::launch(&entry) {
                crate::log(&format!("At sign-in: {error}"));
            }
        });
    }
}

/// The folders of the person come first, and a file there replaces the file
/// with the same name in the system's folders.
fn folders() -> Vec<PathBuf> {
    let system = std::env::var_os("XDG_CONFIG_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/etc/xdg".into());
    shellwiz::native::settings_base()
        .into_iter()
        .chain(std::env::split_paths(&system))
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join("autostart"))
        .collect()
}

fn found(folders: &[PathBuf], env: &Environment) -> Vec<Start> {
    let mut seen = HashSet::new();
    let mut starts = Vec::new();
    for folder in folders {
        for file in fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = file.file_name();
            let path = file.path();
            let helper = name.to_string_lossy().starts_with(OTHER_HELPERS);
            let other = path.extension().is_none_or(|kind| kind != "desktop");
            if other || helper || !seen.insert(name) {
                continue;
            }
            // Small text files. A strange one is left out.
            if fs::metadata(&path).is_ok_and(|about| about.is_file() && about.len() < 1 << 18)
                && let Ok(text) = fs::read_to_string(&path)
            {
                starts.extend(wanted(&text, &path, env));
            }
        }
    }
    starts.sort_by(|a, b| a.path.cmp(&b.path));
    starts
}

/// `None` for an app that is turned off, not installed, or for another desktop.
fn wanted(text: &str, path: &Path, env: &Environment) -> Option<Start> {
    let keys = desktop_entry::keys(text);
    let raw = |key: &str| keys.get(key).copied().unwrap_or_default();
    let listed = |key: &str| {
        let mut names = raw(key).split(';');
        names.any(|name| env.desktops.iter().any(|desktop| desktop == name))
    };
    let off = raw("Hidden") == "true"
        || raw("X-GNOME-Autostart-enabled") == "false"
        || raw("Exec").is_empty()
        || listed("NotShowIn")
        || !(raw("OnlyShowIn").is_empty() || listed("OnlyShowIn"))
        || OWN_PHASES.contains(&raw("X-GNOME-Autostart-Phase"))
        || !condition(raw("AutostartCondition"));
    if off || desktop_entry::parse(text, "", path, env).is_none() {
        return None;
    }
    let delay = raw("X-GNOME-Autostart-Delay").parse().unwrap_or(0);
    Some(Start {
        path: path.to_owned(),
        name: desktop_entry::unescape(raw("Name")),
        delay: Duration::from_secs(u64::from(u32::min(delay, 600))),
    })
}

/// `if-exists` and `unless-exists` with a file below the settings folder.
/// Conditions of other desktops do not apply here.
fn condition(text: &str) -> bool {
    let mut words = text.split_whitespace();
    let there = |file: Option<&str>| {
        file.is_some_and(|file| {
            shellwiz::native::settings_base().is_some_and(|folder| folder.join(file).exists())
        })
    };
    match words.next() {
        None => true,
        Some("if-exists") => there(words.next()),
        Some("unless-exists") => !there(words.next()),
        Some(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Environment {
        Environment {
            desktops: vec!["Wiz".into()],
            locales: Vec::new(),
            path: vec!["/usr/bin".into(), "/bin".into()],
        }
    }

    fn check(extra: &str) -> Option<Start> {
        let text = format!("[Desktop Entry]\nType=Application\nName=Notes\nExec=sh\n{extra}\n");
        wanted(&text, Path::new("/x/notes.desktop"), &env())
    }

    #[test]
    fn only_apps_for_this_desktop_that_are_on_start() {
        assert_eq!(check("").unwrap().name, "Notes");
        assert_eq!(
            check("X-GNOME-Autostart-Delay=5").unwrap().delay,
            Duration::from_secs(5)
        );
        assert!(check("OnlyShowIn=GNOME;Wiz;").is_some());
        assert!(check("NoDisplay=true").is_some());
        for off in [
            "Hidden=true",
            "X-GNOME-Autostart-enabled=false",
            "OnlyShowIn=GNOME;",
            "NotShowIn=Wiz;",
            "TryExec=no-such-program",
            "X-GNOME-Autostart-Phase=WindowManager",
            "AutostartCondition=GSettings org.gnome.x y",
        ] {
            assert!(check(off).is_none(), "{off}");
        }
    }

    #[test]
    fn a_file_of_the_person_replaces_the_one_of_the_system() {
        let folder = std::env::temp_dir().join(format!("wiz-autostart-{}", std::process::id()));
        let [own, system] = ["own", "system"].map(|name| folder.join(name));
        for (place, off) in [(&own, "Hidden=true"), (&system, "")] {
            fs::create_dir_all(place).unwrap();
            let text = format!("[Desktop Entry]\nType=Application\nName=A\nExec=sh\n{off}\n");
            fs::write(place.join("a.desktop"), text).unwrap();
        }
        assert!(found(&[own, system.clone()], &env()).is_empty());
        assert_eq!(found(&[system], &env()).len(), 1);
        fs::remove_dir_all(folder).unwrap();
    }
}
