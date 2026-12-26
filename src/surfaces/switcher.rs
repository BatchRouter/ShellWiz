//! Choosing another window with the keyboard (Alt+Tab), and the overview of
//! all windows and workspaces. Both show the same cards.
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Align2, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use wiz_ui::{Icon, fonts};

use super::{
    Task, View, at, colors, control, control_with_sense, icon_control, panel,
    previews::{Choice, Thumbnail, WindowId, thumbnail_area, window_card},
    text,
};
use crate::{
    layouts::{self, Command},
    native,
    tasks::ops::Op,
};

/// The name of the window it is drawn in. The window manager finds it by that.
pub(crate) const TITLE: &str = "Open windows";

const GAP: f32 = 12.0;
const INSET: f32 = 14.0;
const HEADER: f32 = 34.0;
/// A card is at most and at least so wide.
const WIDEST: f32 = 300.0;
const NARROWEST: f32 = 104.0;
/// A quick press and release changes the window without showing anything.
const PATIENCE: Duration = Duration::from_millis(110);
const STRIP: f32 = 118.0;

/// One step on the way to another window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Next,
    Previous,
    Up,
    Down,
    Same,
    Close,
    Cancel,
    Done,
    Overview,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// While Alt is held.
    Quick,
    /// Until something is chosen.
    Overview,
    /// Offers the other windows for the free side of the screen.
    Beside(Command),
}

/// What the switcher needs to know about a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub id: isize,
    pub pid: u32,
    /// The same for all windows of one app.
    pub app: String,
    /// `None` when it is on all workspaces.
    pub workspace: Option<usize>,
}

/// The workspace that is shown, and how many there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Workspaces {
    pub now: usize,
    pub count: usize,
}

/// What the person decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Wish {
    Window(Op, isize, u32),
    Workspace(usize),
    Workspaces(usize),
    Move(isize, usize),
    Search(String),
    /// Puts a window into a part of the screen.
    Place(isize, Command),
}

pub(crate) struct Switcher {
    kind: Kind,
    /// The one that was used last comes first.
    items: Vec<Item>,
    at: usize,
    since: Instant,
    columns: usize,
    thumbnails: HashMap<WindowId, Thumbnail>,
    place: Option<Rect>,
    /// Whether it had the keyboard already.
    focused: bool,
    done: bool,
}

impl Switcher {
    /// `items` with the last used one first. `active` is the one in use now.
    pub fn new(
        step: Step,
        mut items: Vec<Item>,
        active: isize,
        spaces: Workspaces,
    ) -> Option<Self> {
        let kind = if step == Step::Overview {
            Kind::Overview
        } else {
            Kind::Quick
        };
        if matches!(step, Step::Close | Step::Cancel | Step::Done) {
            return None;
        }
        items.retain(|item| item.workspace.is_none_or(|on| on == spaces.now));
        if step == Step::Same {
            let app = items
                .iter()
                .find(|item| item.id == active)
                .or(items.first())?;
            let app = app.app.clone();
            items.retain(|item| item.app == app);
        }
        if items.is_empty() && kind == Kind::Quick {
            return None;
        }
        // With an app in use, the first step goes to the one before it.
        let current = items.iter().position(|item| item.id == active);
        let at = match (step, current) {
            (Step::Overview, current) => current.unwrap_or(0),
            (Step::Previous, _) => items.len() - 1,
            (_, Some(current)) => (current + 1) % items.len(),
            (_, None) => 0,
        };
        Some(Self {
            kind,
            items,
            at,
            since: Instant::now(),
            columns: 1,
            thumbnails: HashMap::new(),
            place: None,
            focused: false,
            done: false,
        })
    }

    /// The other windows for the rest of the screen, after `placed` got its
    /// part of it. Nothing when that leaves no side free, or without others.
    pub fn beside(
        placed: isize,
        part: Command,
        mut items: Vec<Item>,
        spaces: Workspaces,
    ) -> Option<Self> {
        let side = layouts::rest(part)?;
        items.retain(|item| item.id != placed && item.workspace.is_none_or(|on| on == spaces.now));
        let mut new = Self::new(Step::Next, items, 0, spaces)?;
        new.kind = Kind::Beside(side);
        Some(new)
    }

    /// Whether it uses the keyboard itself, and ends when that goes elsewhere.
    pub fn takes_keys(&self) -> bool {
        self.kind != Kind::Quick
    }

