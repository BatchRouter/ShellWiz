//! The pages of the settings window.
//!
//! A page is one file with a `PAGE`. It is declared below and has its place in
//! the list, and the compiler warns when it is missing there. What talks to the
//! system is in its `native` module, so another system only needs its own.
mod about;
mod accessibility;
#[cfg(target_os = "linux")]
mod accounts;
#[cfg(windows)]
#[path = "pages/accounts/reading.rs"]
mod accounts;
#[cfg(any(target_os = "linux", windows))]
pub(crate) mod apps;
#[cfg(target_os = "linux")]
mod backup;
#[cfg(any(target_os = "linux", windows))]
mod bluetooth;
#[cfg(target_os = "linux")]
mod boot;
#[cfg(target_os = "linux")]
mod changes;
#[cfg(target_os = "linux")]
mod color;
#[cfg(any(target_os = "linux", windows))]
mod command_list;
mod date;
mod desktop;
#[cfg(target_os = "linux")]
pub(crate) mod disks;
mod display;
#[cfg(target_os = "linux")]
mod docks;
#[cfg(target_os = "linux")]
mod file_kinds;
#[cfg(target_os = "linux")]
mod firewall;
#[cfg(target_os = "linux")]
mod fonts;
#[cfg(target_os = "linux")]
mod gestures;
#[cfg(target_os = "linux")]
mod greeter;
#[cfg(target_os = "linux")]
mod hardware;
mod home;
mod icons;
#[cfg(target_os = "linux")]
pub(crate) mod keep;
mod keyboard;
#[cfg(any(target_os = "linux", windows))]
mod language;
#[cfg(target_os = "linux")]
pub(crate) mod lock_screen;
mod more_tools;
mod mouse;
mod multitasking;
mod network;
#[cfg(target_os = "linux")]
mod notifications;
#[cfg(target_os = "linux")]
mod online;
mod our_pictures;
pub mod page_pictures;
#[cfg(target_os = "linux")]
mod passwords;
#[cfg(target_os = "linux")]
pub(crate) mod permissions;
#[cfg(any(windows, target_os = "linux"))]
mod pointer;
mod power;
#[cfg(any(target_os = "linux", windows))]
mod printers;
#[cfg(target_os = "linux")]
mod privacy;
mod problems;
#[cfg(target_os = "linux")]
mod scanners;
mod shell;
mod shortcuts;
mod sound;
mod sounds;
#[cfg(target_os = "linux")]
mod sources;
mod storage;
#[cfg(target_os = "linux")]
mod tablet;
mod taskbar;
mod themes;
#[cfg(any(target_os = "linux", windows))]
mod updates;
#[cfg(target_os = "linux")]
mod vpn;
mod welcome;
#[cfg(windows)]
#[path = "windows/pages/window_style.rs"]
pub(crate) mod window_style;
#[cfg(target_os = "linux")]
pub use welcome::first::take as first_start;

// Parts that only some systems have inside a page.
#[cfg(target_os = "linux")]
mod background;
#[cfg(any(target_os = "linux", windows))]
mod batteries;
#[cfg(target_os = "linux")]
mod cleanup;
#[cfg(target_os = "linux")]
mod connections;
#[cfg(target_os = "linux")]
mod data_used;
#[cfg(target_os = "linux")]
mod date_time;
#[cfg(target_os = "linux")]
pub(crate) mod layouts;
#[cfg(target_os = "linux")]
mod look;
#[cfg(target_os = "linux")]
pub(crate) mod monitors;
mod night;
#[cfg(target_os = "linux")]
mod options;
#[cfg(target_os = "linux")]
mod own_bars;
#[cfg(target_os = "linux")]
pub(crate) mod shortcut_keys;
#[cfg(target_os = "linux")]
mod sound_devices;

use crate::{Action, Model, mark::Place, settings::Views};
use eframe::egui::Ui;
use std::{
    any::{Any, TypeId},
    collections::HashMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};
