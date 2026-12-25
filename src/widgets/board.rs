//! All widgets of all displays, and what the edit mode changes.
use super::{
    editing::Change,
    layout::{self, Display, Entry, Kind, Size, Stored, Switches},
    notes::{Notes, Writer},
    sampler::{self, Sampler},
    world::{self, World},
    *,
};
use crate::{Action, model::Model, native::Disk};
use eframe::egui::{Event, Key, Ui, UiBuilder};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// A screen, in the coordinates that are drawn in.
pub struct Screen {
    pub name: String,
    /// The part that is above the taskbar.
    pub area: Rect,
    pub primary: bool,
}

struct Item {
    kind: Kind,
    size: Size,
    rect: Rect,
}

#[derive(Default)]
pub struct Board {
    stored: Option<Stored>,
    path: Option<PathBuf>,
    writer: Writer,
    sampler: Sampler,
    notes: Option<Notes>,
    world: World,
    editing: bool,
    /// The widget that is being dragged, its display and how far.
    dragged: Option<(String, Kind, Vec2)>,
    failed: Option<Instant>,
}

/// How big a widget is on a display of this width.
fn measure(ui: &Ui, kind: Kind, size: Size, width: f32, model: &Model, disks: usize) -> Vec2 {
    match kind {
        Kind::Clock => clock::measure(ui.painter(), size, width, &model.clock, &model.long_date),
        Kind::Storage => storage::size(size, disks),
        Kind::Load => load::size(size),
        Kind::Calendar => calendar::size(size),
        Kind::Notes => notes::size(size),
        Kind::World => world::size(size),
        Kind::Network => network::size(size),
    }
}

/// How long until the widget shows something else by itself.
fn every(kind: Kind) -> Option<Duration> {
    let seconds = u64::from(shellwiz::native::local_time().second.min(59));
    match kind {
        Kind::Load | Kind::Network => Some(sampler::EVERY),
        Kind::Storage => Some(storage::EVERY),
        // At the next full minute.
        Kind::Clock | Kind::Calendar | Kind::World => Some(Duration::from_secs(60 - seconds)),
        Kind::Notes => None,
    }
}

fn switches(model: &Model) -> Switches {
    let look = model.appearance;
    Switches {
        clock: look.desktop_clock,
        storage: look.storage,
        load: look.desktop_system,
        calendar: look.desktop_calendar,
    }
}

impl Board {
    fn stored(&mut self) -> &mut Stored {
        self.stored.get_or_insert_with(|| {
            self.path = native::file("widgets.json");
            self.path.as_deref().map(Stored::load).unwrap_or_default()
        })
    }

    fn save(&mut self) {
        let bytes = self.stored().write();
        if let Some(path) = &self.path {
            self.writer.write(path.clone(), bytes);
        }
    }

