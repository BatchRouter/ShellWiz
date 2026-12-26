//! What may go. Only what is named here is looked at.
use super::{
    DAY, Places, Running,
    fsx::{Folder, Stat},
    trash,
};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// A file that changed more recently than this stays.
pub const YOUNG: i64 = 7 * DAY;
const OLD_LOG: i64 = 30 * DAY;
const DEPTH: u32 = 24;
/// A group stops here, so that the list cannot fill the memory.
const MOST: usize = 500_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pictures,
    Browser(&'static str),
    Apps,
    Trash,
    Logs,
}

impl Kind {
    pub fn title(self) -> String {
        match self {
            Self::Pictures => "Small preview pictures of files".into(),
            Self::Browser(name) => format!("Copies of web pages kept by {name}"),
            Self::Apps => "Copies kept by other apps".into(),
            Self::Trash => "In the Trash for more than 30 days".into(),
            Self::Logs => "Old logs of apps".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    /// Where it is, from the folder of the person.
    pub path: PathBuf,
    /// Where it was, for a thing in the Trash. Otherwise the same.
    pub shown: PathBuf,
    pub size: u64,
    pub files: u64,
    /// Seconds since 1970 of the last change, or of the throwing away.
    pub since: i64,
    pub stat: Stat,
    /// Programs that must not run while it is moved.
    pub programs: &'static [&'static str],
}

#[derive(Debug)]
pub struct Group {
    pub kind: Kind,
    /// The largest first.
    pub items: Vec<Item>,
    /// The apps to close before their files are offered.
    pub close: Vec<&'static str>,
    /// Added up once, because a list can be very long.
    pub files: u64,
    pub bytes: u64,
}

pub struct Browser {
    pub name: &'static str,
    /// Comm and program names. Chromium also calls itself `chrome`.
    pub programs: &'static [&'static str],
    /// Folders that hold one folder for each profile, from the home folder.
    pub cache: &'static [&'static str],
    pub config: &'static [&'static str],
    pub elsewhere: &'static [&'static str],
}

pub const BROWSERS: &[Browser] = &[
    Browser {
        name: "Firefox",
        programs: &["firefox", "firefox-bin", "firefox-esr"],
        cache: &["mozilla/firefox"],
        config: &[],
        elsewhere: &[
            ".var/app/org.mozilla.firefox/cache/mozilla/firefox",
            "snap/firefox/common/.cache/mozilla/firefox",
        ],
    },
    Browser {
        name: "Chrome",
        programs: &["chrome", "google-chrome"],
        cache: &["google-chrome"],
        config: &["google-chrome"],
        elsewhere: &[
            ".var/app/com.google.Chrome/cache/google-chrome",
            ".var/app/com.google.Chrome/config/google-chrome",
        ],
    },
    Browser {
        name: "Chromium",
        programs: &["chromium", "chromium-browse", "chromium-browser", "chrome"],
        cache: &["chromium"],
        config: &["chromium"],
        elsewhere: &[
            ".var/app/org.chromium.Chromium/cache/chromium",
            ".var/app/org.chromium.Chromium/config/chromium",
            "snap/chromium/common/chromium",
        ],
    },
    Browser {
        name: "Brave",
        programs: &["brave", "brave-browser"],
        cache: &["BraveSoftware/Brave-Browser"],
        config: &["BraveSoftware/Brave-Browser"],
        elsewhere: &[
            ".var/app/com.brave.Browser/cache/BraveSoftware/Brave-Browser",
            ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser",
        ],
    },
    Browser {
        name: "Edge",
        programs: &["msedge", "microsoft-edge"],
        cache: &["microsoft-edge"],
        config: &["microsoft-edge"],
        elsewhere: &[
            ".var/app/com.microsoft.Edge/cache/microsoft-edge",
            ".var/app/com.microsoft.Edge/config/microsoft-edge",
        ],
    },
];

/// Folders in the cache folder that are made again by themselves, with the
/// programs that must not run meanwhile.
const APPS: &[(&str, &str, &[&str])] = &[
    ("fontconfig", "", &[]),
    ("mesa_shader_cache", "", &[]),
    ("nvidia/GLCache", "", &[]),
    ("gstreamer-1.0", "", &[]),
    ("pip", "pip", &["pip", "pip3"]),
    ("go-build", "Go", &["go"]),
];

/// The only folders of a browser profile that may lose files. Each holds
/// nothing but copies of what is on the web.
const COPIES: &[&str] = &["Cache", "Code Cache", "GPUCache"];

fn is_profile(browser: &str, name: &str) -> bool {
    browser == "Firefox"
        || matches!(name, "Default" | "Guest Profile" | "System Profile")
        || name
            .strip_prefix("Profile ")
            .is_some_and(|number| number.parse::<u32>().is_ok())
}

/// `name.log`, `name.log.1`, `name.log.2.gz` or `name.log.old`. A number alone
/// is how databases name their journals, which are not logs of this kind.
pub fn is_log(name: &OsStr) -> bool {
    let Some(mut name) = name.to_str() else {
        return false;
    };
    name = name.strip_suffix(".gz").unwrap_or(name);
    name = name.strip_suffix(".old").unwrap_or(name);
    name = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-');
    name.strip_suffix(".log")
        .is_some_and(|stem| stem.chars().any(|c| !c.is_ascii_digit()))
}

/// What a walk takes along.
struct Walk<'a> {
    running: &'a Running,
    /// Files must have been left alone since then.
    before: i64,
    wanted: fn(&OsStr) -> bool,
    /// A database keeps its journal in files that look like logs.
    databases_stay: bool,
    programs: &'static [&'static str],
    items: Vec<Item>,
}

