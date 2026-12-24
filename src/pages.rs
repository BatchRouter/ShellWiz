//! The pages of the settings window.
//!
//! A page is one file with a `PAGE`. It is declared below and has its place in
//! the list, and the compiler warns when it is missing there. What talks to the
//! system is in its `native` module, so another system only needs its own.
mod about;
mod accessibility;
#[cfg(target_os = "linux")]
mod accounts;
#[cfg(target_os = "linux")]
mod apps;
#[cfg(target_os = "linux")]
mod backup;
#[cfg(target_os = "linux")]
mod bluetooth;
mod date;
mod desktop;
mod display;
#[cfg(target_os = "linux")]
mod firewall;
#[cfg(target_os = "linux")]
mod fonts;
#[cfg(target_os = "linux")]
mod gestures;
#[cfg(target_os = "linux")]
mod greeter;
mod home;
mod icons;
mod keyboard;
#[cfg(target_os = "linux")]
mod language;
#[cfg(target_os = "linux")]
mod lock_screen;
mod more_tools;
mod mouse;
#[cfg(target_os = "linux")]
mod multitasking;
mod network;
#[cfg(target_os = "linux")]
mod notifications;
mod power;
#[cfg(target_os = "linux")]
mod printers;
#[cfg(target_os = "linux")]
mod privacy;
mod shell;
mod shortcuts;
mod sound;
mod storage;
mod taskbar;
mod themes;
#[cfg(target_os = "linux")]
mod updates;
#[cfg(target_os = "linux")]
mod vpn;

// Parts that only some systems have inside a page.
#[cfg(target_os = "linux")]
mod background;
#[cfg(target_os = "linux")]
mod batteries;
#[cfg(target_os = "linux")]
mod connections;
#[cfg(target_os = "linux")]
mod date_time;
#[cfg(target_os = "linux")]
mod layouts;
#[cfg(target_os = "linux")]
mod look;
#[cfg(target_os = "linux")]
mod monitors;
#[cfg(target_os = "linux")]
mod options;
#[cfg(target_os = "linux")]
mod shortcut_keys;
#[cfg(target_os = "linux")]
mod sound_devices;

use crate::{Action, Model, settings::Views};
use eframe::egui::Ui;
use std::{
    any::{Any, TypeId},
    collections::HashMap,
};
use wiz_ui::settings::SettingsPage;

/// What the list has to know about a page.
pub struct Page {
    /// Never changes, because shortcuts and other apps open pages by it.
    pub id: &'static str,
    pub title: &'static str,
    /// Other words that find the page.
    pub words: &'static str,
    pub show: fn(&mut Ui, &mut Shown<'_>),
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
    #[cfg(target_os = "linux")]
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
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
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
        /// The sidebar.
        pub const GROUPS: &[(&str, &[SettingsPage<'static>])] = &[$(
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
        #[cfg(target_os = "linux")]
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
        #[cfg(target_os = "linux")]
        printers,
    ],
    "Appearance": [
        themes,
        #[cfg(target_os = "linux")]
        fonts,
        desktop,
        taskbar,
        icons,
    ],
    "Apps": [
        #[cfg(target_os = "linux")]
        apps,
        #[cfg(target_os = "linux")]
        notifications,
        #[cfg(target_os = "linux")]
        multitasking,
        shortcuts,
    ],
    "Personal": [
        #[cfg(target_os = "linux")]
        accounts,
        #[cfg(target_os = "linux")]
        lock_screen,
        #[cfg(target_os = "linux")]
        greeter,
        #[cfg(target_os = "linux")]
        privacy,
        #[cfg(target_os = "linux")]
        language,
        date,
        accessibility,
    ],
    "System": [
        power,
        #[cfg(target_os = "linux")]
        updates,
        storage,
        #[cfg(target_os = "linux")]
        backup,
        shell,
        more_tools,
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
    fn each_type_has_one_state() {
        let mut states = States::default();
        *states.get::<u32>() = 7;
        states.get::<String>().push('a');
        assert_eq!((*states.get::<u32>(), states.0.len()), (7, 2));
        assert_eq!(states.get::<String>(), "a");
    }
}