    /// Draws every screen. Returns what was clicked and the space that the
    /// widgets of the main one use.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        screens: &[Screen],
        model: &Model,
        disks: &[Disk],
    ) -> (Option<Action>, Vec<Rect>) {
        if self.stored.is_none() {
            native::forget_requests();
        }
        if native::asked() {
            self.editing = true;
        }
        self.keys(ui);
        if let Some(cities) = super::cities::latest(ui.ctx()) {
            self.stored().cities = cities;
        }
        if self.writer.failed() {
            self.failed = Some(Instant::now());
        }
        let mut action = None;
        let mut taken = Vec::new();
        for screen in screens {
            let items = self.items(ui, screen, model, disks.len());
            if screen.primary {
                taken = items.iter().map(|item| item.rect).collect();
            }
            let builder = UiBuilder::new()
                .max_rect(screen.area)
                .id_salt(("widgets", &screen.name));
            let mut ui = ui.new_child(builder);
            ui.set_clip_rect(ui.ctx().content_rect());
            let changes = self.draw(&mut ui, screen, &items, model, disks, &mut action);
            for change in changes {
                self.apply(&ui, screen, &items, change, model, disks.len());
            }
        }
        (action, taken)
    }

    /// Escape leaves the edit mode. The icons take the key for their selection
    /// first, so it is read from what the window got.
    fn keys(&mut self, ui: &Ui) {
        let escape = |event: &Event| {
            matches!(
                event,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                }
            )
        };
        if self.editing && ui.input(|input| input.raw.events.iter().any(escape)) {
            self.editing = false;
            self.dragged = None;
            ui.ctx().request_repaint();
        }
    }

    fn items(&mut self, ui: &Ui, screen: &Screen, model: &Model, disks: usize) -> Vec<Item> {
        let area = screen.area;
        let switches = switches(model);
        let measure = |kind, size| measure(ui, kind, size, area.width(), model, disks);
        // Without drives there is nothing to show.
        let there = |kind: Kind| kind != Kind::Storage || disks > 0;
        let changed = screen.primary
            && self
                .stored()
                .displays
                .get_mut(&screen.name)
                .is_some_and(|display| layout::follow_switches(display, switches));
        if changed {
            self.save();
        }
        let Some(display) = self.stored().displays.get(&screen.name) else {
            if !screen.primary {
                return Vec::new();
            }
            let sizes: Vec<_> = Kind::ALL
                .into_iter()
                .filter(|&kind| switches.of(kind) == Some(true) && there(kind))
                .map(|kind| (kind, measure(kind, Size::Medium)))
                .collect();
            return place::usual(&sizes, area)
                .into_iter()
                .map(|(kind, rect)| Item {
                    kind,
                    size: Size::Medium,
                    rect,
                })
                .collect();
        };
        let entries: Vec<&Entry> = display
            .entries
            .iter()
            .filter(|entry| entry.on && there(entry.kind))
            .collect();
        let mut items: Vec<Item> = entries
            .iter()
            .filter_map(|entry| {
                let size = measure(entry.kind, entry.size);
                Some(Item {
                    kind: entry.kind,
                    size: entry.size,
                    rect: place::rect(entry.place?, size, area),
                })
            })
            .collect();
        // What has no place of its own yet takes a free one.
        for entry in entries.iter().filter(|entry| entry.place.is_none()) {
            let size = measure(entry.kind, entry.size);
            let corner = if entry.kind == Kind::Clock {
                area.right_top() + vec2(-size.x, 0.) + vec2(-1., 1.) * place::inset(area)
            } else {
                area.right_bottom() - size - Vec2::splat(place::inset(area))
            };
            let others: Vec<_> = items.iter().map(|item| item.rect).collect();
            items.push(Item {
                kind: entry.kind,
                size: entry.size,
                rect: place::settle(Rect::from_min_size(corner, size), &others, area),
            });
        }
        items
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        screen: &Screen,
        items: &[Item],
        model: &Model,
        disks: &[Disk],
        action: &mut Option<Action>,
    ) -> Vec<Change> {
        let mut changes = Vec::new();
        for item in items {
            if let Some(every) = every(item.kind) {
                ui.ctx().request_repaint_after(every);
            }
            let mut rect = item.rect;
            if let Some((name, kind, by)) = &self.dragged
                && *name == screen.name
                && *kind == item.kind
            {
                rect = place::inside(rect.translate(*by), screen.area);
            }
            if self.editing {
                changes.extend(editing::handle(ui, rect, item.kind, &screen.name));
            }
            let builder =
                UiBuilder::new()
                    .max_rect(rect)
                    .id_salt(("widget", &screen.name, item.kind.name()));
            ui.scope_builder(builder, |ui| {
                let found = self.widget(ui, screen, item, rect, model, disks);
                *action = found.or(action.take());
            });
            if self.editing {
                changes.extend(editing::chrome(
                    ui,
                    rect,
                    screen.area,
                    item.kind,
                    item.size,
                    &screen.name,
                ));
            }
        }
        if self.editing {
            let missing: Vec<_> = Kind::ALL
                .into_iter()
                .filter(|&kind| !items.iter().any(|item| item.kind == kind))
                .filter(|&kind| kind != Kind::Storage || !disks.is_empty())
                .collect();
            changes.extend(editing::list(ui, screen.area, &missing, &screen.name));
        }
        if let Some(at) = self.failed
            && at.elapsed() < Duration::from_secs(7)
            && screen.primary
        {
            on_picture(
                ui.painter(),
                screen.area.center_bottom() - vec2(0., 40.),
                Align2::CENTER_BOTTOM,
                "The widgets could not be saved.",
                fonts::font(ui.ctx(), 14., fonts::LABEL),
            );
        }
        changes
    }

    fn widget(
        &mut self,
        ui: &mut Ui,
        screen: &Screen,
        item: &Item,
        rect: Rect,
        model: &Model,
        disks: &[Disk],
    ) -> Option<Action> {
        let painter = ui.painter().clone();
        let size = item.size;
        match item.kind {
            Kind::Clock => clock::show(
                &painter,
                rect,
                size,
                screen.area.width(),
                &model.clock,
                &model.long_date,
            ),
            Kind::Storage => {
                return storage::show(ui, rect, size, disks, model).filter(|_| !self.editing);
            }
            Kind::Load => {
                self.sampler.sample();
                let manager =
                    shellwiz::catalog::task_manager(&model.apps).filter(|_| !self.editing);
                let id = ui.id().with("open");
                let hit = manager.map(|_| ui.interact(rect, id, eframe::egui::Sense::click()));
                let lit = hit.as_ref().is_some_and(|hit| hit.hovered());
                load::show(&painter, rect, size, &self.sampler, lit);
                if hit.is_some_and(|hit| hit.clicked()) {
                    return manager.cloned().map(Action::Launch);
                }
            }
            Kind::Network => {
                self.sampler.sample();
                network::show(&painter, rect, size, &self.sampler);
            }
            Kind::Calendar => calendar::show(&painter, rect, size),
            Kind::Notes => {
                let ctx = ui.ctx().clone();
                let editing = self.editing;
                self.notes
                    .get_or_insert_with(|| Notes::open(&ctx, native::file("notes.txt")))
                    .show(ui, rect, editing);
            }
            Kind::World => {
                let cities = self.stored().cities.clone();
                let twelve = model.appearance.clock_12h;
                let editing = self.editing;
                let change = self.world.show(ui, rect, size, &cities, twelve, editing);
                if let Some(change) = change {
                    let cities = &mut self.stored().cities;
                    match change {
                        world::Change::Add(city) if !cities.contains(&city) => cities.push(city),
                        world::Change::Add(_) => {}
                        world::Change::Remove(index) if index < cities.len() => {
                            cities.remove(index);
                        }
                        world::Change::Remove(_) => {}
                    }
                    super::cities::changed(&self.stored().cities);
                    self.save();
                    ui.ctx().request_repaint();
                }
            }
        }
        None
    }

    fn apply(
        &mut self,
        ui: &Ui,
        screen: &Screen,
        items: &[Item],
        change: Change,
        model: &Model,
        disks: usize,
    ) {
        ui.ctx().request_repaint();
        let area = screen.area;
        match change {
            Change::Done => {
                self.editing = false;
                self.dragged = None;
                return;
            }
            Change::Drag(kind, by, false) => {
                self.dragged = Some((screen.name.clone(), kind, by));
                return;
            }
            _ => {}
        }
        self.dragged = None;
        let switches = switches(model);
        let display = self
            .stored()
            .displays
            .entry(screen.name.clone())
            .or_default();
        keep_places(display, items, area, screen.primary.then_some(switches));
        let others = |kind| -> Vec<Rect> {
            let others = items.iter().filter(|item| item.kind != kind);
            others.map(|item| item.rect).collect()
        };
        let measure = |kind, size| measure(ui, kind, size, area.width(), model, disks);
        match change {
            Change::Remove(kind) => {
                if let Some(entry) = display.entry(kind) {
                    entry.on = false;
                }
            }
            Change::Add(kind) => {
                let size = measure(kind, Size::Medium);
                let middle = Rect::from_center_size(area.center(), size);
                let rect = place::settle(place::snap(middle, area), &others(kind), area);
                let switch = switches.of(kind).filter(|_| screen.primary);
                let entry = Entry {
                    kind,
                    on: true,
                    switch,
                    size: Size::Medium,
                    place: Some(place::place_of(rect, area)),
                };
                display.entries.retain(|entry| entry.kind != kind);
                display.entries.push(entry);
            }
            Change::Resize(kind, size) => {
                let new = measure(kind, size);
                if let Some(item) = items.iter().find(|item| item.kind == kind)
                    && let Some(entry) = display.entry(kind)
                {
                    // It grows from the edges that it is closest to.
                    let grown = place::rect(place::place_of(item.rect, area), new, area);
                    let rect = place::settle(grown, &others(kind), area);
                    entry.size = size;
                    entry.place = Some(place::place_of(rect, area));
                }
            }
            Change::Drag(kind, by, true) => {
                if let Some(item) = items.iter().find(|item| item.kind == kind)
                    && let Some(entry) = display.entry(kind)
                {
                    let dropped = place::snap(item.rect.translate(by), area);
                    let rect = place::settle(dropped, &others(kind), area);
                    entry.place = Some(place::place_of(rect, area));
                }
            }
            Change::Drag(_, _, false) | Change::Done => {}
        }
        self.save();
    }
}

/// Before the first change, everything that is shown gets the place it has, so
/// that nothing else moves.
fn keep_places(display: &mut Display, items: &[Item], area: Rect, switches: Option<Switches>) {
    for item in items {
        let place = Some(place::place_of(item.rect, area));
        match display.entry(item.kind) {
            Some(entry) => {
                if entry.place.is_none() {
                    entry.place = place;
                }
            }
            None => display.entries.push(Entry {
                kind: item.kind,
                on: true,
                switch: switches.and_then(|switches| switches.of(item.kind)),
                size: item.size,
                place,
            }),
        }
    }
}