    /// Ends the offer for the free side when the person goes on with something
    /// else, which takes the keyboard away. Returns since when it waits for the
    /// keyboard.
    pub fn watch_focus(&mut self, focused: bool) -> Option<Instant> {
        self.done |= matches!(self.kind, Kind::Beside(_)) && self.focused && !focused;
        self.focused |= focused;
        (self.takes_keys() && !self.focused).then_some(self.since)
    }

    pub fn finished(&self) -> bool {
        self.done
    }

    pub fn overview(&self) -> bool {
        self.kind == Kind::Overview
    }

    /// Nothing is shown at first, so that a quick change does not flicker.
    pub fn visible(&self) -> bool {
        self.takes_keys() || self.since.elapsed() >= PATIENCE
    }

    pub fn step(&mut self, step: Step) -> Option<Wish> {
        let count = self.items.len();
        if count > 0 {
            self.at = match step {
                Step::Next | Step::Same => (self.at + 1) % count,
                Step::Previous => (self.at + count - 1) % count,
                Step::Up => self.at.checked_sub(self.columns).unwrap_or(self.at),
                Step::Down if self.at + self.columns < count => self.at + self.columns,
                // The last row can be shorter than the one above it.
                Step::Down if self.at / self.columns < (count - 1) / self.columns => count - 1,
                _ => self.at,
            };
        }
        match step {
            Step::Cancel | Step::Overview => self.done = true,
            Step::Done => {
                self.done = true;
                return self.chosen(Op::Activate);
            }
            Step::Close => {
                let wish = self.chosen(Op::Close);
                self.forget(self.at);
                return wish;
            }
            _ => {}
        }
        None
    }

    fn chosen(&self, op: Op) -> Option<Wish> {
        let item = self.items.get(self.at)?;
        Some(self.wish(op, item))
    }

    fn wish(&self, op: Op, item: &Item) -> Wish {
        match self.kind {
            Kind::Beside(side) if op == Op::Activate => Wish::Place(item.id, side),
            _ => Wish::Window(op, item.id, item.pid),
        }
    }

    fn forget(&mut self, index: usize) {
        if index < self.items.len() {
            self.items.remove(index);
        }
        self.at = self.at.min(self.items.len().saturating_sub(1));
        self.done |= self.items.is_empty() && !self.overview();
    }

    /// Windows come and go while it is open. The chosen one stays chosen.
    pub fn follow(&mut self, now: &[Item], spaces: Workspaces) {
        let chosen = self.items.get(self.at).map(|item| item.id);
        let here = |item: &&Item| item.workspace.is_none_or(|on| on == spaces.now);
        self.items
            .retain(|old| now.iter().filter(here).any(|item| item.id == old.id));
        if self.overview() {
            for item in now.iter().filter(here) {
                if !self.items.iter().any(|old| old.id == item.id) {
                    self.items.push(item.clone());
                }
            }
        }
        self.at = chosen
            .and_then(|id| self.items.iter().position(|item| item.id == id))
            .unwrap_or(self.at)
            .min(self.items.len().saturating_sub(1));
        self.done |= self.items.is_empty() && !self.overview();
    }

    /// The part of the screen it needs. `screen` is all that is free.
    pub fn rect(&self, screen: Rect) -> Rect {
        match self.kind {
            Kind::Overview => return screen,
            Kind::Beside(side) => {
                let corners = [screen.min.x, screen.min.y, screen.max.x, screen.max.y];
                let area = layouts::zone(side, corners.map(|side| side.round() as i32));
                let [left, top, right, bottom] = area.unwrap_or_default().map(|side| side as f32);
                return Rect::from_min_max(pos2(left, top), pos2(right, bottom)).shrink(6.0);
            }
            Kind::Quick => {}
        }
        let room = screen.size() * vec2(0.86, 0.82) - Vec2::splat(2.0 * INSET);
        let (columns, card) = grid(self.items.len(), room);
        let rows = self.items.len().div_ceil(columns).max(1);
        Rect::from_center_size(
            screen.center(),
            size(columns, rows, card) + Vec2::splat(2.0 * INSET),
        )
    }

    /// Whether this is another place than before.
    pub fn moved_to(&mut self, place: Rect) -> bool {
        self.place.replace(place) != Some(place)
    }