impl Walk<'_> {
    /// Looks at everything below `path`, which is from the home folder.
    fn folder(&mut self, home: &Folder, path: &Path, depth: u32) {
        let Ok(folder) = home.open(path) else {
            return;
        };
        let Ok(names) = folder.names() else {
            return;
        };
        if self.databases_stay
            && names
                .iter()
                .any(|name| name == "CURRENT" || name.as_encoded_bytes().starts_with(b"MANIFEST-"))
        {
            return;
        }
        // The old block files of a browser only work all together.
        let whole = names.iter().any(|name| name == "data_0");
        let start = self.items.len();
        let mut stays = false;
        for name in names {
            let Ok(stat) = folder.stat(&name) else {
                stays = true;
                continue;
            };
            if stat.is_folder() {
                if depth < DEPTH && stat.mine() {
                    self.folder(home, &path.join(&name), depth + 1);
                }
            } else if stat.is_own_file()
                && stat.changed.0 < self.before
                && (self.wanted)(&name)
                && !self.running.open.contains(&(stat.dev, stat.ino))
                && self.items.len() < MOST
            {
                let path = path.join(&name);
                self.items.push(Item {
                    shown: path.clone(),
                    path,
                    size: stat.size,
                    files: 1,
                    since: stat.changed.0,
                    stat,
                    programs: self.programs,
                });
            } else {
                stays = true;
            }
        }
        if whole && stays {
            let own = |item: &Item| item.path.parent() == Some(path);
            let kept: Vec<_> = self
                .items
                .drain(start..)
                .filter(|item| !own(item))
                .collect();
            self.items.extend(kept);
        }
    }
}

fn walk<'a>(running: &'a Running, before: i64, wanted: fn(&OsStr) -> bool) -> Walk<'a> {
    Walk {
        running,
        before,
        wanted,
        databases_stay: false,
        programs: &[],
        items: Vec::new(),
    }
}

/// The folders of copies of one browser, from the home folder.
fn copies(home: &Folder, places: &Places, browser: &Browser) -> Vec<PathBuf> {
    let under = |base: &Option<PathBuf>, names: &'static [&str]| {
        let base = base.clone();
        names
            .iter()
            .filter_map(move |name| base.as_ref().map(|base| base.join(name)))
    };
    let firefox = browser.name == "Firefox";
    let leaves = if firefox { &["cache2"][..] } else { COPIES };
    let mut found = Vec::new();
    for base in under(&places.cache, browser.cache)
        .chain(under(&places.config, browser.config))
        .chain(browser.elsewhere.iter().map(PathBuf::from))
    {
        let Ok(profiles) = home.open(&base).and_then(|folder| folder.names()) else {
            continue;
        };
        for profile in profiles {
            if !profile
                .to_str()
                .is_some_and(|name| is_profile(browser.name, name))
            {
                continue;
            }
            for leaf in leaves {
                let path = base.join(&profile).join(leaf);
                if home.open(&path).is_ok() {
                    found.push(path);
                }
            }
        }
    }
    found
}

fn group(kind: Kind, mut items: Vec<Item>, close: Vec<&'static str>) -> Option<Group> {
    items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.shown.cmp(&b.shown)));
    (!items.is_empty() || !close.is_empty()).then(|| Group {
        files: items.iter().map(|item| item.files).sum(),
        bytes: items.iter().map(|item| item.size).sum(),
        kind,
        items,
        close,
    })
}

/// Looks for what may go. The order is the order on the page.
pub fn scan(places: &Places, now: i64, running: &Running) -> Vec<Group> {
    let Ok(home) = Folder::root(&places.home) else {
        return Vec::new();
    };
    let young = now - YOUNG;
    let mut groups = Vec::new();
    if let Some(cache) = &places.cache {
        let mut pictures = walk(running, young, |name| {
            Path::new(name)
                .extension()
                .is_some_and(|ending| ending == "png")
        });
        pictures.folder(&home, &cache.join("thumbnails"), 0);
        groups.extend(group(Kind::Pictures, pictures.items, Vec::new()));
    }
    for browser in BROWSERS {
        let folders = copies(&home, places, browser);
        if folders.is_empty() {
            continue;
        }
        let mut found = walk(running, young, |_| true);
        found.programs = browser.programs;
        let mut close = Vec::new();
        if running.any(browser.programs) {
            close.push(browser.name);
        } else {
            for path in folders {
                found.folder(&home, &path, 0);
            }
        }
        groups.extend(group(Kind::Browser(browser.name), found.items, close));
    }
    if let Some(cache) = &places.cache {
        let mut found = walk(running, young, |_| true);
        let mut close = Vec::new();
        let shaders = home
            .open(cache)
            .and_then(|folder| folder.names())
            .unwrap_or_default()
            .into_iter()
            .filter(|name| name.as_encoded_bytes().starts_with(b"qtshadercache-"))
            .map(|name| (PathBuf::from(name), "", &[][..]));
        let fixed = APPS
            .iter()
            .map(|(path, app, programs)| (PathBuf::from(path), *app, *programs));
        for (name, app, programs) in fixed.chain(shaders) {
            let path = cache.join(name);
            if home.open(&path).is_err() {
                continue;
            }
            if running.any(programs) {
                close.push(app);
            } else {
                found.programs = programs;
                found.folder(&home, &path, 0);
            }
        }
        groups.extend(group(Kind::Apps, found.items, close));
    }
    groups.extend(group(
        Kind::Trash,
        trash::old(&home, places, now),
        Vec::new(),
    ));
    if let Some(state) = &places.state {
        let mut logs = walk(running, now - OLD_LOG, is_log);
        logs.databases_stay = true;
        logs.folder(&home, state, 0);
        groups.extend(group(Kind::Logs, logs.items, Vec::new()));
    }
    groups
}