use wiz_ui::settings::SettingsPage;

/// What the list has to know about a page.
pub struct Page {
    /// Never changes, because shortcuts and other apps open pages by it.
    pub id: &'static str,
    pub title: &'static str,
    /// Other words that find the page.
    pub words: &'static str,
    /// Options the page draws itself, for search. Those in the tables of
    /// `options` are found without it.
    pub rows: &'static [&'static str],
    pub show: fn(&mut Ui, &mut Shown<'_>),
}

/// An option on a page, for the search in Start.
pub struct Choice {
    pub page: &'static Page,
    pub place: Place,
    /// Tells it from others with the same name.
    pub near: &'static str,
}

/// The one change this program was started for with administrator rights.
#[cfg(windows)]
pub(crate) fn as_administrator(arguments: &[String]) -> Result<(), String> {
    match arguments.split_first() {
        Some((what, rest)) if what == "startup" => apps::approve_elevated(rest),
        Some((what, rest)) if what == "printer" => printers::change_elevated(rest),
        _ => Err("This change is not known.".into()),
    }
}

/// The options this computer has. On Linux the first call only starts to look,
/// because the desktop has to be asked for each of them.
pub fn choices() -> &'static [Choice] {
    static FOUND: OnceLock<Vec<Choice>> = OnceLock::new();
    #[cfg(target_os = "linux")]
    {
        static STARTED: std::sync::Once = std::sync::Once::new();
        if !cfg!(test) {
            STARTED.call_once(|| {
                std::thread::spawn(|| {
                    let _ = FOUND.set(find());
                    crate::native::wake();
                });
            });
        }
        FOUND.get().map_or(&[], Vec::as_slice)
    }
    #[cfg(not(target_os = "linux"))]
    FOUND.get_or_init(find)
}

/// Pages for a device or service that this computer may not have.
const SOMETIMES: &[&str] = &[
    "color",
    "tablet",
    "thunderbolt",
    "boot",
    "sources",
    "scanners",
    "online",
    "windows",
];

/// Whether what a page is about is here.
pub fn present(id: &str) -> bool {
    match id {
        #[cfg(target_os = "linux")]
        "color" => color::present(),
        #[cfg(target_os = "linux")]
        "tablet" => tablet::present(),
        #[cfg(target_os = "linux")]
        "thunderbolt" => docks::present(),
        #[cfg(target_os = "linux")]
        "boot" => boot::present(),
        #[cfg(target_os = "linux")]
        "sources" => sources::present(),
        #[cfg(target_os = "linux")]
        "online" => online::present(),
        _ => true,
    }
}

type Groups = &'static [(&'static str, &'static [SettingsPage<'static>])];

/// Whether the list at the side has the page. Search finds scanners also before
/// one was found, because only that page looks for them.
fn listed(id: &str) -> bool {
    match id {
        #[cfg(target_os = "linux")]
        "scanners" => scanners::listed(),
        #[cfg(target_os = "linux")]
        "windows" => crate::machine::more_tools(),
        _ => present(id),
    }
}

/// The pages of `SOMETIMES` that were asked for, one bit for each.
static ASKED: AtomicUsize = AtomicUsize::new(0);

/// A page was asked for, so the list at the side has to have it. Whether its
/// device is here can still be unknown then, and the page says it when not.
pub fn opened(id: &str) {
    if let Some(bit) = SOMETIMES.iter().position(|other| *other == id) {
        ASKED.fetch_or(1 << bit, Ordering::Relaxed);
    }
}

