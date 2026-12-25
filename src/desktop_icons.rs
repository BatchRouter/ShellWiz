//! Files, folder shortcuts, drives and the trash on the desktop.
#[path = "linux/desktop_icons.rs"]
mod native;

use crate::{
    Action,
    catalog::{Entry, Kind},
    center::Job,
    model::Model,
    sunset::{self, NativeIcon},
};
use eframe::egui::{
    self, Align, Color32, FontId, Key, Modifiers, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, text::LayoutJob, vec2,
};
use filewiz::{
    file_ops::{self, Operation},
    files::{ClipboardKey, clipboard_key, properties::Properties},
};
use native::{Item, Origin, Shown, Watcher};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use wiz_ui::{
    Icon, Product,
    fonts::{self, LABEL, font},
};

#[path = "desktop_icons/actions.rs"]
mod actions;
#[path = "desktop_icons/draw.rs"]
mod draw;
#[path = "desktop_icons/grid.rs"]
mod grid;
#[path = "desktop_icons/input.rs"]
mod input;
#[path = "desktop_icons/leaving.rs"]
mod leaving;
use grid::*;
use input::*;
pub use leaving::{catch_signals, when_asked};

const CELL: Vec2 = vec2(106., 104.);
const ICON: f32 = 48.;
const MARGIN: f32 = 12.;
const DOUBLE_CLICK: Duration = Duration::from_millis(450);
type Cell = (u16, u16);

fn colors() -> wiz_ui::Palette {
    wiz_ui::theme::current(Product::ShellWiz)
}

/// Something that needs a yes first.
enum Question {
    Trust(Entry),
    EmptyTrash,
}

struct Rename {
    key: String,
    path: PathBuf,
    text: String,
    started: bool,
}

/// What the person did in one frame.
enum Act {
    Open(Item),
    OpenWith(PathBuf, PathBuf),
    Rename(Item),
    Trash,
    Copy(bool),
    Paste(PathBuf),
    NewFolder,
    NewFile,
    Properties(PathBuf),
    Eject(PathBuf),
    Ask(Question),
    Arrange,
    Terminal,
    Go(Action),
}

type Outcome = (Result<String, String>, Option<String>);

#[derive(Default)]
pub struct Icons {
    watcher: Option<Watcher>,
    shown: Option<Shown>,
    items: Vec<Item>,
    art: HashMap<String, (Arc<egui::ColorImage>, NativeIcon)>,
    /// Where the person put things. An icon without a free place is not here.
    cells: HashMap<String, Cell>,
    selected: HashSet<String>,
    /// Parts of the desktop that widgets use.
    pub taken: Vec<Rect>,
    /// The last click. egui also counts two quick clicks on different icons.
    clicked: Option<(String, Instant)>,
    band: Option<Pos2>,
    drag: Option<Pos2>,
    rename: Option<Rename>,
    /// A new item with this name gets its name field as soon as it shows up.
    name_next: Option<String>,
    work: Job<Outcome>,
    copying: filewiz::Card,
    apps: Job<(String, Vec<Entry>)>,
    known_apps: HashMap<String, Vec<Entry>>,
    status: Option<(String, Instant)>,
    properties: Option<Properties>,
    question: Option<Question>,
}

impl Icons {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        model: &Model,
        window: isize,
    ) -> Option<Action> {
        self.update(ui, model);
        // Enter in a name field is not a key for the desktop.
        let typing = self.rename.is_some();
        let grid = Grid::new(area, &self.taken);
        let keys: Vec<_> = self.items.iter().map(Item::key).collect();
        let (places, added) = arrange(&keys, &mut self.cells, &grid);
        if added {
            self.save();
        }
        let mut acts = Vec::new();
        let ground = ui.interact(area, ui.id().with("ground"), Sense::click_and_drag());
        self.ground(ui, &ground, &grid, &places, &mut acts);
        let sunset = model.appearance.sunset_icons;
        let pointer = ui.input(|input| input.pointer.latest_pos());
        for (index, &place) in places.iter().enumerate() {
            self.icon(ui, index, grid.rect(place), sunset, &mut acts);
        }
        self.drop_items(ui, &grid, &places, pointer, sunset);
        if !typing {
            self.keys(ui, &grid, &places, &mut acts);
        }
        self.dropped_files(ui, area, window);
        if self.work.busy() && self.copying.visible(ui.ctx()) {
            self.copying.show_window(ui.ctx());
        }
        self.ask(ui, &mut acts);
        if let Some(properties) = &mut self.properties
            && !properties.show(ui.ctx())
        {
            self.properties = None;
        }
        let mut action = None;
        for act in acts {
            action = self.act(ui, act, window).or(action);
        }
        self.toast(ui, area, model);
        action
    }

    fn update(&mut self, ui: &Ui, model: &Model) {
        if self.watcher.is_none() {
            self.watcher = Some(Watcher::start(ui.ctx()));
            self.cells = native::positions();
        }
        let shown = Shown {
            files: model.appearance.desktop_files,
            shortcuts: model.appearance.desktop_shortcuts,
            system_icons: !model.appearance.sunset_icons,
        };
        let watcher = self.watcher.as_ref().unwrap();
        if self.shown.replace(shown) != Some(shown) {
            watcher.show(shown);
        }
        if let Some(items) = watcher.items.try_iter().last() {
            self.items = items;
            let keys: HashSet<_> = self.items.iter().map(Item::key).collect();
            self.selected.retain(|key| keys.contains(key));
            self.art.retain(|key, _| keys.contains(key));
            if self
                .rename
                .as_ref()
                .is_some_and(|rename| !keys.contains(&rename.key))
            {
                self.rename = None;
            }
            for item in &self.items {
                let key = item.key();
                let Some(icon) = &item.icon else {
                    self.art.remove(&key);
                    continue;
                };
                if self
                    .art
                    .get(&key)
                    .is_none_or(|(known, _)| !Arc::ptr_eq(known, icon))
                {
                    self.art
                        .insert(key, (icon.clone(), NativeIcon::new(icon.clone())));
                }
            }
        }
        if let Some(name) = &self.name_next
            && let Some(item) = self.items.iter().find(|item| item.key() == *name).cloned()
        {
            self.name_next = None;
            self.start_rename(&item);
        }
        if let Some((result, name)) = self.work.finished() {
            match result {
                Ok(_) => self.name_next = name.or(self.name_next.take()),
                Err(error) => self.tell(error),
            }
        }
        if let Some((mime, apps)) = self.apps.finished() {
            self.known_apps.insert(mime, apps);
        }
    }

    fn tell(&mut self, text: impl Into<String>) {
        self.status = Some((text.into(), Instant::now() + leaving::READING));
    }

    fn save(&self) {
        if let Err(error) = native::save_positions(&self.cells) {
            crate::log(&format!("Places of the desktop icons: {error}"));
        }
    }
}

#[cfg(test)]
#[path = "desktop_icons/tests.rs"]
mod tests;
