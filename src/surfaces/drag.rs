//! Moving a pinned app along the taskbar.
use super::*;
use crate::bar_edge::Dock;

/// How far the pointer goes before a press is no longer a click.
const START: f32 = 6.0;
/// This far from the bar, letting go changes nothing.
const LIFT: f32 = 60.0;
/// Where the numbers of `Action::MovePin` begin that mean places on the
/// taskbar, to tell them from the pins of Start.
const ON_BAR: usize = 1 << 16;

/// The action that moves the app shown at `from` to where `to` is shown.
pub(super) fn bar_move(from: usize, to: usize) -> Action {
    Action::MovePin(ON_BAR + from, to)
}

/// The place on the taskbar, unless the number is one of Start.
pub(crate) fn on_bar(from: usize) -> Option<usize> {
    from.checked_sub(ON_BAR)
}

/// The place where the app lands that was at `from` and was pulled `dx`
/// along the bar: that of the app its middle is over now.
pub(super) fn landing(from: usize, dx: f32, widths: &[f32]) -> usize {
    let Some(width) = widths.get(from) else {
        return from;
    };
    let middle = widths[..from].iter().sum::<f32>() + width * 0.5 + dx;
    let mut end = 0.0;
    widths
        .iter()
        .position(|width| {
            end += width;
            middle < end
        })
        .unwrap_or(widths.len() - 1)
}

/// How far the app at `index` moves while the one at `from` goes to `to`.
pub(super) fn shift(widths: &[f32], index: usize, from: usize, to: usize) -> f32 {
    let between = |range: std::ops::Range<usize>| -> f32 {
        widths.get(range).map_or(0.0, |part| part.iter().sum())
    };
    let held = between(from..from + 1);
    if index == from && to > from {
        between(from + 1..to + 1)
    } else if index == from {
        -between(to..from)
    } else if from < index && index <= to {
        -held
    } else if to <= index && index < from {
        held
    } else {
        0.0
    }
}

/// The pins to take off the taskbar and pin again, in this order, so that the
/// app at `from` ends up where the one at `to` is. Empty if nothing changes.
pub(crate) fn repins(data: &View<'_>, from: usize, to: usize) -> Vec<Entry> {
    let apps = bar_apps(data);
    let pin = |index: usize| apps.get(index).and_then(|app| app.pin);
    let (Some(moved), Some(anchor)) = (pin(from), pin(to)) else {
        return Vec::new();
    };
    let limit = data
        .taskbar_pins
        .map_or(crate::model::DEFAULT_BAR_PINS, <[Entry]>::len);
    let mut list: Vec<Entry> = data
        .taskbar_pins
        .unwrap_or(data.pins)
        .iter()
        .filter(|entry| entry.kind == Kind::App)
        .take(limit)
        .cloned()
        .collect();
    let place = |wanted: &Entry| list.iter().position(|entry| entry.path == wanted.path);
    let (Some(source), Some(target)) = (place(moved), place(anchor)) else {
        return Vec::new();
    };
    if source == target {
        return Vec::new();
    }
    let entry = list.remove(source);
    list.insert(target, entry);
    list.split_off(source.min(target))
}

struct Held {
    key: String,
    origin: Pos2,
    /// The last place the pointer was seen, also outside the bar.
    pointer: Pos2,
    moving: bool,
    given_up: bool,
}

/// What the pointer and the keys did in one frame.
#[derive(Clone, Copy)]
pub(super) struct Hand {
    pub(super) pointer: Option<Pos2>,
    pub(super) down: bool,
    pub(super) escape: bool,
    pub(super) bar: Rect,
    pub(super) dock: Dock,
}

/// How the apps are shown because of a drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lift {
    pub(super) from: usize,
    pub(super) to: usize,
    /// How far the held app is from its place, or nothing once it was let go.
    pub(super) dx: Option<f32>,
}

#[derive(Default)]
pub(super) struct Drag {
    held: Option<Held>,
    lift: Option<Lift>,
    /// The window that gets the keys back after a drag.
    before: isize,
}