/// The sidebar. Its search also knows the options, once they were found.
pub fn groups() -> Groups {
    // Each list is made once, because the sidebar borrows it for good.
    static MADE: Mutex<Vec<((usize, bool), Groups)>> = Mutex::new(Vec::new());
    let here = SOMETIMES
        .iter()
        .enumerate()
        .fold(ASKED.load(Ordering::Relaxed), |here, (bit, id)| {
            here | usize::from(listed(id)) << bit
        });
    let choices = choices();
    let key = (here, !choices.is_empty());
    let mut made = MADE.lock().unwrap_or_else(|held| held.into_inner());
    if let Some((_, groups)) = made.iter().find(|(other, _)| *other == key) {
        return groups;
    }
    let shown = |page: &SettingsPage<'static>| {
        let bit = SOMETIMES.iter().position(|id| *id == page.id);
        bit.is_none_or(|bit| here >> bit & 1 == 1)
    };
    let known = |page: &SettingsPage<'static>| {
        let own = choices.iter().filter(|choice| choice.page.id == page.id);
        let options = own.flat_map(|choice| [choice.place.title, choice.place.card]);
        let keywords: Vec<_> = page.keywords.iter().copied().chain(options).collect();
        SettingsPage {
            keywords: keywords.leak(),
            ..*page
        }
    };
    let groups = GROUPS.iter().map(|(name, pages)| {
        let pages: Vec<_> = pages.iter().filter(|page| shown(page)).map(known).collect();
        (*name, &*pages.leak())
    });
    let groups: Groups = groups.collect::<Vec<_>>().leak();
    made.push((key, groups));
    groups
}

/// The option on a page that a search most likely means. None when it is the
/// name of the page, which then opens at its top.
pub fn meant(choices: &[Choice], page: &str, query: &str) -> Option<Place> {
    let query = query.trim().to_lowercase();
    if query.chars().count() < 3 {
        return None;
    }
    let score = |choice: &Choice| {
        let title = choice.place.title.to_lowercase();
        let near = choice.place.card.to_lowercase();
        let terms = || query.split_whitespace();
        let all = terms().all(|term| title.contains(term) || near.contains(term));
        let count = terms().filter(|term| title.contains(term)).count();
        (all && count > 0).then_some((count, title.starts_with(&query)))
    };
    let mut own = choices.iter().filter(|choice| choice.page.id == page);
    if own.any(|choice| choice.page.title.to_lowercase().starts_with(&query)) {
        return None;
    }
    let mut best: Option<((usize, bool), Place)> = None;
    for choice in choices.iter().filter(|choice| choice.page.id == page) {
        if let Some(found) = score(choice)
            && best.is_none_or(|(other, _)| found > other)
        {
            best = Some((found, choice.place));
        }
    }
    best.map(|(_, place)| place)
}

fn find() -> Vec<Choice> {
    let mut all = Vec::new();
    for page in ALL {
        let drawn = page.rows.iter().map(|title| Place { card: "", title });
        #[cfg(target_os = "linux")]
        let drawn = drawn.chain(options::places(page.id));
        let places: Vec<_> = drawn.collect();
        for &place in &places {
            let same = places.iter().filter(|other| other.title == place.title);
            let near = if same.count() > 1 && !place.card.is_empty() {
                place.card
            } else {
                page.title
            };
            all.push(Choice { page, place, near });
        }
    }
    all
}

/// What a page can use while it is drawn.
pub struct Shown<'a> {
    pub id: &'static str,
    pub model: &'a mut Model,
    pub views: &'a mut Views,
    /// The height of the part that can be seen.
    pub height: f32,
    /// What the whole program should do next.
    pub action: Option<Action>,
    /// The page to change to.
    pub go: Option<&'static str>,
}

impl Shown<'_> {
    /// What a page or a part of it remembers while the window is open.
    pub fn state<T: Default + 'static>(&mut self) -> &mut T {
        self.views.pages.get()
    }

    /// The simple options of the system that belong to this page.
    #[cfg(target_os = "linux")]
    pub fn options(&mut self, ui: &mut Ui) {
        let id = self.id;
        self.state::<options::Options>().show(ui, id);
    }

    /// A page with nothing but such options. `missing` is shown without any.
    #[cfg(target_os = "linux")]
    pub fn options_page(&mut self, ui: &mut Ui, missing: &str) {
        let id = self.id;
        self.state::<options::Options>().page(ui, id, missing);
    }

    #[cfg(not(target_os = "linux"))]
    pub fn system(&mut self, ui: &mut Ui, section: crate::system_controls::Section) {
        self.views.system.show(ui, section);
    }
}

