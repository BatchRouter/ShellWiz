//! Files, folder shortcuts, drives and the trash on the desktop.
#[path = "linux/desktop_icons.rs"]
mod native;

use crate::{
    Action,
    catalog::{Entry, Kind},
    center::Job,
    displays::Display,
    model::{Appearance, IconSize, IconSort, Model},
    sunset::{self, NativeIcon},
    widgets::Screen,
};
use eframe::egui::{
    self, Align, Color32, FontId, Key, Modifiers, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, text::LayoutJob, vec2,
};
use filewiz::{
    file_ops::{self, Operation},
    files::{ClipboardKey, clipboard_key, properties::Properties},
};
use native::{DragOut, Item, Origin, Saved, Shown, Summary, Thrown, Watcher};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use wiz_ui::{
    Icon, Product,
    fonts::{LABEL, font},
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
#[path = "desktop_icons/trash_menu.rs"]
mod trash_menu;
#[path = "desktop_icons/view.rs"]
mod view;
use grid::*;
use input::*;
pub use leaving::{catch_signals, when_asked};

const MARGIN: f32 = 12.;
const DOUBLE_CLICK: Duration = Duration::from_millis(450);
type Cell = (u16, u16);

/// The way of an icon to its place.
fn travel(key: &str) -> egui::Id {
    egui::Id::new(("desktop icon", key))
}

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
    Choose(Appearance),
    Restore(Thrown),
    Terminal,
    Go(Action),
}

type Outcome = (Result<String, String>, Option<String>);

