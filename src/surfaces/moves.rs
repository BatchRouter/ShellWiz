//! How the apps on the taskbar come, make room, and answer a press.
use super::*;
use eframe::egui::Context;
use wiz_ui::motion::{self, Speed};

/// How long an app may take to show its window.
const PATIENCE: f64 = 8.0;
/// The length of one pulse while an app starts.
const PULSE: f64 = 0.9;

#[derive(Default)]
pub(super) struct Moves {
    /// The apps of the last frame, each with the number of its arrival, so
    /// that one that returns does not come from where it was before.
    apps: Vec<(String, u32)>,
    arrivals: u32,
    /// The app that was started last, and when.
    starting: Option<(String, f64)>,
    pub(super) drag: drag::Drag,
    pub(super) wheel: wheel::Wheel,
}

/// How to draw an app right now. Clicks always count for its real place.
#[derive(Clone, Copy)]
pub(super) struct Look {
    /// How far it still is from its place.
    pub(super) shift: f32,
    /// How much of it has come in.
    pub(super) shown: f32,
    /// How bright it is while it starts.
    pub(super) light: f32,
    /// Whether it is in the hand, above the others.
    pub(super) lifted: bool,
}

impl Moves {
    pub(super) fn update(&mut self, context: &Context, apps: &[BarApp<'_>]) {
        let now = context.input(|input| input.time);
        let first = self.apps.is_empty();
        let arrivals = &mut self.arrivals;
        self.apps = apps
            .iter()
            .map(|app| {
                let known = self.apps.iter().find(|(key, _)| *key == app.key);
                let arrival = known.map_or_else(
                    || {
                        *arrivals += 1;
                        // What was there from the start does not move in.
                        motion::enter(context, ("bar app", *arrivals), first);
                        *arrivals
                    },
                    |(_, arrival)| *arrival,
                );
                (app.key.clone(), arrival)
            })
            .collect();
        if let Some((key, since)) = &self.starting {
            let waiting = apps
                .iter()
                .any(|app| app.key == *key && app.windows.is_empty());
            if !waiting || now - since > PATIENCE {
                self.starting = None;
            }
        }
    }

    pub(super) fn start(&mut self, context: &Context, key: &str) {
        self.starting = Some((key.to_owned(), context.input(|input| input.time)));
    }

    /// `strip` is how far the whole row still is from its place.
    pub(super) fn look(&self, context: &Context, index: usize, strip: f32) -> Look {
        let (key, arrival) = &self.apps[index];
        let place = index as f32 * TASK_PITCH;
        let lift = self.drag.lift();
        let held = lift
            .filter(|lift| lift.from == index)
            .and_then(|lift| lift.dx);
        let (goal, speed) = match (held, lift) {
            (Some(dx), _) => (place + dx, Speed::None),
            (None, Some(lift)) => {
                let at = drag::shown_at(index, lift.from, lift.to);
                (at as f32 * TASK_PITCH, Speed::Large)
            }
            (None, None) => (place, Speed::Large),
        };
        let id = ("bar app", *arrival);
        let since = self
            .starting
            .as_ref()
            .filter(|(starting, _)| starting == key && motion::on(context))
            .map(|(_, since)| context.input(|input| input.time) - since);
        if since.is_some() {
            context.request_repaint();
        }
        Look {
            shift: motion::number(context, id, goal, speed) - place + strip,
            shown: motion::enter(context, id, true),
            light: since.map_or(1.0, pulse),
            lifted: held.is_some(),
        }
    }
}

/// From full to a bit over half and back.
fn pulse(since: f64) -> f32 {
    let turn = (since / PULSE * std::f64::consts::TAU).cos() as f32;
    0.78 + 0.22 * turn
}

/// How far something in the bar still is from `x`. A bar of another size starts
/// anew, because then everything has another place.
pub(super) fn slide(context: &Context, name: &str, surface: Rect, x: f32) -> f32 {
    let id = ("bar", name, surface.width().to_bits());
    motion::number(context, id, x, Speed::Large) - x
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::RawInput;

    fn apps(keys: &[&'static str]) -> Vec<BarApp<'static>> {
        keys.iter()
            .map(|key| BarApp {
                key: (*key).to_owned(),
                pin: None,
                windows: Vec::new(),
            })
            .collect()
    }

    fn context(length: f32) -> Context {
        let context = Context::default();
        context.global_style_mut(|style| style.animation_time = length);
        context
    }

    /// The looks of all apps at one moment.
    fn at(moves: &mut Moves, context: &Context, time: f64, keys: &[&'static str]) -> Vec<Look> {
        let input = RawInput {
            time: Some(time),
            predicted_dt: 0.0,
            ..RawInput::default()
        };
        let mut looks = Vec::new();
        let _ = context.run_ui(input, |ui| {
            let apps = apps(keys);
            moves.update(ui.ctx(), &apps);
            looks = (0..apps.len())
                .map(|index| moves.look(ui.ctx(), index, 0.0))
                .collect();
        });
        looks
    }

    fn at_rest(look: &Look) -> bool {
        look.shift == 0.0 && look.shown == 1.0 && look.light == 1.0
    }

    #[test]
    fn icons_make_room_and_what_was_there_from_the_start_stays_still() {
        let (mut moves, context) = (Moves::default(), context(motion::LENGTH));
        assert!(at(&mut moves, &context, 0.0, &[]).is_empty());
        assert!(
            at(&mut moves, &context, 1.0, &["a", "b"])
                .iter()
                .all(at_rest)
        );
        // One goes, and the next one closes the gap.
        let looks = at(&mut moves, &context, 2.0, &["b"]);
        assert_eq!((looks[0].shift, looks[0].shown), (TASK_PITCH, 1.0));
        let looks = at(&mut moves, &context, 2.05, &["b"]);
        assert!(looks[0].shift > 0.0 && looks[0].shift < TASK_PITCH);
        assert!(at_rest(&at(&mut moves, &context, 2.2, &["b"])[0]));
        // It returns, fading in at its new place.
        let looks = at(&mut moves, &context, 3.0, &["b", "a"]);
        assert!(at_rest(&looks[0]));
        assert_eq!((looks[1].shift, looks[1].shown), (0.0, 0.0));
        assert!(
            at(&mut moves, &context, 3.2, &["b", "a"])
                .iter()
                .all(at_rest)
        );
    }

    #[test]
    fn a_started_app_pulses_until_its_window_is_there_or_it_took_too_long() {
        let (mut moves, context) = (Moves::default(), context(motion::LENGTH));
        at(&mut moves, &context, 0.0, &["a", "b"]);
        moves.start(&context, "b");
        let looks = at(&mut moves, &context, PULSE * 0.5, &["a", "b"]);
        assert!(at_rest(&looks[0]));
        assert!((looks[1].light - 0.56).abs() < 0.01, "{}", looks[1].light);
        assert!(
            at(&mut moves, &context, PATIENCE + 0.1, &["a", "b"])
                .iter()
                .all(at_rest)
        );
    }

    #[test]
    fn neighbors_make_room_and_a_drag_given_up_goes_back() {
        let keys = ["a", "b", "c"];
        for length in [motion::LENGTH, 0.0] {
            let (mut moves, context) = (Moves::default(), context(length));
            at(&mut moves, &context, 0.0, &keys);
            let origin = pos2(0.0, 20.0);
            moves.drag.press("a", origin);
            let hand = |x: f32, escape| drag::Hand {
                pointer: Some(pos2(x, 20.0)),
                down: true,
                escape,
                top: 0.0,
            };
            moves.drag.update(hand(2.0 * TASK_PITCH, false), &keys);
            let looks = at(&mut moves, &context, 1.0, &keys);
            assert!(looks[0].lifted);
            assert_eq!(looks[0].shift, 2.0 * TASK_PITCH);
            let looks = at(&mut moves, &context, 2.0, &keys);
            assert_eq!([looks[1].shift, looks[2].shift], [-TASK_PITCH; 2]);
            moves.drag.update(hand(2.0 * TASK_PITCH, true), &keys);
            let looks = at(&mut moves, &context, 3.0, &keys);
            assert!(!looks[0].lifted);
            // With animations off all are back in the same frame.
            assert_eq!(looks[0].shift == 0.0, length == 0.0);
            assert!(at(&mut moves, &context, 4.0, &keys).iter().all(at_rest));
        }
    }

    #[test]
    fn nothing_moves_when_animations_are_off() {
        let (mut moves, context) = (Moves::default(), context(0.0));
        at(&mut moves, &context, 0.0, &["a", "b"]);
        moves.start(&context, "b");
        for (time, keys) in [(1.0, &["b"][..]), (2.0, &["c", "b"]), (2.1, &["b", "c"])] {
            assert!(at(&mut moves, &context, time, keys).iter().all(at_rest));
        }
    }
}