/// One value of each type that was asked for.
#[derive(Default)]
pub struct States(HashMap<TypeId, Box<dyn Any>>);

impl States {
    pub fn get<T: Default + 'static>(&mut self) -> &mut T {
        self.0
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::<T>::default())
            .downcast_mut()
            .expect("Kept under its own type")
    }
}

/// Draws a page.
pub fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    if let Some(page) = ALL.iter().find(|page| page.id == shown.id) {
        (page.show)(ui, shown);
    }
    #[cfg(target_os = "linux")]
    keep::show(ui);
}

/// The lasting name of a page, from one that may not last.
pub fn known(id: &str) -> Option<&'static str> {
    ALL.iter().find(|page| page.id == id).map(|page| page.id)
}

/// Messages between our processes that open a page.
#[cfg(target_os = "linux")]
const CODES: usize = 1000;

#[cfg(target_os = "linux")]
pub fn code(id: &str) -> Option<usize> {
    let index = ALL.iter().position(|page| page.id == id)?;
    Some(CODES + index)
}

#[cfg(target_os = "linux")]
pub fn of_code(code: usize) -> Option<&'static str> {
    ALL.get(code.checked_sub(CODES)?).map(|page| page.id)
}

macro_rules! pages {
    ($($group:literal: [$($(#[$system:meta])* $page:ident,)*],)*) => {
        const GROUPS: &[(&str, &[SettingsPage<'static>])] = &[$(
            ($group, &[$(
                $(#[$system])*
                SettingsPage {
                    id: $page::PAGE.id,
                    title: $page::PAGE.title,
                    keywords: &[$page::PAGE.words],
                },
            )*]),
        )*];

        pub static ALL: &[Page] = &[$($($(#[$system])* $page::PAGE,)*)*];
    };
}

pages! {
    "": [home,],
    "Connections": [
        network,
        #[cfg(any(target_os = "linux", windows))]
        bluetooth,
        #[cfg(target_os = "linux")]
        vpn,
        #[cfg(target_os = "linux")]
        firewall,
    ],
    "Devices": [
        display,
        sound,
        mouse,
        #[cfg(target_os = "linux")]
        gestures,
        keyboard,
        #[cfg(any(target_os = "linux", windows))]
        printers,
        #[cfg(target_os = "linux")]
        scanners,
        #[cfg(target_os = "linux")]
        color,
        #[cfg(target_os = "linux")]
        tablet,
        #[cfg(target_os = "linux")]
        docks,
    ],
    "Appearance": [
        themes,
        #[cfg(windows)]
        window_style,
        #[cfg(target_os = "linux")]
        fonts,
        desktop,
        taskbar,
        icons,
    ],
    "Apps": [
        #[cfg(any(target_os = "linux", windows))]
        apps,
        #[cfg(target_os = "linux")]
        file_kinds,
        #[cfg(target_os = "linux")]
        notifications,
        multitasking,
        shortcuts,
    ],
    "Personal": [
        #[cfg(any(target_os = "linux", windows))]
        accounts,
        #[cfg(target_os = "linux")]
        online,
        #[cfg(target_os = "linux")]
        lock_screen,
        #[cfg(target_os = "linux")]
        greeter,
        #[cfg(target_os = "linux")]
        passwords,
        #[cfg(target_os = "linux")]
        privacy,
        #[cfg(target_os = "linux")]
        permissions,
        #[cfg(any(target_os = "linux", windows))]
        language,
        date,
        accessibility,
    ],
    "System": [
        power,
        #[cfg(target_os = "linux")]
        boot,
        #[cfg(any(target_os = "linux", windows))]
        updates,
        #[cfg(target_os = "linux")]
        sources,
        storage,
        #[cfg(target_os = "linux")]
        disks,
        #[cfg(target_os = "linux")]
        hardware,
        #[cfg(target_os = "linux")]
        backup,
        #[cfg(target_os = "linux")]
        changes,
        shell,
        more_tools,
        welcome,
        problems,
        about,
    ],
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_page_has_its_own_name_and_words_to_find_it() {
        let ids: HashSet<_> = ALL.iter().map(|page| page.id).collect();
        let titles: HashSet<_> = ALL.iter().map(|page| page.title).collect();
        assert_eq!((ids.len(), titles.len()), (ALL.len(), ALL.len()));
        assert!(ALL.iter().all(|page| !page.words.trim().is_empty()));
        assert_eq!(known("sound"), Some("sound"));
        assert_eq!(known("nothing"), None);
    }

    #[test]
    fn the_options_that_search_offers_are_on_a_page() {
        fn read(folder: &std::path::Path, text: &mut String) {
            for file in std::fs::read_dir(folder).unwrap() {
                let path = file.unwrap().path();
                if path.is_dir() {
                    read(&path, text);
                } else {
                    *text += &std::fs::read_to_string(path).unwrap();
                }
            }
        }
        let mut text = String::new();
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src/pages");
        read(folder.as_ref(), &mut text);
        #[cfg(windows)]
        read(
            concat!(env!("CARGO_MANIFEST_DIR"), "/src/windows/pages").as_ref(),
            &mut text,
        );
        for page in ALL {
            for title in page.rows {
                // Once in the list, and at least once where it is drawn.
                let count = text.matches(&format!("\"{title}\"")).count();
                assert!(count > 1, "{title} on {}", page.id);
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn every_replaced_settings_window_has_a_page() {
        for (window, page) in shellwiz::catalog::REPLACED {
            assert!(known(page).is_some(), "{window}");
        }
    }

    #[test]
    fn a_search_in_settings_means_one_option() {
        let page = ALL.iter().find(|page| page.id == "mouse").unwrap();
        let choice = |card, title| Choice {
            page,
            place: Place { card, title },
            near: "",
        };
        let choices = [
            choice("Mouse", "Speed"),
            choice("Touchpad", "Speed"),
            choice("Touchpad", "Tap to click"),
        ];
        let card = |query: &str| meant(&choices, "mouse", query).map(|place| place.card);
        assert_eq!(card("speed"), Some("Mouse"));
        assert_eq!(card("touchpad speed"), Some("Touchpad"));
        // A card alone means the page, not the first thing on the card.
        assert_eq!(card("touchpad"), None);
        assert_eq!(card("sp"), None);
        assert_eq!(meant(&choices, "sound", "speed"), None);
        // The name of the page means the page, not an option that starts with it.
        let title = page.title.split_whitespace().next().unwrap();
        let wheel = [choice("", "Mouse wheel")];
        assert_eq!(meant(&wheel, "mouse", title), None);
        assert!(meant(&wheel, "mouse", "wheel").is_some());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_page_is_in_the_list_once_it_was_asked_for() {
        let has = |id: &str| {
            let mut pages = groups().iter().flat_map(|(_, pages)| pages.iter());
            pages.any(|page| page.id == id)
        };
        // Search finds this one before a scanner was found.
        assert!(present("scanners"));
        for id in ["scanners", "thunderbolt"] {
            assert!(!has(id), "{id}");
            opened(id);
            assert!(has(id), "{id}");
        }
    }

    #[test]
    fn each_type_has_one_state() {
        let mut states = States::default();
        *states.get::<u32>() = 7;
        states.get::<String>().push('a');
        assert_eq!((*states.get::<u32>(), states.0.len()), (7, 2));
        assert_eq!(states.get::<String>(), "a");
    }
}