    pub fn show(&mut self, ui: &mut Ui, data: &View<'_>, spaces: Workspaces) -> Option<Wish> {
        let area = ui.max_rect();
        if !self.overview() {
            let palette = colors();
            crate::depth::panel(ui.painter(), area, 12.0, palette.panel, palette.line);
            let keys = self.takes_keys().then(|| self.keys(ui)).flatten();
            return keys.or(self.cards(ui, area.shrink(INSET), data));
        }
        ui.painter()
            .rect_filled(area, 0.0, colors().bg.gamma_multiply(0.86));
        let keys = self.keys(ui);
        let strip = Rect::from_min_max(area.min, pos2(area.right(), area.top() + STRIP));
        let on_strip = self.strip(ui, strip, spaces);
        let rest = Rect::from_min_max(pos2(area.left(), strip.bottom()), area.max);
        let empty = ui.interact(rest, ui.id().with("empty"), Sense::click());
        let room = rest.shrink2(vec2(rest.width() * 0.06, 20.0));
        let chosen = self.cards(ui, room, data);
        self.done |= empty.clicked() && chosen.is_none();
        if self.items.is_empty() {
            text(
                ui.painter(),
                rest.center(),
                Align2::CENTER_CENTER,
                "No open windows here",
                15.0,
                fonts::LABEL,
                colors().muted,
            );
        }
        keys.or(on_strip).or(chosen)
    }

    /// The overview has the keyboard itself. Any other letter starts a search.
    fn keys(&mut self, ui: &Ui) -> Option<Wish> {
        let step = ui.input_mut(|input| {
            [
                (Key::Escape, Step::Cancel),
                (Key::Enter, Step::Done),
                (Key::ArrowRight, Step::Next),
                (Key::ArrowLeft, Step::Previous),
                (Key::ArrowUp, Step::Up),
                (Key::ArrowDown, Step::Down),
                (Key::Tab, Step::Next),
                (Key::Delete, Step::Close),
            ]
            .into_iter()
            .find_map(|(key, step)| input.consume_key(Modifiers::NONE, key).then_some(step))
        });
        if let Some(step) = step {
            return self.step(step);
        }
        let typed: String = ui.input(|input| {
            let texts = input.events.iter().filter_map(|event| match event {
                egui::Event::Text(text) => Some(text.as_str()),
                _ => None,
            });
            texts.collect()
        });
        (self.overview() && !typed.trim().is_empty()).then(|| {
            self.done = true;
            Wish::Search(typed)
        })
    }

    fn cards(&mut self, ui: &mut Ui, room: Rect, data: &View<'_>) -> Option<Wish> {
        let (columns, card) = grid(self.items.len(), room.size());
        self.columns = columns;
        self.thumbnails
            .retain(|(id, _), _| self.items.iter().any(|item| item.id == *id));
        let rows = self.items.len().div_ceil(columns);
        let whole = Rect::from_center_size(room.center(), size(columns, rows, card));
        let mut wish = None;
        let mut closed = None;
        for index in 0..self.items.len() {
            let item = self.items[index].clone();
            let Some(task) = data.tasks.iter().find(|task| task.id == item.id) else {
                continue;
            };
            let (row, column) = (index / columns, index % columns);
            // A row that is not full stays in the middle.
            let filled = (self.items.len() - row * columns).min(columns);
            let left = whole.center().x - size(filled, 1, card).x * 0.5;
            let corner = pos2(
                left + column as f32 * (card.x + GAP),
                whole.top() + row as f32 * (card.y + GAP),
            );
            let rect = Rect::from_min_size(corner, card);
            let grip = self.overview().then(|| {
                let sense = Sense::click_and_drag();
                control_with_sense(ui, rect, ("overview_drag", item.id), &task.title, sense)
            });
            let dragged = grip.as_ref().is_some_and(|grip| grip.dragged());
            if let Some(grip) = &grip {
                grip.dnd_set_drag_payload(item.id);
            }
            let thumb = thumbnail_area(rect);
            let live = |ui: &Ui| !dragged && self.live(ui, task, thumb);
            let choice = window_card(ui, rect, thumb, task, data, live);
            if index == self.at {
                let accent = Stroke::new(2.0_f32, colors().accent);
                ui.painter()
                    .rect_stroke(rect.expand(2.0), 9.0, accent, StrokeKind::Outside);
            }
            match choice {
                Some(Choice::Window(Op::Close)) => {
                    closed = Some(index);
                    wish = Some(Wish::Window(Op::Close, item.id, item.pid));
                }
                Some(Choice::Window(op)) => {
                    self.done = true;
                    wish = Some(self.wish(op, &item));
                }
                Some(Choice::Menu) | None => {}
            }
        }
        if let Some(index) = closed {
            self.forget(index);
        }
        wish
    }

