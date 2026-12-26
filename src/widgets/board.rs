//! All widgets of all displays, and what the edit mode changes.
use super::{
    editing::Change,
    layout::{self, Display, Entry, Kind, Size, Stored, Switches},
    notes::{Notes, Writer},
    photos::{self, Photos},
    player::{self, Player},
    sampler::{self, Sampler},
    todo::{self, Todo},
    weather::{self, Weather},
    world::{self, World},
    *,
};
use crate::{Action, model::Model, motion, native::Disk};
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
    /// The display it is saved for, which is another one while that is gone.
    home: String,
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
    player: Player,
    tasks: Option<Todo>,
    photos: Photos,
    weather: Weather,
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
        Kind::Player => player::size(size),
        Kind::Tasks => todo::size(size),
        Kind::Photos => photos::size(size),
        Kind::Weather => weather::size(size),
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
        // These ask for a new frame themselves, when something changes.
        Kind::Notes | Kind::Player | Kind::Tasks | Kind::Photos | Kind::Weather => None,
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
    /// widgets use.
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
        let there: Vec<_> = screens.iter().map(|screen| screen.name.as_str()).collect();
        for screen in screens {
            let items = self.items(ui, screen, &there, model, disks.len());
            taken.extend(items.iter().map(|item| item.rect));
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

    fn items(
        &mut self,
        ui: &Ui,
        screen: &Screen,
        there: &[&str],
        model: &Model,
        disks: usize,
    ) -> Vec<Item> {
        let area = screen.area;
        let switches = switches(model);
        let measure = |kind, size| measure(ui, kind, size, area.width(), model, disks);
        // Without drives there is nothing to show.
        let possible = |kind: Kind| kind != Kind::Storage || disks > 0;
        let changed = screen.primary
            && self
                .stored()
                .displays
                .get_mut(&screen.name)
                .is_some_and(|display| layout::follow_switches(display, switches));
        if changed {
            self.save();
        }
        let displays = &self.stored().displays;
        let (own, mut visiting) =
            layout::shown(displays, &screen.name, screen.primary, there, switches);
        let item = |home: &str, kind, size, rect| Item {
            home: home.to_owned(),
            kind,
            size,
            rect,
        };
        let card = |entry: &Entry| (entry.kind, entry.place, measure(entry.kind, entry.size));
        let mut items: Vec<Item> = if displays.contains_key(&screen.name) {
            let own: Vec<_> = own.into_iter().filter(|e| possible(e.kind)).collect();
            let cards: Vec<_> = own.iter().map(|entry| card(entry)).collect();
            let seats = place::seat(&cards, &[], area);
            own.iter()
                .zip(seats)
                .map(|(entry, rect)| item(&screen.name, entry.kind, entry.size, rect))
                .collect()
        } else if screen.primary {
            let sizes: Vec<_> = Kind::ALL
                .into_iter()
                .filter(|&kind| switches.of(kind) == Some(true) && possible(kind))
                .map(|kind| (kind, measure(kind, Size::Medium)))
                .collect();
            place::usual(&sizes, area)
                .into_iter()
                .map(|(kind, rect)| item(&screen.name, kind, Size::Medium, rect))
                .collect()
        } else {
            Vec::new()
        };
        visiting.retain(|(_, entry)| {
            possible(entry.kind) && !items.iter().any(|item| item.kind == entry.kind)
        });
        let cards: Vec<_> = visiting.iter().map(|(_, entry)| card(entry)).collect();
        let used: Vec<_> = items.iter().map(|item| item.rect).collect();
        let seats = place::seat(&cards, &used, area);
        let visitors = visiting.iter().zip(seats);
        items.extend(
            visitors.map(|(&(home, entry), rect)| item(home, entry.kind, entry.size, rect)),
        );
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
            let travel = eframe::egui::Id::new(("widget", &screen.name, item.kind.name()));
            let held = self.dragged.as_ref();
            let held = held.filter(|held| held.0 == screen.name && held.1 == item.kind);
            let rect = if let Some((_, _, by)) = held {
                let rect = place::inside(item.rect.translate(*by), screen.area);
                motion::hold(ui.ctx(), travel, rect.min.to_vec2());
                rect
            } else {
                let at = motion::spring(ui.ctx(), travel, item.rect.min.to_vec2());
                Rect::from_min_size(at.to_pos2(), item.rect.size())
            };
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
                let hit = hit.map(|hit| crate::access::button(hit, "Processor and memory use"));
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
            Kind::Player => {
                let editing = self.editing;
                self.player.show(ui, rect, size, editing);
            }
            Kind::Tasks => {
                let ctx = ui.ctx().clone();
                let editing = self.editing;
                self.tasks
                    .get_or_insert_with(|| Todo::open(&ctx, native::file("tasks.json")))
                    .show(ui, rect, editing);
            }
            Kind::Photos => {
                let album = self.stored().photos.clone();
                let editing = self.editing;
                match self.photos.show(ui, rect, &album, editing) {
                    Some(photos::Change::Album(album)) => {
                        self.stored().photos = album;
                        self.save();
                        ui.ctx().request_repaint();
                    }
                    Some(photos::Change::Open(entry)) => return Some(Action::Launch(entry)),
                    None => {}
                }
            }
            Kind::Weather => {
                let twelve = model.appearance.clock_12h;
                self.weather.show(ui, rect, size, twelve, self.editing);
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
        let switches_here = screen.primary.then_some(switches);
        keep_places(display, &screen.name, items, area, switches_here);
        let others = |kind| -> Vec<Rect> {
            let others = items.iter().filter(|item| item.kind != kind);
            others.map(|item| item.rect).collect()
        };
        let measure = |kind, size| measure(ui, kind, size, area.width(), model, disks);
        let shown = |kind| items.iter().find(|item| item.kind == kind);
        // What a visitor is saved as stays with its own display.
        let home = |kind| shown(kind).map_or(screen.name.clone(), |item| item.home.clone());
        match change {
            Change::Remove(kind) => {
                let displays = &mut self.stored().displays;
                if let Some(entry) = displays.get_mut(&home(kind)).and_then(|d| d.entry(kind)) {
                    entry.on = false;
                }
            }
            Change::Add(kind) => {
                let size = measure(kind, Size::Medium);
                let middle = Rect::from_center_size(area.center(), size);
                let rect = place::settle(place::snap(middle, area), &others(kind), area);
                let entry = Entry {
                    kind,
                    on: true,
                    switch: switches.of(kind).filter(|_| screen.primary),
                    size: Size::Medium,
                    place: Some(place::place_of(rect, area)),
                };
                display.entries.retain(|entry| entry.kind != kind);
                display.entries.push(entry);
            }
            Change::Resize(kind, size) => {
                let new = measure(kind, size);
                let visiting = home(kind) != screen.name;
                if let Some(item) = shown(kind)
                    && let Some(display) = self.stored().displays.get_mut(&home(kind))
                    && let Some(entry) = display.entry(kind)
                {
                    entry.size = size;
                    if !visiting {
                        // It grows from the edges that it is closest to.
                        let grown = place::rect(place::place_of(item.rect, area), new, area);
                        let rect = place::settle(grown, &others(kind), area);
                        entry.place = Some(place::place_of(rect, area));
                    }
                }
            }
            Change::Drag(kind, by, true) => {
                let Some(item) = shown(kind) else {
                    return;
                };
                let dropped = place::snap(item.rect.translate(by), area);
                let rect = place::settle(dropped, &others(kind), area);
                // A visitor that is moved now belongs here.
                if item.home != screen.name {
                    let entry = self.stored().displays.get_mut(&item.home).and_then(|from| {
                        let at = from.entries.iter().position(|entry| entry.kind == kind)?;
                        Some(from.entries.remove(at))
                    });
                    let display = self
                        .stored()
                        .displays
                        .entry(screen.name.clone())
                        .or_default();
                    display.entries.retain(|entry| entry.kind != kind);
                    display.entries.extend(entry);
                }
                if let Some(entry) = self
                    .stored()
                    .displays
                    .get_mut(&screen.name)
                    .and_then(|display| display.entry(kind))
                {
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
fn keep_places(
    display: &mut Display,
    name: &str,
    items: &[Item],
    area: Rect,
    switches: Option<Switches>,
) {
    for item in items.iter().filter(|item| item.home == name) {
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