#[derive(Default)]
pub struct Icons {
    watcher: Option<Watcher>,
    shown: Option<Shown>,
    /// What lies on the desktop, and what of it is shown.
    all: Vec<Item>,
    items: Vec<Item>,
    open_stacks: HashSet<view::Pile>,
    /// The choices `items` was made from.
    look: Appearance,
    stale: bool,
    trash: Summary,
    /// A drag that can end in another app.
    out: Option<DragOut>,
    art: HashMap<String, (Arc<egui::ColorImage>, NativeIcon)>,
    /// Where the person put things. An icon without a free place is not here.
    cells: HashMap<String, Saved>,
    /// "Arrange the icons" was chosen.
    tidy: bool,
    /// Every display, as the widgets use them too.
    pub screens: Vec<Screen>,
    /// When the displays were last asked for, and how large the window was.
    displays: Option<(Instant, Vec2, Vec<Display>)>,
    selected: HashSet<String>,
    /// The last call for the keyboard, and whether an icon still has to get it.
    call: Option<u32>,
    entering: bool,
    /// Escape was pressed with nothing left to undo here.
    pub left: bool,
    /// Parts of the desktop that widgets use.
    pub taken: Vec<Rect>,
    /// The last click. egui also counts two quick clicks on different icons.
    clicked: Option<(String, Instant)>,
    band: Option<Pos2>,
    /// The last selection box, which fades out.
    faded: Option<Rect>,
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
        model: &mut Model,
        window: isize,
    ) -> Option<Action> {
        self.update(ui, model);
        // Enter in a name field is not a key for the desktop.
        let typing = self.rename.is_some();
        self.follow_screens(ui.ctx(), area, model);
        // The icons of the other displays are outside the main one's part.
        ui.set_clip_rect(ui.ctx().content_rect());
        let desk = Desk::new(
            &self.screens,
            &self.taken,
            view::cell(self.look.icon_size, ui.ctx()),
        );
        let main = self.screens.iter().find(|screen| screen.primary);
        let area = main.map_or(area, |screen| screen.area);
        let places = self.places(&desk);
        let mut acts = Vec::new();
        let whole = self.screens.iter().map(|screen| screen.area);
        let whole = whole.reduce(Rect::union).unwrap_or(area);
        // Not a stop for Tab: there is nothing to read on the empty part.
        let ground = ui.interact(whole, ui.id().with("ground"), Sense::CLICK | Sense::DRAG);
        crate::access::menu_place(ui.ctx(), self.menu_point(&desk, &places, whole));
        self.ground(ui, &ground, &desk, &places, &mut acts);
        if std::mem::take(&mut self.entering) {
            self.enter(ui);
        }
        let sunset = model.appearance.sunset_icons;
        let pointer = ui.input(|input| input.pointer.latest_pos());
        for (index, &place) in places.iter().enumerate() {
            self.icon(ui, index, desk.rect(place), sunset, window, &mut acts);
        }
        self.drop_items(ui, &desk, &places, pointer, sunset);
        if !typing {
            self.keys(ui, &desk, &places, &mut acts);
        }
        self.dropped_files(ui, area, window);
        if self.work.busy() && self.copying.visible(ui.ctx()) {
            self.copying.show_window(ui.ctx());
        }
        self.fade_band(ui);
        self.ask(ui, &mut acts);
        if let Some(properties) = &mut self.properties
            && !properties.show(ui.ctx())
        {
            self.properties = None;
        }
        let mut action = None;
        for act in acts {
            if let Act::Choose(look) = act {
                model.appearance = look;
                model.save();
                ui.ctx().request_repaint();
                continue;
            }
            action = self.act(ui, act, window).or(action);
        }
        self.toast(ui, area, model);
        action
    }

    /// Displays can change without the window doing so, hence also by time.
    fn follow_screens(&mut self, ctx: &egui::Context, area: Rect, model: &Model) {
        let size = ctx.content_rect().size();
        let fresh = self
            .displays
            .as_ref()
            .is_some_and(|(at, seen, _)| at.elapsed() < Duration::from_secs(2) && *seen == size);
        if !fresh {
            let found = crate::displays::all().unwrap_or_default();
            self.displays = Some((Instant::now(), size, found));
        }
        let found = self.displays.as_ref().map(|(_, _, found)| found.as_slice());
        self.screens = crate::desktop::screens(ctx, found.unwrap_or_default(), area, model);
    }

    fn places(&mut self, desk: &Desk) -> Vec<Spot> {
        if view::kept(&self.look) {
            self.tidy = false;
            return desk.in_order(self.items.len());
        }
        let keys: Vec<_> = self.items.iter().map(Item::key).collect();
        let (mut places, mut changed) = arrange(&keys, &mut self.cells, desk);
        if std::mem::take(&mut self.tidy) {
            desk.tidy(&keys, &places, &mut self.cells);
            places = arrange(&keys, &mut self.cells, desk).0;
            changed = true;
        }
        if changed {
            self.save();
        }
        places
    }

    fn update(&mut self, ui: &Ui, model: &Model) {
        if self.watcher.is_none() {
            self.watcher = Some(Watcher::start(ui.ctx()));
            self.cells = native::positions();
        }
        let look = model.appearance;
        let changed = (look.icon_size, look.icon_sort, look.icon_stacks)
            != (
                self.look.icon_size,
                self.look.icon_sort,
                self.look.icon_stacks,
            );
        self.look = look;
        self.stale |= changed;
        let shown = Shown {
            files: model.appearance.desktop_files,
            shortcuts: model.appearance.desktop_shortcuts,
            system_icons: !model.appearance.sunset_icons,
            measure: matches!(look.icon_sort, IconSort::Changed | IconSort::Size),
        };
        let watcher = self.watcher.as_ref().unwrap();
        if self.shown.replace(shown) != Some(shown) {
            watcher.show(shown);
        }
        if let Some((all, trash)) = watcher.items.try_iter().last() {
            self.all = all;
            self.trash = trash;
            self.stale = true;
        }
        if std::mem::take(&mut self.stale) {
            self.list();
        }
        if let Some(name) = &self.name_next
            && let Some(item) = self.items.iter().find(|item| item.key() == *name).cloned()
        {
            self.name_next = None;
            self.start_rename(&item);
        }
        if let Some((result, name)) = self.work.finished() {
            match result {
                Ok(said) => {
                    self.name_next = name.or(self.name_next.take());
                    if !said.is_empty() {
                        self.tell(said);
                    }
                }
                Err(error) => self.tell(error),
            }
        }
        if let Some((mime, apps)) = self.apps.finished() {
            self.known_apps.insert(mime, apps);
        }
    }

    /// Sorts and stacks what lies on the desktop, and keeps a picture of each.
    fn list(&mut self) {
        self.items = view::listed(&self.all, &self.look, &self.open_stacks);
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