    fn live(&mut self, ui: &Ui, task: &Task, area: Rect) -> bool {
        if area.width().min(area.height()) < 16.0 || !native::alive(task.id, task.pid) {
            return false;
        }
        let id = (task.id, task.pid);
        if !self.thumbnails.contains_key(&id)
            && let Some(new) = Thumbnail::on(TITLE, task.id)
        {
            self.thumbnails.insert(id, new);
        }
        let shown = self.thumbnails.get_mut(&id);
        shown.is_some_and(|thumb| thumb.show(ui, area, native::dim(0)))
    }

    /// The workspaces, as small screens. A window can be dropped on one.
    fn strip(&mut self, ui: &mut Ui, area: Rect, spaces: Workspaces) -> Option<Wish> {
        let palette = colors();
        let tile = vec2(128.0, 72.0);
        let count = spaces.count.max(1);
        let width = count as f32 * (tile.x + GAP) + tile.y;
        let mut left = area.center().x - width * 0.5;
        let top = area.top() + 16.0;
        let mut wish = None;
        for number in 0..count {
            let rect = at(left, top, tile.x, tile.y);
            left += tile.x + GAP;
            let label = format!("Workspace {}", number + 1);
            let response = control(ui, rect, ("overview_workspace", number), &label);
            let hovered = response.dnd_hover_payload::<isize>().is_some();
            let fill = if hovered || response.hovered() {
                palette.hover
            } else {
                palette.surface
            };
            panel(ui.painter(), rect, 8.0, fill, palette.line);
            if number == spaces.now || hovered {
                let line = Stroke::new(2.0_f32, palette.accent);
                ui.painter()
                    .rect_stroke(rect, 8.0, line, StrokeKind::Inside);
            }
            let color = if number == spaces.now {
                palette.text
            } else {
                palette.muted
            };
            text(
                ui.painter(),
                rect.center(),
                Align2::CENTER_CENTER,
                &label,
                12.0,
                fonts::LABEL,
                color,
            );
            if let Some(id) = response.dnd_release_payload::<isize>() {
                wish = Some(Wish::Move(*id, number));
            } else if response.clicked() {
                wish = Some(Wish::Workspace(number));
            }
        }
        let add = at(left, top + (tile.y - 40.0) * 0.5, 40.0, 40.0);
        let label = "New workspace";
        if icon_control(ui, add, "overview_add", label, Icon::Plus, palette.muted).clicked() {
            wish = Some(Wish::Workspaces(count + 1));
        }
        wish
    }
}

/// How many cards go beside each other, and how large they are, so that all
/// of them fit.
fn grid(count: usize, room: Vec2) -> (usize, Vec2) {
    let count = count.max(1);
    let mut width = WIDEST;
    loop {
        let card = vec2(width, (width * 0.6 + HEADER).round());
        let columns = (((room.x + GAP) / (width + GAP)) as usize).clamp(1, count);
        let rows = count.div_ceil(columns);
        if width <= NARROWEST || size(columns, rows, card).y <= room.y {
            return (columns, card);
        }
        width -= 4.0;
    }
}

