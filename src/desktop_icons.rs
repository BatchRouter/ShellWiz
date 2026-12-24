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
    self, Align, Color32, Event, FontId, Key, Modifiers, Painter, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, Vec2, pos2, text::LayoutJob, vec2,
};
use filewiz::{
    file_ops::{self, Operation},
    files::properties::Properties,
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
        self.status = Some((text.into(), Instant::now() + Duration::from_secs(7)));
    }

    fn save(&self) {
        if let Err(error) = native::save_positions(&self.cells) {
            crate::log(&format!("Places of the desktop icons: {error}"));
        }
    }

    fn start_rename(&mut self, item: &Item) {
        if item.origin != Origin::Desktop {
            return;
        }
        let path = item.entry.path.clone();
        self.selected = HashSet::from([item.key()]);
        self.rename = Some(Rename {
            key: item.key(),
            text: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path,
            started: false,
        });
    }

    /// The empty part of the desktop.
    fn ground(
        &mut self,
        ui: &mut Ui,
        ground: &Response,
        grid: &Grid,
        places: &[Cell],
        acts: &mut Vec<Act>,
    ) {
        if ground.clicked() || ground.secondary_clicked() || ground.drag_started() {
            if !ui.input(|input| input.modifiers.command) {
                self.selected.clear();
            }
            self.finish_rename(ui);
        }
        if ground.drag_started() {
            self.band = ui.input(|input| input.pointer.press_origin());
        }
        if let Some(from) = self.band {
            if let Some(to) = ground.interact_pointer_pos().filter(|_| ground.dragged()) {
                let band = Rect::from_two_pos(from, to);
                let accent = colors().accent;
                ui.painter().rect(
                    band,
                    3,
                    accent.gamma_multiply(0.18),
                    Stroke::new(1.0_f32, accent.gamma_multiply(0.8)),
                    StrokeKind::Inside,
                );
                self.selected = self
                    .items
                    .iter()
                    .zip(places)
                    .filter(|(_, place)| grid.rect(**place).shrink(14.).intersects(band))
                    .map(|(item, _)| item.key())
                    .collect();
            } else {
                self.band = None;
            }
        }
        ground.context_menu(|ui| {
            let mut pick = |ui: &mut Ui, label: &str, act: Act| {
                if ui.button(label).clicked() {
                    acts.push(act);
                    ui.close();
                }
            };
            let folder = native::folder();
            if let Some(folder) = folder {
                pick(ui, "New folder", Act::NewFolder);
                pick(ui, "New text file", Act::NewFile);
                pick(ui, "Paste", Act::Paste(folder.clone()));
                ui.separator();
                pick(
                    ui,
                    "Open as a folder",
                    Act::Go(Action::Launch(Entry {
                        label: "Desktop".into(),
                        path: folder,
                        kind: Kind::Folder,
                    })),
                );
                pick(ui, "Open a terminal here", Act::Terminal);
            }
            pick(ui, "Arrange the icons", Act::Arrange);
            ui.separator();
            let page = Action::SettingsPage("desktop");
            pick(ui, "Background and widgets", Act::Go(page));
            pick(ui, "Settings", Act::Go(Action::Settings));
        });
    }

    fn icon(&mut self, ui: &mut Ui, index: usize, cell: Rect, sunset: bool, acts: &mut Vec<Act>) {
        let item = self.items[index].clone();
        let key = item.key();
        let hit = cell.shrink(4.);
        let id = ui.id().with(("icon", &key));
        let response = ui.interact(hit, id, Sense::click_and_drag());
        let selected = self.selected.contains(&key);
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                selected,
                &item.entry.label,
            )
        });
        let several = ui.input(|input| input.modifiers.command);
        if response.clicked() || response.secondary_clicked() || response.drag_started() {
            self.finish_rename(ui);
            if response.clicked() && several {
                if !self.selected.remove(&key) {
                    self.selected.insert(key.clone());
                }
            } else if response.clicked() || !selected {
                self.selected = HashSet::from([key.clone()]);
            }
        }
        if response.drag_started() {
            self.drag = ui.input(|input| input.pointer.press_origin());
        }
        if response.clicked() && !several {
            let last = self.clicked.replace((key.clone(), Instant::now()));
            if last.is_some_and(|(last, at)| last == key && at.elapsed() < DOUBLE_CLICK) {
                self.clicked = None;
                acts.push(Act::Open(item.clone()));
            }
        }
        let selected = self.selected.contains(&key);
        let dragged = selected && self.drag.is_some();
        let target = !selected && self.drag.is_some() && accepts(&item) && {
            let pointer = ui.input(|input| input.pointer.latest_pos());
            pointer.is_some_and(|pointer| hit.contains(pointer))
        };
        let painter = ui.painter().clone();
        let hover = ui
            .ctx()
            .animate_bool(id.with("hover"), response.hovered() || response.has_focus());
        let accent = colors().accent;
        if target {
            let line = Stroke::new(2.0_f32, accent);
            painter.rect(
                hit,
                9,
                accent.gamma_multiply(0.25),
                line,
                StrokeKind::Inside,
            );
        } else if selected && !dragged {
            let line = Stroke::new(1.0_f32, accent.gamma_multiply(0.7));
            painter.rect(
                hit,
                9,
                accent.gamma_multiply(0.24),
                line,
                StrokeKind::Inside,
            );
        } else if hover > 0. && !dragged {
            painter.rect_filled(hit, 9, Color32::from_white_alpha((26. * hover) as u8));
        }
        let renaming = self.rename.as_ref().is_some_and(|name| name.key == key);
        let opacity = if dragged { 0.35 } else { 1. };
        let cut = self.draw(&painter, &item, hit, sunset, opacity, !renaming);
        if renaming {
            self.name_field(ui, hit);
        } else if cut {
            response.clone().on_hover_text(&item.entry.label);
        }
        response.context_menu(|ui| self.menu(ui, &item, acts));
    }

    /// Returns whether the name did not fit.
    fn draw(
        &self,
        painter: &Painter,
        item: &Item,
        rect: Rect,
        sunset: bool,
        opacity: f32,
        label: bool,
    ) -> bool {
        let mut painter = painter.clone();
        painter.multiply_opacity(opacity);
        let at = Rect::from_center_size(
            pos2(rect.center().x, rect.top() + 7. + ICON * 0.5),
            Vec2::splat(ICON),
        );
        let art = self.art.get(&item.key()).map(|(_, art)| art);
        let drawn = match (art, item.origin) {
            (Some(art), _) if item.thumbnail => {
                art.paint(&painter, at);
                true
            }
            (None, Origin::Trash) => {
                let full = native::trash_has_files();
                let id = if full {
                    "recycle-bin-full"
                } else {
                    "recycle-bin-empty"
                };
                sunset::paint(&painter, at, id)
            }
            (None, Origin::Drive) => sunset::paint(&painter, at, "usb"),
            _ => sunset::paint_item(
                &painter,
                at,
                sunset,
                item.entry.kind,
                || sunset::entry_id(&item.entry),
                art,
            ),
        };
        if !drawn {
            let ink = colors().accent;
            wiz_ui::icons::paint(&painter, at.shrink(4.), Icon::File, ink, ink);
        }
        if !item.trusted {
            let mark = Rect::from_center_size(at.right_bottom() - vec2(6., 6.), Vec2::splat(18.));
            painter.circle_filled(mark.center(), 10., colors().panel);
            let ink = Color32::from_rgb(255, 190, 90);
            wiz_ui::icons::paint(&painter, mark.shrink(2.), Icon::Warning, ink, ink);
        }
        let top = pos2(rect.center().x, at.bottom() + 5.);
        let font = font(painter.ctx(), 12.5, LABEL);
        label && text(&painter, top, &item.entry.label, rect.width() - 6., font)
    }

    fn name_field(&mut self, ui: &mut Ui, rect: Rect) {
        let Some(rename) = &mut self.rename else {
            return;
        };
        let field = Rect::from_min_max(
            pos2(rect.left() - 20., rect.top() + ICON + 10.),
            pos2(rect.right() + 20., rect.top() + ICON + 38.),
        );
        let response = ui.put(
            field,
            egui::TextEdit::singleline(&mut rename.text).horizontal_align(Align::Center),
        );
        if !rename.started {
            rename.started = true;
            response.request_focus();
            // The ending stays unless the person selects it as well.
            let whole = rename.text.chars().count();
            let stem = Path::new(&rename.text)
                .file_stem()
                .filter(|_| !rename.path.is_dir())
                .map_or(whole, |stem| stem.to_string_lossy().chars().count());
            let mut state = egui::TextEdit::load_state(ui.ctx(), response.id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(stem),
                )));
            state.store(ui.ctx(), response.id);
        } else if response.lost_focus() {
            if ui.input(|input| input.key_pressed(Key::Escape)) {
                self.rename = None;
            } else {
                self.finish_rename(ui);
            }
        }
    }

    fn finish_rename(&mut self, ui: &Ui) {
        let Some(rename) = self.rename.take() else {
            return;
        };
        let name = rename.text.trim().to_owned();
        if name.is_empty() || rename.path.file_name() == Some(name.as_ref()) {
            return;
        }
        // It keeps its place under the new name.
        if let Some(&cell) = self.cells.get(&rename.key) {
            self.cells.insert(name.clone(), cell);
            self.save();
        }
        let path = rename.path;
        self.start(ui, 0, Operation::Rename { path, name }, None);
    }

    fn menu(&mut self, ui: &mut Ui, item: &Item, acts: &mut Vec<Act>) {
        let mut pick = |ui: &mut Ui, label: &str, act: Act| {
            if ui.button(label).clicked() {
                acts.push(act);
                ui.close();
            }
        };
        let path = item.entry.path.clone();
        let one = self.selected.len() < 2;
        pick(ui, "Open", Act::Open(item.clone()));
        if one && item.entry.kind != Kind::Folder && !item.mime.is_empty() {
            ui.menu_button("Open with", |ui| {
                ui.set_min_width(190.);
                match self.known_apps.get(&item.mime) {
                    Some(apps) if apps.is_empty() => {
                        ui.weak("No app is known for this type.");
                    }
                    Some(apps) => {
                        for app in apps {
                            pick(
                                ui,
                                &app.label,
                                Act::OpenWith(app.path.clone(), path.clone()),
                            );
                        }
                    }
                    None => {
                        if !self.apps.busy() {
                            let mime = item.mime.clone();
                            self.apps.start(ui, move || {
                                let apps = native::apps_for(&mime);
                                (mime, apps)
                            });
                        }
                        ui.spinner();
                    }
                }
            });
        }
        if item.origin == Origin::Desktop {
            ui.separator();
            pick(ui, "Cut", Act::Copy(true));
            pick(ui, "Copy", Act::Copy(false));
        }
        if one && item.entry.kind == Kind::Folder && item.origin != Origin::Trash {
            pick(ui, "Paste into this folder", Act::Paste(path.clone()));
        }
        if item.origin == Origin::Desktop {
            ui.separator();
            if one {
                pick(ui, "Rename", Act::Rename(item.clone()));
            }
            pick(ui, "Move to Trash", Act::Trash);
        }
        match item.origin {
            Origin::Drive => pick(ui, "Eject", Act::Eject(path.clone())),
            Origin::Trash if native::trash_has_files() => {
                pick(ui, "Empty Trash", Act::Ask(Question::EmptyTrash));
            }
            _ => {}
        }
        if one && item.origin != Origin::Trash {
            ui.separator();
            pick(ui, "Properties", Act::Properties(path));
        }
    }

    /// Shows what is being dragged and puts it down at the end.
    fn drop_items(
        &mut self,
        ui: &Ui,
        grid: &Grid,
        places: &[Cell],
        pointer: Option<Pos2>,
        sunset: bool,
    ) {
        let (Some(from), Some(at)) = (self.drag, pointer) else {
            return;
        };
        let offset = at - from;
        let layer = egui::LayerId::new(egui::Order::Tooltip, ui.id().with("dragged"));
        let painter = ui.ctx().layer_painter(layer);
        for (item, &place) in self.items.iter().zip(places) {
            if self.selected.contains(&item.key()) {
                let rect = grid.rect(place).shrink(4.).translate(offset);
                self.draw(&painter, item, rect, sunset, 0.85, true);
            }
        }
        if ui.input(|input| input.pointer.any_down()) {
            return;
        }
        self.drag = None;
        let target = self.items.iter().zip(places).find(|(item, place)| {
            !self.selected.contains(&item.key())
                && accepts(item)
                && grid.rect(**place).shrink(4.).contains(at)
        });
        if let Some((target, _)) = target {
            let operation = if target.origin == Origin::Trash {
                Operation::Recycle {
                    paths: self.chosen(),
                }
            } else {
                Operation::Transfer {
                    paths: self.chosen(),
                    destination: target.entry.path.clone(),
                    cut: true,
                }
            };
            if !self.chosen().is_empty() {
                self.start(ui, 0, operation, None);
            }
            return;
        }
        let moved: Vec<_> = self
            .items
            .iter()
            .zip(places)
            .filter(|(item, _)| self.selected.contains(&item.key()))
            .map(|(item, place)| (item.key(), *place))
            .collect();
        let still: HashSet<_> = self
            .items
            .iter()
            .zip(places)
            .filter(|(item, _)| !self.selected.contains(&item.key()))
            .map(|(_, place)| *place)
            .collect();
        for (key, cell) in shift(&moved, still, offset, grid) {
            self.cells.insert(key, cell);
        }
        self.save();
    }

    /// Selected files of the desktop folder. Shortcuts and drives stay.
    fn chosen(&self) -> Vec<PathBuf> {
        self.items
            .iter()
            .filter(|item| item.origin == Origin::Desktop && self.selected.contains(&item.key()))
            .map(|item| item.entry.path.clone())
            .collect()
    }

    fn keys(&mut self, ui: &Ui, grid: &Grid, places: &[Cell], acts: &mut Vec<Act>) {
        let free = ui.input(|input| input.focused)
            && ui.memory(|memory| memory.focused().is_none())
            && self.question.is_none()
            && self.properties.is_none()
            && !egui::Popup::is_any_open(ui.ctx());
        if !free {
            return;
        }
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let single = self
            .items
            .iter()
            .find(|item| self.selected.len() == 1 && self.selected.contains(&item.key()))
            .cloned();
        if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::A)) {
            self.selected = self.items.iter().map(Item::key).collect();
        }
        if pressed(Key::Escape) {
            self.selected.clear();
        }
        if pressed(Key::Delete) {
            acts.push(Act::Trash);
        }
        if pressed(Key::Enter) {
            acts.extend(single.clone().map(Act::Open));
        }
        if pressed(Key::F2) {
            acts.extend(single.clone().map(Act::Rename));
        }
        for event in ui.input(|input| input.events.clone()) {
            match event {
                Event::Copy => acts.push(Act::Copy(false)),
                Event::Cut => acts.push(Act::Copy(true)),
                Event::Paste(_) => acts.extend(native::folder().map(Act::Paste)),
                _ => {}
            }
        }
        let step = [
            (Key::ArrowUp, vec2(0., -1.)),
            (Key::ArrowDown, vec2(0., 1.)),
            (Key::ArrowLeft, vec2(-1., 0.)),
            (Key::ArrowRight, vec2(1., 0.)),
        ]
        .into_iter()
        .find(|(key, _)| pressed(*key))
        .map(|(_, step)| step);
        if let Some(step) = step {
            let from = self
                .items
                .iter()
                .zip(places)
                .find(|(item, _)| self.selected.contains(&item.key()))
                .map(|(_, place)| grid.rect(*place).center());
            if let Some(next) = nearest(from, step, places, grid) {
                self.selected = HashSet::from([self.items[next].key()]);
            }
        }
    }

    /// Files from another window are copied, so nothing disappears there.
    fn dropped_files(&mut self, ui: &Ui, area: Rect, window: isize) {
        let (dropped, hovering) = ui.input(|input| {
            let paths: Vec<_> = input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect();
            (paths, !input.raw.hovered_files.is_empty())
        });
        if hovering {
            let line = Stroke::new(3.0_f32, colors().accent);
            ui.painter()
                .rect_stroke(area.shrink(4.), 10, line, StrokeKind::Inside);
        }
        if let Some(destination) = native::folder().filter(|_| !dropped.is_empty()) {
            let operation = Operation::Transfer {
                paths: dropped,
                destination,
                cut: false,
            };
            self.start(ui, window, operation, None);
        }
    }

    fn ask(&mut self, ui: &Ui, acts: &mut Vec<Act>) {
        let Some(question) = &self.question else {
            return;
        };
        let (title, detail, yes) = match question {
            Question::Trust(entry) => (
                "Allow this file to start programs?",
                format!(
                    "“{}” is a starter that nobody has allowed yet. Only allow it when you know where it came from.",
                    entry.label
                ),
                "Allow and open",
            ),
            Question::EmptyTrash => (
                "Empty the Trash?",
                "Everything in it is deleted for good.".to_owned(),
                "Empty Trash",
            ),
        };
        let mut answer = None;
        let frame = egui::Frame::popup(ui.style()).inner_margin(20);
        let modal = egui::Modal::new(ui.id().with("question")).frame(frame);
        let dialog = modal.show(ui.ctx(), |ui| {
            ui.set_width(380.);
            ui.label(fonts::heading(ui.ctx(), title).size(18.));
            ui.add_space(6.);
            ui.label(detail);
            ui.add_space(12.);
            ui.horizontal(|ui| {
                if ui.button(yes).clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if answer.is_none() && dialog.should_close() {
            answer = Some(false);
        }
        let Some(answer) = answer else { return };
        let question = self.question.take();
        if !answer {
            return;
        }
        match question {
            Some(Question::Trust(entry)) => match native::trust(&entry.path) {
                Ok(()) => acts.push(Act::Go(Action::Launch(entry))),
                Err(error) => self.tell(error),
            },
            Some(Question::EmptyTrash) => self.run(ui, native::empty_trash),
            None => {}
        }
    }

    fn act(&mut self, ui: &Ui, act: Act, window: isize) -> Option<Action> {
        match act {
            Act::Go(action) => return Some(action),
            Act::Open(item) if item.origin == Origin::Trash => self.run(ui, native::open_trash),
            Act::Open(item) if !item.trusted => {
                self.question = Some(Question::Trust(item.entry));
            }
            Act::Open(item) => return Some(Action::Launch(item.entry)),
            Act::OpenWith(app, file) => self.run(ui, move || native::open_with(&app, &file)),
            Act::Rename(item) => self.start_rename(&item),
            Act::Trash => {
                let paths = self.chosen();
                if !paths.is_empty() {
                    self.start(ui, window, Operation::Recycle { paths }, None);
                }
            }
            Act::Copy(cut) => {
                let paths = self.chosen();
                if !paths.is_empty() {
                    self.start(ui, window, Operation::Clipboard { paths, cut }, None);
                }
            }
            Act::Paste(destination) => {
                self.start(ui, window, Operation::Paste { destination }, None);
            }
            Act::NewFolder => {
                if let Some(parent) = native::folder() {
                    let name = native::free_folder_name(&parent);
                    let next = Some(name.clone());
                    self.start(ui, window, Operation::NewFolder { parent, name }, next);
                }
            }
            Act::NewFile => {
                if let Some(folder) = native::folder() {
                    match native::new_document(&folder) {
                        Ok(path) => {
                            self.name_next = path
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned());
                        }
                        Err(error) => self.tell(error),
                    }
                }
            }
            Act::Properties(path) => self.properties = Some(Properties::open(path)),
            Act::Eject(drive) => self.run(ui, move || native::eject(&drive)),
            Act::Ask(question) => self.question = Some(question),
            Act::Arrange => {
                self.cells.clear();
                self.save();
            }
            Act::Terminal => {
                if let Some(folder) = native::folder() {
                    self.run(ui, move || native::open_terminal(&folder));
                }
            }
        }
        None
    }

    fn run(&mut self, ui: &Ui, work: impl FnOnce() -> Result<(), String> + Send + 'static) {
        if self.work.busy() {
            self.tell("Wait until the last change is done.");
            return;
        }
        self.work
            .start(ui, move || (work().map(|()| String::new()), None));
    }

    fn start(&mut self, ui: &Ui, window: isize, operation: Operation, name: Option<String>) {
        if self.work.busy() {
            self.tell("Wait until the last change is done.");
            return;
        }
        self.work
            .start(ui, move || (file_ops::perform(window, operation), name));
    }

    /// Messages at the bottom, from here and from starting apps.
    fn toast(&mut self, ui: &Ui, area: Rect, model: &Model) {
        let now = Instant::now();
        self.status.take_if(|(_, until)| *until < now);
        let Some(message) = self
            .status
            .as_ref()
            .or(model.status.as_ref())
            .map(|(message, _)| message)
        else {
            return;
        };
        let layer = egui::LayerId::new(egui::Order::Foreground, ui.id().with("toast"));
        let painter = ui.ctx().layer_painter(layer);
        let galley = painter.layout(
            message.clone(),
            font(ui.ctx(), 13.5, LABEL),
            colors().text,
            (area.width() - 80.).min(560.),
        );
        let size = galley.size() + vec2(32., 20.);
        let at = pos2(area.center().x - size.x * 0.5, area.bottom() - size.y - 24.);
        let rect = Rect::from_min_size(at, size);
        let line = Stroke::new(1.0_f32, colors().line);
        painter.rect(rect, 10, colors().panel, line, StrokeKind::Inside);
        painter.galley(rect.min + vec2(16., 10.), galley, colors().text);
    }
}

/// Whether files can be put into this item.
fn accepts(item: &Item) -> bool {
    item.entry.kind == Kind::Folder
}

/// Text that stays readable on any picture. Returns whether two lines were not
/// enough.
fn text(painter: &Painter, top: Pos2, text: &str, width: f32, font: FontId) -> bool {
    let mut job = LayoutJob::simple(text.to_owned(), font, Color32::PLACEHOLDER, width);
    job.halign = Align::Center;
    job.wrap.max_rows = 2;
    job.wrap.break_anywhere = false;
    let galley = painter.layout_job(job);
    let dark = Color32::from_black_alpha(110);
    for offset in [vec2(0., 1.), vec2(1., 1.), vec2(-1., 1.), vec2(0., 2.)] {
        painter.galley_with_override_text_color(top + offset, galley.clone(), dark);
    }
    let cut = galley.elided;
    painter.galley_with_override_text_color(top, galley, Color32::WHITE);
    cut
}

struct Grid {
    corner: Pos2,
    columns: u16,
    rows: u16,
    taken: Vec<Rect>,
}

impl Grid {
    fn new(area: Rect, taken: &[Rect]) -> Self {
        let room = area.shrink(MARGIN);
        let count = |length: f32, cell: f32| (length / cell).floor().clamp(1., 500.) as u16;
        Self {
            corner: room.min,
            columns: count(room.width(), CELL.x),
            rows: count(room.height(), CELL.y),
            taken: taken.to_vec(),
        }
    }

    fn rect(&self, cell: Cell) -> Rect {
        let offset = vec2(f32::from(cell.0) * CELL.x, f32::from(cell.1) * CELL.y);
        Rect::from_min_size(self.corner + offset, CELL)
    }

    fn free(&self, cell: Cell) -> bool {
        let rect = self.rect(cell).shrink(4.);
        cell.0 < self.columns
            && cell.1 < self.rows
            && !self.taken.iter().any(|taken| taken.intersects(rect))
    }

    /// Top to bottom, then the next column.
    fn cells(&self) -> impl Iterator<Item = Cell> + '_ {
        (0..self.columns)
            .flat_map(|column| (0..self.rows).map(move |row| (column, row)))
            .filter(|cell| self.free(*cell))
    }
}

/// A place for every icon, and whether a new one was given out. A place that
/// does not fit on this display is kept for later.
fn arrange(keys: &[String], cells: &mut HashMap<String, Cell>, grid: &Grid) -> (Vec<Cell>, bool) {
    let mut used = HashSet::new();
    let mut places: Vec<Option<Cell>> = keys
        .iter()
        .map(|key| {
            let cell = *cells.get(key)?;
            (grid.free(cell) && used.insert(cell)).then_some(cell)
        })
        .collect();
    let mut added = false;
    let mut open = grid.cells();
    for (key, place) in keys.iter().zip(&mut places) {
        if place.is_some() {
            continue;
        }
        let Some(cell) = open.find(|cell| !used.contains(cell)) else {
            break;
        };
        used.insert(cell);
        *place = Some(cell);
        if !cells.contains_key(key) {
            cells.insert(key.clone(), cell);
            added = true;
        }
    }
    let last = (grid.columns - 1, grid.rows - 1);
    let places = places.into_iter().map(|cell| cell.unwrap_or(last));
    (places.collect(), added)
}

/// New places after a drag. Something in the way moves the icon to the closest
/// free place.
fn shift(
    moved: &[(String, Cell)],
    mut used: HashSet<Cell>,
    offset: Vec2,
    grid: &Grid,
) -> Vec<(String, Cell)> {
    let mut result = Vec::new();
    for (key, from) in moved {
        let wanted = grid.rect(*from).center() + offset;
        let closest = grid
            .cells()
            .filter(|cell| !used.contains(cell))
            .min_by(|a, b| {
                let distance = |cell: &Cell| grid.rect(*cell).center().distance_sq(wanted);
                distance(a).total_cmp(&distance(b))
            });
        if let Some(cell) = closest {
            used.insert(cell);
            result.push((key.clone(), cell));
        }
    }
    result
}

/// The next icon in the direction of an arrow key.
fn nearest(from: Option<Pos2>, step: Vec2, places: &[Cell], grid: &Grid) -> Option<usize> {
    let Some(from) = from else {
        return (!places.is_empty()).then_some(0);
    };
    let distance = |place: &Cell| {
        let way = grid.rect(*place).center() - from;
        let ahead = way.dot(step);
        let aside = (way - step * ahead).length();
        (ahead > 1.).then_some(ahead + aside * 3.)
    };
    places
        .iter()
        .enumerate()
        .filter_map(|(index, place)| Some((index, distance(place)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(columns: f32, rows: f32) -> Grid {
        let size = vec2(CELL.x * columns, CELL.y * rows) + Vec2::splat(MARGIN * 2.);
        Grid::new(Rect::from_min_size(Pos2::ZERO, size), &[])
    }

    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn icons_fill_columns_around_widgets_and_keep_their_places() {
        let mut grid = grid(3., 2.);
        grid.taken = vec![grid.rect((0, 1))];
        let mut cells = HashMap::from([("b".to_owned(), (2, 1))]);
        let (places, added) = arrange(&keys(&["a", "b", "c"]), &mut cells, &grid);
        assert_eq!(places, [(0, 0), (2, 1), (1, 0)]);
        assert!(added);
        // A new file does not move the others.
        let (places, _) = arrange(&keys(&["0", "a", "b", "c"]), &mut cells, &grid);
        assert_eq!(places, [(1, 1), (0, 0), (2, 1), (1, 0)]);
        let (_, added) = arrange(&keys(&["a"]), &mut cells, &grid);
        assert!(!added);
    }

    #[test]
    fn a_small_display_does_not_forget_the_places_of_a_large_one() {
        let mut cells = HashMap::from([("a".to_owned(), (9, 9))]);
        let (places, added) = arrange(&keys(&["a", "b", "c"]), &mut cells, &grid(2., 1.));
        assert_eq!(places[0], (0, 0));
        assert_eq!(cells["a"], (9, 9));
        assert!(added);
        // Too many icons share the last place and are not saved there.
        assert_eq!(places[2], (1, 0));
        assert!(!cells.contains_key("c"));
    }

    #[test]
    fn a_dragged_icon_goes_to_the_closest_free_place() {
        let grid = grid(4., 4.);
        let used = HashSet::from([(2, 1)]);
        let right = vec2(CELL.x * 2., CELL.y);
        let moved = shift(&[("a".into(), (0, 0))], used, right, &grid);
        assert_ne!(moved[0].1, (2, 1));
        let away = (i32::from(moved[0].1.0) - 2).abs() + (i32::from(moved[0].1.1) - 1).abs();
        assert_eq!(away, 1);
        let far = shift(&[("a".into(), (0, 0))], HashSet::new(), right * 50., &grid);
        assert_eq!(far[0].1, (3, 3));
    }

    #[test]
    fn arrow_keys_follow_the_direction() {
        let grid = grid(3., 3.);
        let places = [(0, 0), (1, 0), (0, 1), (2, 2)];
        let from = |cell| Some(grid.rect(cell).center());
        assert_eq!(nearest(None, vec2(1., 0.), &places, &grid), Some(0));
        assert_eq!(nearest(from((0, 0)), vec2(1., 0.), &places, &grid), Some(1));
        assert_eq!(nearest(from((0, 0)), vec2(0., 1.), &places, &grid), Some(2));
        assert_eq!(nearest(from((0, 0)), vec2(0., -1.), &places, &grid), None);
    }
}