impl Drag {
    pub(super) fn press(&mut self, key: &str, origin: Pos2) {
        if self.held.is_none() {
            self.held = Some(Held {
                key: key.to_owned(),
                origin,
                pointer: origin,
                moving: false,
                given_up: false,
            });
        }
    }

    pub(super) fn lift(&self) -> Option<Lift> {
        self.lift
    }

    /// Whether an app is in the hand, also one that is on its way back.
    pub(super) fn moving(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.moving)
    }

    /// The bar has no keys of its own, so it takes them while an app is in
    /// the hand, for Escape, and gives them back afterwards.
    pub(super) fn borrow_keys(&mut self, ctx: &egui::Context, was_moving: bool, active: isize) {
        match (was_moving, self.moving()) {
            (false, true) => {
                self.before = active;
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            (true, false) if self.before != 0 => {
                crate::native::focus(self.before);
            }
            _ => {}
        }
    }

    /// `pins` are the keys of the pinned apps as they are on the bar, and
    /// `widths` what each one takes there. The action comes when an app was
    /// let go at another place.
    pub(super) fn update(&mut self, hand: Hand, pins: &[&str], widths: &[f32]) -> Option<Action> {
        self.lift = None;
        let held = self.held.as_mut()?;
        held.pointer = hand.pointer.unwrap_or(held.pointer);
        held.moving |= (held.pointer - held.origin).length() > START;
        held.given_up |= held.moving && hand.escape;
        let from = pins.iter().position(|key| *key == held.key);
        let lifted = from.filter(|_| held.moving && !held.given_up);
        if let Some(from) = lifted {
            let dx = hand.dock.along(held.pointer) - hand.dock.along(held.origin);
            let far = hand.dock.beyond(hand.bar, held.pointer) > LIFT;
            let to = if far {
                from
            } else {
                landing(from, dx, &widths[..pins.len().min(widths.len())])
            };
            // Let go far from the bar, it goes back.
            self.lift = (hand.down || !far).then_some(Lift {
                from,
                to,
                dx: hand.down.then_some(dx),
            });
        }
        if hand.down {
            return None;
        }
        self.held = None;
        let lift = self.lift?;
        (lift.from != lift.to).then(|| bar_move(lift.from, lift.to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PINS: [&str; 4] = ["a", "b", "c", "d"];

    fn hand(x: f32, y: f32, down: bool) -> Hand {
        Hand {
            pointer: Some(pos2(x, y)),
            down,
            escape: false,
            bar: Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 48.0)),
            dock: Default::default(),
        }
    }

    /// A drag of the second app, pressed at (100, 20).
    fn pressed() -> Drag {
        let mut drag = Drag::default();
        drag.press("b", pos2(100.0, 20.0));
        drag
    }

    fn moved(action: Option<Action>) -> Option<(usize, usize)> {
        match action {
            Some(Action::MovePin(from, to)) => Some((on_bar(from)?, to)),
            _ => None,
        }
    }

    const EACH: [f32; 4] = [TASK_PITCH; 4];

    #[test]
    fn it_lands_left_right_and_between_the_others() {
        assert_eq!(landing(1, -500.0, &EACH), 0);
        assert_eq!(landing(1, 500.0, &EACH), 3);
        assert_eq!(landing(1, TASK_PITCH * 0.4, &EACH), 1);
        assert_eq!(landing(1, TASK_PITCH * 0.6, &EACH), 2);
        assert_eq!(landing(2, -TASK_PITCH, &EACH), 1);
        let moved =
            |widths: &[f32], from, to| [0, 1, 2, 3].map(|index| shift(widths, index, from, to));
        let p = TASK_PITCH;
        assert_eq!(moved(&EACH, 0, 2), [2.0 * p, -p, -p, 0.0]);
        assert_eq!(moved(&EACH, 3, 1), [0.0, p, p, -2.0 * p]);
        assert_eq!(moved(&EACH, 1, 1), [0.0; 4]);
        // An app with names takes more room than a pin without a window.
        let mixed = [320.0, 42.0, 160.0, 42.0];
        assert_eq!(moved(&mixed, 0, 2), [202.0, -320.0, -320.0, 0.0]);
        assert_eq!(landing(0, 30.0, &mixed), 0);
        assert_eq!(landing(0, 170.0, &mixed), 1);
        assert_eq!(landing(1, -30.0, &mixed), 0);
    }

    #[test]
    fn a_click_stays_a_click_until_the_pointer_has_moved() {
        let mut drag = pressed();
        assert!(drag.update(hand(105.0, 20.0, true), &PINS, &EACH).is_none());
        assert!(!drag.moving() && drag.lift().is_none());
        assert!(
            drag.update(hand(105.0, 20.0, false), &PINS, &EACH)
                .is_none()
        );
    }

    #[test]
    fn letting_go_puts_it_there() {
        let mut drag = pressed();
        assert!(drag.update(hand(190.0, 20.0, true), &PINS, &EACH).is_none());
        let lift = drag.lift().unwrap();
        assert_eq!((lift.from, lift.to, lift.dx), (1, 3, Some(90.0)));
        assert_eq!(
            moved(drag.update(hand(190.0, 20.0, false), &PINS, &EACH)),
            Some((1, 3))
        );
        assert_eq!(drag.lift().unwrap().dx, None);
        assert!(
            drag.update(hand(190.0, 20.0, false), &PINS, &EACH)
                .is_none()
        );
        assert_eq!(drag.lift(), None);
    }

    #[test]
    fn a_drag_is_given_up_with_escape_or_far_above_the_bar() {
        let mut drag = pressed();
        drag.update(hand(190.0, 20.0, true), &PINS, &EACH);
        let escape = Hand {
            escape: true,
            ..hand(190.0, 20.0, true)
        };
        assert!(drag.update(escape, &PINS, &EACH).is_none());
        assert_eq!(drag.lift(), None);
        assert!(drag.update(hand(150.0, 20.0, true), &PINS, &EACH).is_none());
        assert_eq!(drag.lift(), None);
        assert!(
            drag.update(hand(190.0, 20.0, false), &PINS, &EACH)
                .is_none()
        );

        let mut drag = pressed();
        drag.update(hand(190.0, -61.0, true), &PINS, &EACH);
        assert_eq!(drag.lift().unwrap().to, 1);
        assert!(
            drag.update(hand(190.0, -61.0, false), &PINS, &EACH)
                .is_none()
        );
        assert_eq!(drag.lift(), None);
        // A little above it still counts.
        let mut drag = pressed();
        assert_eq!(
            moved(drag.update(hand(190.0, -59.0, false), &PINS, &EACH)),
            Some((1, 3))
        );
    }

    #[test]
    fn the_pins_from_the_first_that_moves_are_pinned_again() {
        let pins = ["a", "b", "c", "d"].map(|name| Entry {
            label: name.to_owned(),
            path: name.into(),
            kind: Kind::App,
        });
        let none = std::collections::HashMap::new();
        let data = View {
            taskbar_pins: None,
            apps: &[],
            places: &[],
            pins: &pins,
            files: &[],
            tasks: &[],
            active: 0,
            icons: &none,
            app_icons: &std::collections::HashMap::new(),
            shortcut_ids: &std::collections::HashMap::new(),
            hotkey: "",
            clock: "",
            date: "",
            panel: Panel::Closed,
            session: false,
            shared: false,
            status: None,
            searching: false,
            file_search: false,
            appearance: Appearance::default(),
        };
        // What the model does with each pin that is toggled twice.
        let after = |from, to| {
            let mut list = pins.to_vec();
            for entry in repins(&data, from, to) {
                list.retain(|other| other.path != entry.path);
                list.push(entry);
            }
            list.into_iter()
                .map(|entry| entry.label)
                .collect::<String>()
        };
        assert_eq!(after(0, 2), "bcad");
        assert_eq!(after(3, 0), "dabc");
        assert_eq!(after(1, 1), "abcd");
        assert_eq!(after(1, 9), "abcd");
    }
}
