//! Where windows were, for each set of displays. Taking a laptop out of its
//! dock and putting it back brings every window back to its place.

use smithay::utils::{Logical, Point, Size};

use crate::{
    layout::{Area, Edges},
    layouts::Command,
    messages::Role,
    state::State,
    windows::{Managed, Mode},
};

/// So many sets of displays each window remembers.
const MOST: usize = 8;

/// The displays that are on, by the name that never changes, in order.
pub type Set = Vec<String>;

/// A place on one display, counted from its corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    display: String,
    at: Point<i32, Logical>,
    size: Size<i32, Logical>,
    mode: Mode,
    part: Option<Command>,
    /// Where it returns to from being large or in a part of the screen.
    before: Option<Area>,
}

/// The places of one window, the last one at the end.
#[derive(Clone, Debug, Default)]
pub struct Places(Vec<(Set, Place)>);

impl Places {
    fn remember(&mut self, set: &Set, place: Place) {
        self.0.retain(|(known, _)| known != set);
        self.0.push((set.clone(), place));
        if self.0.len() > MOST {
            self.0.remove(0);
        }
    }

    /// The place to go to when these displays are on instead of `old`.
    fn choose(&self, old: &Set, new: &Set) -> Option<&Place> {
        let last = || self.0.iter().rev();
        let is_on = |place: &&Place| new.contains(&place.display);
        // The same displays again.
        let known = last().find(|(set, _)| set == new).map(|(_, place)| place);
        known
            // A display that has come back.
            .or_else(|| {
                let mut places = last().map(|(_, place)| place);
                places.find(|place| is_on(place) && !old.contains(&place.display))
            })
            // Its display is still there.
            .or_else(|| last().next().map(|(_, place)| place).filter(is_on))
    }

    fn last(&self) -> Option<&Place> {
        self.0.last().map(|(_, place)| place)
    }
}

impl Managed {
    fn stand(&mut self, place: &Place, screen: Area) {
        self.part = place.part;
        self.before = place.before.map(|mut before| {
            before.loc += screen.loc;
            before
        });
        let mode = std::mem::replace(&mut self.mode, place.mode);
        if place.mode != Mode::Normal {
            // The middle of it says which display it fills. The size follows.
            self.area = screen;
            return;
        }
        let area = Area::new(screen.loc + place.at, place.size);
        let sized = self.goal.map_or(self.area.size, |goal| goal.area.size);
        self.move_to(area.loc);
        if mode != Mode::Normal || sized != area.size {
            self.ask(area, Edges::default(), false);
        }
    }
}

impl State {
    pub fn set_of_displays(&self) -> Set {
        let mut set: Set = self
            .monitors
            .iter()
            .filter_map(|monitor| monitor.id.clone())
            .collect();
        set.sort();
        set
    }

    /// Notes where all windows are, before the displays change.
    pub fn remember_places(&mut self, set: &Set) {
        for index in 0..self.windows.len() {
            let managed = &self.windows[index];
            if !managed.placed || managed.role != Role::App {
                continue;
            }
            let area = managed.goal.map_or(managed.area, |goal| goal.area);
            let Some(monitor) = self.monitor_of(area) else {
                continue;
            };
            let Some(display) = self.monitors[monitor].id.clone() else {
                continue;
            };
            let corner = self.monitors[monitor].area.loc;
            let place = Place {
                display,
                at: area.loc - corner,
                size: area.size,
                mode: managed.mode,
                part: managed.part,
                before: managed.before.map(|mut before| {
                    before.loc -= corner;
                    before
                }),
            };
            self.windows[index].places.remember(set, place);
        }
    }

    /// Puts all windows where they belong now that other displays are on.
    /// Without a place of their own they go to the first display.
    pub fn find_places(&mut self, old: &Set) {
        let new = self.set_of_displays();
        for index in 0..self.windows.len() {
            let places = &self.windows[index].places;
            let Some(place) = places.choose(old, &new).or_else(|| places.last()).cloned() else {
                continue;
            };
            let mut monitors = self.monitors.iter();
            let own = monitors.find(|monitor| monitor.id.as_ref() == Some(&place.display));
            if let Some(monitor) = own.or(self.monitors.first()) {
                let screen = monitor.area;
                self.windows[index].stand(&place, screen);
            }
        }
        self.refit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> Set {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn place(display: &str, x: i32) -> Place {
        Place {
            display: display.into(),
            at: (x, 0).into(),
            size: (100, 100).into(),
            mode: Mode::Normal,
            part: None,
            before: None,
        }
    }

    #[test]
    fn docking_again_brings_a_window_back_even_if_it_was_moved_meanwhile() {
        let (laptop, desk) = (set(&["laptop"]), set(&["large", "laptop"]));
        let mut places = Places::default();
        places.remember(&desk, place("large", 700));
        assert_eq!(places.choose(&desk, &laptop), None);
        // Moved on the laptop while it was away from the desk.
        places.remember(&laptop, place("laptop", 30));
        assert_eq!(places.choose(&laptop, &desk).unwrap().at.x, 700);
        places.remember(&desk, place("large", 750));
        assert_eq!(places.choose(&desk, &laptop).unwrap().at.x, 30);
    }

    #[test]
    fn a_window_follows_its_display_into_a_new_set() {
        let mut places = Places::default();
        let (both, left) = (set(&["a", "b"]), set(&["a"]));
        places.remember(&both, place("b", 5));
        places.remember(&left, place("a", 1));
        // Another display was added together with it.
        let three = set(&["a", "b", "c"]);
        assert_eq!(places.choose(&left, &three).unwrap().display, "b");
        // One that was on the display that stays does not move.
        let mut places = Places::default();
        places.remember(&left, place("a", 9));
        assert_eq!(places.choose(&left, &three).unwrap().at.x, 9);
    }

    #[test]
    fn it_forgets_the_oldest_sets() {
        let mut places = Places::default();
        for number in 0..20 {
            places.remember(&set(&[&number.to_string()]), place("a", number));
        }
        assert_eq!(places.0.len(), MOST);
        assert_eq!(places.last().unwrap().at.x, 19);
    }
}
