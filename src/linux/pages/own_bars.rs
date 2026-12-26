//! Apps that draw their own title bar and have a setting for the usual one.
#[path = "own_bars/json.rs"]
mod json;

use crate::{cleanup::Running, control};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const FRAME: &[&str] = &["browser", "custom_chrome_frame"];
const STYLE: &[&str] = &["window.titleBarStyle"];
const IN_BAR: &str = "browser.tabs.inTitlebar";
/// Settings of a browser that is used a lot take a few megabytes.
const MOST: u64 = 64 << 20;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Chromium,
    Firefox,
    Editor,
}

struct App {
    name: &'static str,
    kind: Kind,
    programs: &'static [&'static str],
    /// Below the folder for settings, then below the home folder.
    config: &'static str,
    home: &'static [&'static str],
}

const APPS: &[App] = &[
    App {
        name: "Firefox",
        kind: Kind::Firefox,
        programs: &["firefox", "firefox-bin", "firefox-esr"],
        config: "mozilla/firefox",
        home: &[
            ".mozilla/firefox",
            ".var/app/org.mozilla.firefox/.mozilla/firefox",
            ".var/app/org.mozilla.firefox/config/mozilla/firefox",
            "snap/firefox/common/.mozilla/firefox",
        ],
    },
    App {
        name: "Chrome",
        kind: Kind::Chromium,
        programs: &["chrome", "google-chrome"],
        config: "google-chrome",
        home: &[".var/app/com.google.Chrome/config/google-chrome"],
    },
    App {
        name: "Chromium",
        kind: Kind::Chromium,
        programs: &["chromium", "chromium-browse", "chromium-browser", "chrome"],
        config: "chromium",
        home: &[
            ".var/app/org.chromium.Chromium/config/chromium",
            "snap/chromium/common/chromium",
        ],
    },
    App {
        name: "Brave",
        kind: Kind::Chromium,
        programs: &["brave", "brave-browser"],
        config: "BraveSoftware/Brave-Browser",
        home: &[".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser"],
    },
    App {
        name: "Edge",
        kind: Kind::Chromium,
        programs: &["msedge", "microsoft-edge"],
        config: "microsoft-edge",
        home: &[".var/app/com.microsoft.Edge/config/microsoft-edge"],
    },
    App {
        name: "Visual Studio Code",
        kind: Kind::Editor,
        programs: &["code"],
        config: "Code",
        home: &[".var/app/com.visualstudio.code/config/Code"],
    },
    App {
        name: "VSCodium",
        kind: Kind::Editor,
        programs: &["codium"],
        config: "VSCodium",
        home: &[".var/app/com.vscodium.codium/config/VSCodium"],
    },
    App {
        name: "Cursor",
        kind: Kind::Editor,
        programs: &["cursor"],
        config: "Cursor",
        home: &[],
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    /// Nothing is set, so it depends on the app and the desktop.
    AppDecides,
    Shared,
    Own,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub name: &'static str,
    /// `None` when its profiles differ.
    pub bar: Option<Bar>,
    pub running: bool,
    /// The app writes its settings when it closes, so it has to be closed first.
    pub close_first: bool,
}

impl App {
    /// The settings files of this app, one for each profile.
    fn files(&self, home: &Path, config: &Path) -> Vec<PathBuf> {
        let mut places = vec![config.join(self.config)];
        places.extend(self.home.iter().map(|place| home.join(place)));
        let mut files = Vec::new();
        for place in places {
            let wanted = match self.kind {
                Kind::Chromium => "Preferences",
                Kind::Firefox => "prefs.js",
                Kind::Editor => {
                    let user = place.join("User");
                    if user.is_dir() {
                        files.push(user.join("settings.json"));
                    }
                    continue;
                }
            };
            let profiles = fs::read_dir(place).into_iter().flatten().flatten();
            files.extend(
                profiles
                    .map(|profile| profile.path().join(wanted))
                    .filter(|file| file.is_file()),
            );
        }
        files.sort();
        files
    }

    /// The values that the setting of the app itself writes: for the shared
    /// bar and for its own.
    fn values(&self) -> [&'static str; 2] {
        match self.kind {
            Kind::Chromium => ["false", "true"],
            Kind::Editor => ["\"native\"", "\"custom\""],
            Kind::Firefox => ["0", "1"],
        }
    }

    /// None when the file cannot be understood.
    fn bar(&self, text: &str) -> Option<Bar> {
        let value = match self.kind {
            Kind::Chromium => json::get(text, FRAME).ok()?,
            Kind::Editor => json::get(text, STYLE).ok()?,
            Kind::Firefox => firefox(text),
        };
        let [shared, own] = self.values();
        Some(match value {
            Some(value) if value == shared => Bar::Shared,
            Some(value) if value == own => Bar::Own,
            _ => Bar::AppDecides,
        })
    }

    /// What the file says after the change.
    fn changed(&self, text: &str, bar: Bar) -> Option<String> {
        let [shared, own] = self.values();
        let value = match bar {
            Bar::AppDecides => None,
            Bar::Shared => Some(shared),
            Bar::Own => Some(own),
        };
        let json = |path, indent| match value {
            Some(value) => json::set(text, path, value, indent),
            None => json::remove(text, path),
        };
        match self.kind {
            Kind::Chromium => json(FRAME, None),
            Kind::Editor => json(STYLE, Some("    ")),
            Kind::Firefox => {
                let line = value.map(|value| format!("user_pref(\"{IN_BAR}\", {value});"));
                let lines: Vec<_> = text
                    .lines()
                    .filter(|line| preference(line).is_none_or(|(name, _)| name != IN_BAR))
                    .chain(line.as_deref())
                    .collect();
                Some(lines.join("\n") + "\n")
            }
        }
    }

    fn state(&self, files: &[PathBuf], running: &Running) -> Option<Found> {
        let texts: Vec<_> = files
            .iter()
            .filter_map(|file| read_file(file).ok())
            .collect();
        let bars: Vec<_> = texts
            .iter()
            .map(|text| self.bar(text))
            .collect::<Option<_>>()?;
        let first = *bars.first()?;
        Some(Found {
            name: self.name,
            bar: bars.iter().all(|bar| *bar == first).then_some(first),
            running: running.any(self.programs),
            close_first: self.kind != Kind::Editor,
        })
    }
}

/// `user_pref("name", value);`
fn preference(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim().strip_prefix("user_pref(\"")?;
    let (name, value) = rest.split_once('"')?;
    let value = value.trim_start().strip_prefix(',')?;
    Some((name, value.trim().strip_suffix(");")?.trim()))
}

fn firefox(text: &str) -> Option<&str> {
    text.lines()
        .filter_map(preference)
        .filter(|(name, _)| *name == IN_BAR)
        .map(|(_, value)| value)
        .next_back()
}

/// A file that is missing or empty has no settings yet.
fn read_file(path: &Path) -> io::Result<String> {
    let text = match fs::metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
        Ok(file) if !file.is_file() || file.len() > MOST => {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(_) => fs::read_to_string(path)?,
    };
    let empty = text.trim().is_empty() && path.extension().is_none_or(|kind| kind != "js");
    Ok(if empty { "{}".into() } else { text })
}

fn places() -> Option<(PathBuf, PathBuf)> {
    let home = shellwiz::native::absolute("HOME")?;
    let config =
        shellwiz::native::absolute("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    Some((home, config))
}

/// The apps on this computer that have such a setting.
pub fn read() -> Vec<Found> {
    let Some((home, config)) = places() else {
        return Vec::new();
    };
    let running = Running::now();
    APPS.iter()
        .filter_map(|app| app.state(&app.files(&home, &config), &running))
        .collect()
}

pub fn apply(name: &str, bar: Bar) -> Result<(), String> {
    let (home, config) = places().ok_or("There is no home folder.")?;
    let app = APPS
        .iter()
        .find(|app| app.name == name)
        .ok_or("This app is not known.")?;
    if app.kind != Kind::Editor && Running::now().any(app.programs) {
        return Err(format!(
            "Close {name} first. It writes its settings when it closes."
        ));
    }
    change(app, &app.files(&home, &config), bar)
}

fn change(app: &App, files: &[PathBuf], bar: Bar) -> Result<(), String> {
    let failed = || format!("The settings of {} could not be changed.", app.name);
    // Everything is worked out before the first file is written.
    let mut new = Vec::new();
    for file in files {
        let text = read_file(file).map_err(|_| failed())?;
        if app.bar(&text) != Some(bar) {
            new.push((file, app.changed(&text, bar).ok_or_else(failed)?));
        }
    }
    for (file, text) in new {
        control::save_file(file, &text).map_err(|error| {
            crate::log(&format!("Title bar of {}: {error}", app.name));
            failed()
        })?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "own_bars/tests.rs"]
mod tests;