fn size(columns: usize, rows: usize, card: Vec2) -> Vec2 {
    let long = |count: usize, side: f32| count as f32 * (side + GAP) - GAP;
    vec2(long(columns.max(1), card.x), long(rows.max(1), card.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: Workspaces = Workspaces { now: 0, count: 1 };

    fn items(names: &[&str]) -> Vec<Item> {
        let item = |(index, name): (usize, &&str)| Item {
            id: index as isize + 1,
            pid: 7,
            app: (*name).to_owned(),
            workspace: Some(0),
        };
        names.iter().enumerate().map(item).collect()
    }

    fn activated(wish: Option<Wish>) -> isize {
        match wish {
            Some(Wish::Window(Op::Activate, id, 7)) => id,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_quick_press_goes_to_the_window_before() {
        let mut switcher = Switcher::new(Step::Next, items(&["a", "b", "c"]), 1, ONE).unwrap();
        assert!(!switcher.visible());
        assert_eq!(activated(switcher.step(Step::Done)), 2);
        assert!(switcher.finished());
        // On the empty desktop, the last used window comes first.
        let mut switcher = Switcher::new(Step::Next, items(&["a", "b"]), 0, ONE).unwrap();
        assert_eq!(activated(switcher.step(Step::Done)), 1);
        assert!(Switcher::new(Step::Next, Vec::new(), 0, ONE).is_none());
    }

    #[test]
    fn it_goes_around_and_back() {
        let mut switcher = Switcher::new(Step::Next, items(&["a", "b", "c"]), 1, ONE).unwrap();
        switcher.step(Step::Next);
        switcher.step(Step::Next);
        assert_eq!(activated(switcher.step(Step::Done)), 1);
        let mut switcher = Switcher::new(Step::Previous, items(&["a", "b", "c"]), 1, ONE).unwrap();
        assert_eq!(activated(switcher.step(Step::Done)), 3);
        let mut switcher = Switcher::new(Step::Next, items(&["a", "b"]), 1, ONE).unwrap();
        assert_eq!(switcher.step(Step::Cancel), None);
        assert!(switcher.finished());
    }

    #[test]
    fn only_windows_of_the_same_app() {
        let mut switcher = Switcher::new(Step::Same, items(&["a", "b", "a"]), 1, ONE).unwrap();
        assert_eq!(activated(switcher.step(Step::Done)), 3);
    }

    #[test]
    fn a_closed_window_leaves_and_the_choice_stays() {
        let mut switcher = Switcher::new(Step::Next, items(&["a", "b", "c"]), 1, ONE).unwrap();
        assert_eq!(
            switcher.step(Step::Close),
            Some(Wish::Window(Op::Close, 2, 7))
        );
        assert_eq!(activated(switcher.step(Step::Done)), 3);

        let mut switcher = Switcher::new(Step::Next, items(&["a", "b", "c"]), 1, ONE).unwrap();
        switcher.step(Step::Next);
        switcher.follow(&items(&["a", "b", "c"])[1..], ONE);
        assert_eq!(activated(switcher.step(Step::Done)), 3);
        switcher.follow(&[], ONE);
        assert!(switcher.finished());
    }

    #[test]
    fn the_free_side_gets_one_of_the_others() {
        let all = || items(&["a", "b", "c"]);
        let mut switcher = Switcher::beside(1, Command::WideLeft, all(), ONE).unwrap();
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 700.0));
        assert_eq!(switcher.rect(screen).left(), 806.0);
        assert!(switcher.visible() && switcher.takes_keys());
        switcher.step(Step::Next);
        let wish = switcher.step(Step::Done);
        assert_eq!(wish, Some(Wish::Place(3, Command::RightThird)));
        assert!(Switcher::beside(1, Command::TopLeft, all(), ONE).is_none());
        assert!(Switcher::beside(1, Command::Left, items(&["a"]), ONE).is_none());
    }

    #[test]
    fn other_workspaces_are_left_out() {
        let mut all = items(&["a", "b", "c"]);
        all[1].workspace = Some(1);
        all[2].workspace = None;
        let mut switcher =
            Switcher::new(Step::Next, all, 1, Workspaces { now: 0, count: 2 }).unwrap();
        assert_eq!(activated(switcher.step(Step::Done)), 3);
    }

    #[test]
    fn up_and_down_follow_the_rows() {
        let names = vec!["a"; 8];
        let mut switcher = Switcher::new(Step::Next, items(&names), 1, ONE).unwrap();
        switcher.columns = 3;
        switcher.step(Step::Down);
        assert_eq!(switcher.at, 4);
        switcher.step(Step::Next);
        switcher.step(Step::Down);
        assert_eq!(switcher.at, 7);
        switcher.step(Step::Down);
        assert_eq!(switcher.at, 7);
        switcher.step(Step::Up);
        assert_eq!(switcher.at, 4);
    }

    #[test]
    fn thirty_windows_fit_on_a_small_screen() {
        for (count, screen) in [
            (1, vec2(1280.0, 720.0)),
            (30, vec2(1280.0, 720.0)),
            (30, vec2(1024.0, 700.0)),
        ] {
            let all = vec!["a"; count];
            let switcher = Switcher::new(Step::Next, items(&all), 1, ONE).unwrap();
            let screen = Rect::from_min_size(pos2(0.0, 0.0), screen);
            assert!(screen.contains_rect(switcher.rect(screen)), "{count}");
            let (columns, card) = grid(count, screen.size() * 0.8);
            assert!(card.x >= 104.0 && columns * count.div_ceil(columns) >= count);
        }
    }
}
