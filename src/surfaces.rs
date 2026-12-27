use std::{borrow::Cow, hash::Hash};

use eframe::egui::{
    self, Align, Align2, Color32, Id, Key, Modifiers, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};
use wiz_ui::{
    Product, fonts,
    icons::{self, Icon},
    mark,
};

use crate::{
    Action, View,
    art::start_mark,
    bar_edge::Dock,
    catalog::{Entry, Kind},
    commands::Command,
    model::{Appearance, Launcher, Panel, SearchStyle},
    pages::{Choice, Page},
    tasks::Task,
};

mod search_filters;
use search_filters::Scope;
mod window_picker;
pub(crate) use window_picker::WindowPicker;
mod previews;
pub(crate) use previews::Previews;
mod app_menu;
mod badges;
#[cfg(target_os = "linux")]
pub(crate) mod drop_files;
pub(crate) mod meters;
#[cfg(target_os = "linux")]
pub(crate) mod switcher;
#[cfg(target_os = "linux")]
pub(crate) mod window_menu;
pub(crate) use app_menu::AppMenu;
mod bar;
mod bar_layout;
mod column;
mod draw;
use draw::{
    at, clipped_text, control, control_with_sense, focus_ring, hover, icon, icon_control,
    labeled_control, panel, quiet_background, rule, square, text,
};
pub(crate) mod drag;
mod entries;
use entries::{
    draw_group, entry_icon, entry_id, filewiz_named, product_named, row_background, task_icon,
};
mod moves;
mod names;
mod pins;
mod search;
#[cfg(target_os = "linux")]
pub(crate) use search::forget_recent;
#[cfg(target_os = "linux")]
pub(crate) use search::part_of_the_system;
mod slide;
use search::{Group, GroupLayout, MenuItem, menu_groups, move_selection};
mod start;
use crate::model::StartSize;
use start::body_note;
use start::size;
pub(crate) use start::size::rect as start_rect;
mod strip;
pub(crate) mod wheel;
use strip::{BarApp, app_key, bar_app, bar_apps};

fn colors() -> wiz_ui::Palette {
    wiz_ui::theme::current(Product::ShellWiz)
}
const RADIUS: f32 = 8.0;
/// The launcher in the middle of the screen.
pub const LAUNCHER_W: f32 = 680.0;
const LAUNCHER_FIELD: f32 = 62.0;
const LAUNCHER_H: f32 = 560.0;
/// From one icon of a bar of the normal height to the next.
#[cfg(test)]
const TASK_PITCH: f32 = 42.0;

pub struct Surfaces {
    pub hovered_group: Option<(String, f32)>,
    pub query: String,
    scope: Scope,
    all_apps: bool,
    selected: Option<usize>,
    focus_search: bool,
    reset_scroll: bool,
    moves: moves::Moves,
    work: search::State,
    /// The open folder, by one of its apps.
    folder: Option<std::path::PathBuf>,
    /// Whether the taskbar is off the screen.
    hider: crate::bar_hide::Hider,
    /// How long a floating taskbar was drawn last. Zero before the first time.
    length: f32,
    /// What the launcher needs for all it shows. It stays between openings.
    pub launcher_height: f32,
    /// The tray icons that are on the bar.
    pub(crate) shelf: crate::tray_apps::Shelf,
    meters: meters::Meters,
    /// The first control of the taskbar takes the keyboard when it is drawn.
    take_keys: bool,
}

impl Default for Surfaces {
    fn default() -> Self {
        Self {
            hovered_group: None,
            query: String::new(),
            scope: Scope::All,
            all_apps: false,
            selected: None,
            focus_search: true,
            reset_scroll: true,
            moves: moves::Moves::default(),
            work: Default::default(),
            folder: None,
            hider: Default::default(),
            length: 0.0,
            launcher_height: 420.0,
            shelf: Default::default(),
            meters: Default::default(),
            take_keys: false,
        }
    }
}

impl Surfaces {
    pub fn reset(&mut self) {
        *self = Self {
            launcher_height: self.launcher_height,
            hider: std::mem::take(&mut self.hider),
            length: self.length,
            shelf: std::mem::take(&mut self.shelf),
            meters: std::mem::take(&mut self.meters),
            ..Self::default()
        };
    }

    pub fn take_keys(&mut self) {
        self.take_keys = true;
    }

    /// Where the taskbar is on `screen`.
    pub fn bar_rect(&self, screen: Rect, dock: Dock) -> Rect {
        let length = if self.length > 0.0 {
            self.length
        } else {
            f32::MAX
        };
        dock.bar(screen, length)
    }

    pub fn file_query(&self) -> &str {
        if self.scope.includes(Scope::Files) && !search::searches_inside(&self.query) {
            &self.query
        } else {
            ""
        }
    }

    /// Goes on with a search that was begun somewhere else.
    #[cfg(target_os = "linux")]
    pub fn search_for(&mut self, text: String) {
        self.reset();
        self.query = text;
    }

    pub fn back_from_search(&mut self) -> bool {
        if self.work.back() || self.folder.take().is_some() {
            self.selected = None;
            self.focus_search = true;
            self.reset_scroll = true;
            return true;
        }
        if !self.query.is_empty() {
            self.query.clear();
        } else if self.all_apps {
            self.all_apps = false;
        } else {
            return false;
        }
        self.scope = Scope::All;
        self.selected = None;
        self.focus_search = true;
        self.reset_scroll = true;
        true
    }
}

#[cfg(test)]
mod tests;
