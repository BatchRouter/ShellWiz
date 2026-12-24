//! Displays: arrangement, size, rotation and brightness.
#[path = "../linux/pages/monitors.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{
    self, Align2, ComboBox, EventFilter, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};
use native::{Group, Light, Mode, Monitor, Output, Plan, Problem, State};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, fonts, palette, settings::settings_card};

const READ_INTERVAL: Duration = Duration::from_secs(2);
/// The desktop asks whether to keep a new layout, and goes back after this long.
const CONFIRM: Duration = Duration::from_secs(20);
/// At most 20 brightness changes a second reach the system.
const SLIDER_STEP: Duration = Duration::from_millis(50);
const PICTURE_HEIGHT: f32 = 210.;
const TURNS: [(u32, &str); 4] = [
    (0, "Landscape"),
    (3, "Portrait left"),
    (1, "Portrait right"),
    (2, "Upside down"),
];

/// What the person wants one connected display to do. They are kept in the
/// order of the state's monitors.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    on: bool,
    /// Displays at the same place show the same picture.
    x: i32,
    y: i32,
    mode: usize,
    scale: f64,
    transform: u32,
    primary: bool,
    underscan: bool,
}

fn preferred(monitor: &Monitor) -> usize {
    monitor
        .modes
        .iter()
        .position(|mode| mode.preferred)
        .unwrap_or(0)
}

fn draft_of(state: &State) -> Vec<Item> {
    state
        .monitors
        .iter()
        .map(|monitor| {
            let current = monitor.modes.iter().position(|mode| mode.current);
            let logical = state
                .logical
                .iter()
                .find(|logical| logical.monitors.contains(&monitor.ids))
                .filter(|_| current.is_some());
            let mode = current.unwrap_or_else(|| preferred(monitor));
            Item {
                on: logical.is_some(),
                x: logical.map_or(0, |logical| logical.x),
                y: logical.map_or(0, |logical| logical.y),
                mode,
                scale: logical.map_or(1., |logical| logical.scale),
                transform: logical.map_or(0, |logical| logical.transform),
                primary: logical.is_some_and(|logical| logical.primary),
                underscan: monitor.underscan.unwrap_or_default(),
            }
        })
        .collect()
}

fn plan_of(state: &State, draft: &[Item]) -> Plan {
    let groups = groups(draft)
        .into_iter()
        .map(|members| {
            let first = &draft[members[0]];
            Group {
                x: first.x,
                y: first.y,
                scale: first.scale,
                transform: first.transform,
                primary: first.primary,
                outputs: members
                    .iter()
                    .map(|&index| {
                        let monitor = &state.monitors[index];
                        Output {
                            ids: monitor.ids.clone(),
                            mode: monitor.modes[draft[index].mode].id.clone(),
                            underscan: monitor.underscan.map(|_| draft[index].underscan),
                            color_mode: monitor.color_mode,
                            rgb_range: monitor.rgb_range,
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    Plan {
        groups,
        layout_mode: state.layout_mode,
    }
}

/// The displays that are on, together where they show the same picture.
fn groups(draft: &[Item]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (index, item) in draft.iter().enumerate().filter(|(_, item)| item.on) {
        match groups
            .iter_mut()
            .find(|group| (draft[group[0]].x, draft[group[0]].y) == (item.x, item.y))
        {
            Some(group) => group.push(index),
            None => groups.push(vec![index]),
        }
    }
    groups
}

fn group_of(draft: &[Item], index: usize) -> Vec<usize> {
    groups(draft)
        .into_iter()
        .find(|group| group.contains(&index))
        .unwrap_or_else(|| vec![index])
}

fn mirrored(draft: &[Item]) -> bool {
    let groups = groups(draft);
    groups.len() == 1 && groups[0].len() > 1
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Area {
    fn right(self) -> i32 {
        self.x + self.w
    }
    fn bottom(self) -> i32 {
        self.y + self.h
    }
    fn overlaps(self, other: Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

/// How much of the desktop one display covers.
fn size(state: &State, index: usize, item: &Item) -> (i32, i32) {
    let mode = &state.monitors[index].modes[item.mode];
    let (mut w, mut h) = (mode.width, mode.height);
    if item.transform % 2 == 1 {
        (w, h) = (h, w);
    }
    if state.scaled_positions {
        let part = |length: i32| (f64::from(length) / item.scale).round() as i32;
        (w, h) = (part(w), part(h));
    }
    (w, h)
}

fn area(state: &State, draft: &[Item], index: usize) -> Area {
    let item = &draft[index];
    let (w, h) = size(state, index, item);
    Area {
        x: item.x,
        y: item.y,
        w,
        h,
    }
}

/// The free place nearest to `desired` where a display of this size touches
/// another one along an edge. Edges closer than `near` line up.
fn snap(size: (i32, i32), desired: (i32, i32), others: &[Area], near: i32) -> (i32, i32) {
    let (w, h) = size;
    let line_up = |wanted: i32, length: i32, start: i32, end: i32| {
        [start, end - length]
            .into_iter()
            .find(|edge| (edge - wanted).abs() <= near)
            .unwrap_or(wanted)
    };
    let mut places = Vec::new();
    for other in others {
        // Some of the two edges must be shared, a corner is not enough.
        let shared_x = w.min(other.w) / 10;
        let shared_y = h.min(other.h) / 10;
        let mut ys = vec![line_up(desired.1, h, other.y, other.bottom())];
        let mut xs = vec![line_up(desired.0, w, other.x, other.right())];
        for third in others {
            ys.extend([third.bottom(), third.y - h]);
            xs.extend([third.right(), third.x - w]);
        }
        for y in ys {
            let y = y.clamp(other.y - h + shared_y, other.bottom() - shared_y);
            places.extend([(other.x - w, y), (other.right(), y)]);
        }
        for x in xs {
            let x = x.clamp(other.x - w + shared_x, other.right() - shared_x);
            places.extend([(x, other.y - h), (x, other.bottom())]);
        }
    }
    let square = |place: &(i32, i32)| {
        let (x, y) = (
            i64::from(place.0 - desired.0),
            i64::from(place.1 - desired.1),
        );
        x * x + y * y
    };
    places
        .into_iter()
        .filter(|&(x, y)| {
            let area = Area { x, y, w, h };
            !others.iter().any(|other| area.overlaps(*other))
        })
        .min_by_key(square)
        .unwrap_or((0, 0))
}

/// New places after sizes changed. Each display stays on the same side of its
/// neighbour.
fn reflow(old: &[Area], sizes: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut order: Vec<usize> = (0..old.len()).collect();
    order.sort_by_key(|&index| (old[index].x, old[index].y));
    let mut placed: Vec<(usize, Area)> = Vec::new();
    for index in order {
        let (w, h) = sizes[index];
        let this = old[index];
        let near = placed.iter().min_by_key(|(other, _)| {
            let other = old[*other];
            let apart = |a: i32, b: i32, c: i32, d: i32| (c - b).max(a - d).max(0);
            apart(this.x, this.right(), other.x, other.right())
                + apart(this.y, this.bottom(), other.y, other.bottom())
        });
        let (x, y) = match near {
            None => (this.x, this.y),
            Some(&(other, new)) => {
                let was = old[other];
                // Equal edges stay equal. Otherwise the offset along the edge stays.
                let beside = || {
                    if this.y == was.y {
                        new.y
                    } else if this.bottom() == was.bottom() {
                        new.bottom() - h
                    } else {
                        new.y + this.y - was.y
                    }
                };
                let stacked = || {
                    if this.x == was.x {
                        new.x
                    } else if this.right() == was.right() {
                        new.right() - w
                    } else {
                        new.x + this.x - was.x
                    }
                };
                let wanted = if this.x >= was.right() {
                    (new.right(), beside())
                } else if this.right() <= was.x {
                    (new.x - w, beside())
                } else if this.y >= was.bottom() {
                    (stacked(), new.bottom())
                } else {
                    (stacked(), new.y - h)
                };
                let others: Vec<Area> = placed.iter().map(|(_, area)| *area).collect();
                snap((w, h), wanted, &others, 0)
            }
        };
        placed.push((index, Area { x, y, w, h }));
    }
    placed.sort_by_key(|(index, _)| *index);
    placed.into_iter().map(|(_, a)| (a.x, a.y)).collect()
}

/// Positions start at 0,0.
fn normalize(draft: &mut [Item]) {
    let on = || draft.iter().filter(|item| item.on);
    let (Some(left), Some(top)) = (on().map(|i| i.x).min(), on().map(|i| i.y).min()) else {
        return;
    };
    for item in draft.iter_mut().filter(|item| item.on) {
        item.x -= left;
        item.y -= top;
    }
}

/// Closes gaps and removes overlaps after `draft` changed from `before`.
fn settle(state: &State, before: &[Item], draft: &mut [Item]) {
    let groups = groups(draft);
    let old: Vec<Area> = groups
        .iter()
        .map(|members| {
            let index = members[0];
            let was = if before[index].on {
                &before[index]
            } else {
                &draft[index]
            };
            let (w, h) = size(state, index, was);
            Area {
                x: draft[index].x,
                y: draft[index].y,
                w,
                h,
            }
        })
        .collect();
    let sizes: Vec<_> = groups
        .iter()
        .map(|members| size(state, members[0], &draft[members[0]]))
        .collect();
    for (members, (x, y)) in groups.iter().zip(reflow(&old, &sizes)) {
        for &index in members {
            (draft[index].x, draft[index].y) = (x, y);
        }
    }
    normalize(draft);
}

/// Moves one display to a place the person pointed at.
fn place(state: &State, draft: &mut [Item], index: usize, desired: (i32, i32), near: i32) {
    let members = group_of(draft, index);
    let others: Vec<Area> = groups(draft)
        .into_iter()
        .filter(|group| !group.contains(&index))
        .map(|group| area(state, draft, group[0]))
        .collect();
    let (x, y) = snap(size(state, index, &draft[index]), desired, &others, near);
    for member in members {
        (draft[member].x, draft[member].y) = (x, y);
    }
}

/// An arrow key: the next place in that direction, if there is one. A place
/// straight ahead wins over one that also moves sideways.
fn nudge(state: &State, draft: &mut [Item], index: usize, (dx, dy): (i32, i32)) {
    let start = area(state, draft, index);
    for straight in [true, false] {
        for steps in 1..=64 {
            let mut moved = draft.to_vec();
            let desired = (
                start.x + dx * steps * (start.w / 8),
                start.y + dy * steps * (start.h / 8),
            );
            place(state, &mut moved, index, desired, 0);
            let (x, y) = (moved[index].x - start.x, moved[index].y - start.y);
            let sideways = x * dy + y * dx;
            if x * dx + y * dy > 0 && (!straight || sideways == 0) {
                draft.clone_from_slice(&moved);
                normalize(draft);
                return;
            }
        }
    }
}

fn pixels(mode: &Mode) -> (i32, i32) {
    (mode.width, mode.height)
}

/// Picture sizes that every one of these displays has, the largest first.
fn resolutions(state: &State, members: &[usize]) -> Vec<(i32, i32)> {
    let Some((&first, rest)) = members.split_first() else {
        return Vec::new();
    };
    let mut found: Vec<_> = state.monitors[first]
        .modes
        .iter()
        .map(pixels)
        .filter(|size| {
            rest.iter().all(|&index| {
                let modes = &state.monitors[index].modes;
                modes.iter().any(|mode| pixels(mode) == *size)
            })
        })
        .collect();
    found.sort_by_key(|&(w, h)| (-(i64::from(w) * i64::from(h)), -w));
    found.dedup();
    found
}

fn hertz(refresh: f64) -> String {
    let text = format!("{refresh:.2}");
    format!("{} Hz", text.trim_end_matches('0').trim_end_matches('.'))
}

/// The modes of this size, one for each refresh rate as shown, fastest first.
fn rates(monitor: &Monitor, size: (i32, i32), current: usize) -> Vec<usize> {
    let mut found: Vec<usize> = (0..monitor.modes.len())
        .filter(|&index| pixels(&monitor.modes[index]) == size)
        .collect();
    // Among equal rates the chosen mode wins, then one that is not interlaced.
    found.sort_by(|&a, &b| {
        let (one, two) = (&monitor.modes[a], &monitor.modes[b]);
        two.refresh
            .total_cmp(&one.refresh)
            .then((a != current).cmp(&(b != current)))
            .then(one.interlaced.cmp(&two.interlaced))
    });
    found.dedup_by_key(|index| hertz(monitor.modes[*index].refresh));
    found
}

/// The mode of this size closest to the wanted refresh rate, or the fastest.
fn mode_for(monitor: &Monitor, size: (i32, i32), refresh: Option<f64>) -> Option<usize> {
    let score = |index: &usize| {
        let mode = &monitor.modes[*index];
        let apart = refresh.map_or(-mode.refresh, |wanted| (mode.refresh - wanted).abs());
        (mode.interlaced, apart)
    };
    rates(monitor, size, usize::MAX).into_iter().min_by(|a, b| {
        let (a, b) = (score(a), score(b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    })
}

fn same_scale(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn nearest(scales: &[f64], wanted: f64) -> f64 {
    scales
        .iter()
        .copied()
        .min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))
        .unwrap_or(wanted)
}

/// The displays whose scale changes together with this one.
fn scaled_together(state: &State, draft: &[Item], index: usize) -> Vec<usize> {
    let mut members = group_of(draft, index);
    if state.one_scale {
        members = (0..draft.len())
            .filter(|&other| draft[other].on || other == index)
            .collect();
    }
    members
}

/// The scales every display that changes with this one can show.
fn scales(state: &State, draft: &[Item], index: usize) -> Vec<f64> {
    let list = |member: usize| &state.monitors[member].modes[draft[member].mode].scales;
    let members = scaled_together(state, draft, index);
    list(index)
        .iter()
        .copied()
        .filter(|&scale| {
            members
                .iter()
                .all(|&member| list(member).iter().any(|&s| same_scale(s, scale)))
        })
        .collect()
}

/// Gives this display, and those tied to it, the closest scale they all have.
fn set_scale(state: &State, draft: &mut [Item], index: usize, wanted: f64) {
    let scale = nearest(&scales(state, draft, index), wanted);
    for member in scaled_together(state, draft, index) {
        draft[member].scale = scale;
    }
}

fn set_resolution(state: &State, draft: &mut [Item], index: usize, size: (i32, i32)) {
    for member in group_of(draft, index) {
        let monitor = &state.monitors[member];
        let refresh = monitor.modes[draft[member].mode].refresh;
        if let Some(mode) = mode_for(monitor, size, Some(refresh)) {
            draft[member].mode = mode;
        }
    }
    set_scale(state, draft, index, draft[index].scale);
}

fn set_main(draft: &mut [Item], index: usize) {
    let members = group_of(draft, index);
    for (other, item) in draft.iter_mut().enumerate() {
        item.primary = members.contains(&other);
    }
}

/// The last display that is on stays on.
fn set_on(state: &State, draft: &mut [Item], index: usize, on: bool) {
    let count = draft.iter().filter(|item| item.on).count();
    if on == draft[index].on || (!on && count < 2) {
        return;
    }
    if on {
        let right = (0..draft.len())
            .filter(|&other| draft[other].on)
            .map(|other| area(state, draft, other).right())
            .max()
            .unwrap_or(0);
        let scale = draft
            .iter()
            .find(|item| item.on)
            .map_or(1., |item| item.scale);
        let item = &mut draft[index];
        item.on = true;
        item.primary = false;
        item.transform = 0;
        item.mode = preferred(&state.monitors[index]);
        (item.x, item.y) = (right, 0);
        set_scale(state, draft, index, scale);
    } else {
        draft[index].on = false;
        if std::mem::take(&mut draft[index].primary)
            && let Some(next) = draft.iter().position(|item| item.on)
        {
            set_main(draft, next);
        }
    }
}

/// Every display shows the same picture. False when they share no size.
fn mirror(state: &State, draft: &mut [Item]) -> bool {
    let all: Vec<usize> = (0..draft.len()).collect();
    let Some(&size) = resolutions(state, &all).first() else {
        return false;
    };
    let lead = draft.iter().position(|item| item.primary).unwrap_or(0);
    let (scale, transform) = (draft[lead].scale, draft[lead].transform);
    for (monitor, item) in state.monitors.iter().zip(draft.iter_mut()) {
        item.on = true;
        (item.x, item.y) = (0, 0);
        item.transform = transform;
        item.primary = true;
        item.mode = mode_for(monitor, size, None).unwrap_or(item.mode);
    }
    set_scale(state, draft, lead, scale);
    true
}

/// Side by side, the main display first.
fn line_up(state: &State, draft: &mut [Item]) {
    let mut order: Vec<usize> = (0..draft.len()).filter(|&i| draft[i].on).collect();
    order.sort_by_key(|&index| !draft[index].primary);
    let mut right = 0;
    for index in order {
        (draft[index].x, draft[index].y) = (right, 0);
        right += size(state, index, &draft[index]).0;
    }
}

fn extend(state: &State, draft: &mut [Item]) {
    let lead = draft.iter().position(|item| item.primary).unwrap_or(0);
    let scale = draft[lead].scale;
    for (monitor, item) in state.monitors.iter().zip(draft.iter_mut()) {
        item.mode = preferred(monitor);
    }
    // Each one is alone now, so only one of them is the main display.
    for (index, item) in draft.iter_mut().enumerate() {
        item.primary = index == lead;
        (item.x, item.y) = (index as i32, 0);
    }
    for index in 0..draft.len() {
        set_scale(state, draft, index, scale);
    }
    line_up(state, draft);
}

/// Preferred sizes at 100 %, side by side.
fn defaults(state: &State, draft: &[Item]) -> Vec<Item> {
    let main = draft
        .iter()
        .position(|item| item.primary)
        .or_else(|| state.monitors.iter().position(|monitor| monitor.builtin))
        .unwrap_or(0);
    let mut result: Vec<Item> = state
        .monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| Item {
            on: true,
            x: index as i32,
            y: 0,
            mode: preferred(monitor),
            scale: 1.,
            transform: 0,
            primary: index == main,
            underscan: false,
        })
        .collect();
    for index in 0..result.len() {
        set_scale(state, &mut result, index, 1.);
    }
    line_up(state, &mut result);
    result
}

/// Why nothing changed, in plain words.
fn refusal(reason: &str) -> &'static str {
    let has = |part: &str| reason.contains(part);
    if has("not adjacent") {
        "The displays must touch each other."
    } else if has("overlap") {
        "The displays must not cover each other."
    } else if has("scales must be identical") {
        "All displays must use the same scale."
    } else if has("Scale") && has("not valid") {
        "This scale does not work at this resolution."
    } else if has("displays changed") {
        "The displays changed, so nothing was applied."
    } else {
        "The system did not accept this layout."
    }
}

#[derive(Default)]
struct Slider {
    level: Option<u8>,
    /// Chosen, but not yet sent.
    wanted: Option<u8>,
    sent: Option<Instant>,
    job: Job<Result<(), String>>,
    error: Option<String>,
}

impl Slider {
    /// Sends the newest value, one call at a time and not too often.
    fn send(&mut self, ui: &Ui, light: Light) {
        if let Some(result) = self.job.finished() {
            self.error = result.err();
        }
        let Some(wanted) = self.wanted else {
            return;
        };
        ui.ctx().request_repaint_after(SLIDER_STEP);
        if !self.job.busy() && self.sent.is_none_or(|at| at.elapsed() >= SLIDER_STEP) {
            self.wanted = None;
            self.level = Some(wanted);
            self.sent = Some(Instant::now());
            self.job
                .start(ui, move || native::set_brightness(light, wanted));
        }
    }

    fn settled(&self) -> bool {
        self.wanted.is_none() && !self.job.busy()
    }
}

struct Drag {
    index: usize,
    /// Where the pointer would put it, in desktop positions.
    at: (f32, f32),
    zoom: f32,
    origin: Pos2,
}

#[derive(Default)]
pub struct Monitors {
    state: Option<Result<State, Problem>>,
    read: Job<Result<State, Problem>>,
    last_read: Option<Instant>,
    draft: Vec<Item>,
    /// The next answer replaces the draft without a remark.
    fresh: bool,
    selected: usize,
    drag: Option<Drag>,
    applying: Job<Result<(), String>>,
    /// When a new layout was applied, while the desktop may still be asking.
    asked: Option<Instant>,
    /// Why something did not happen.
    note: Option<&'static str>,
    to_apply: bool,
    lights: [Slider; 2],
    light_read: Job<[Option<u8>; 2]>,
    lights_read_at: Option<Instant>,
}

const LIGHTS: [(Light, &str, u8); 2] = [
    (Light::Screen, "Screen", 1),
    (Light::Keyboard, "Keyboard", 0),
];

impl Monitors {
    /// False once it is known that this desktop has no display service.
    pub fn available(&self) -> bool {
        !matches!(self.state, Some(Err(Problem::Missing)))
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.follow_apply(ui);
        self.follow_displays(ui);
        ui.ctx().request_repaint_after(READ_INTERVAL);
        let state = match &self.state {
            Some(Ok(state)) => Some(state.clone()),
            Some(Err(Problem::Missing)) => None,
            Some(Err(Problem::Failed(error))) => {
                center::warning(ui, &format!("Could not read the displays. {error}"));
                None
            }
            None => {
                center::waiting(ui, "Reading the displays");
                None
            }
        };
        match &state {
            Some(state) if !state.monitors.is_empty() => {
                ui.add_enabled_ui(!self.applying.busy(), |ui| {
                    self.picture(ui, state);
                    self.apply_row(ui, state);
                    self.choices(ui, state);
                });
            }
            Some(_) => center::muted(ui, "No display is connected."),
            None => {}
        }
        self.brightness(ui);
        if let Some(state) = &state
            && !state.monitors.is_empty()
        {
            let reset = defaults(state, &self.draft);
            let enabled = !self.applying.busy() && reset != self.draft;
            if ui
                .add_enabled(
                    enabled,
                    Button::secondary(Icon::Refresh, "Reset to defaults"),
                )
                .clicked()
            {
                self.draft = reset;
                self.note = None;
                self.to_apply = true;
            }
        }
    }

    fn follow_displays(&mut self, ui: &Ui) {
        if let Some(result) = self.read.finished()
            && !self.applying.busy()
        {
            self.take(result);
        }
        if !self.applying.busy()
            && !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::read);
        }
    }

    /// Changes being made are only dropped when the displays changed.
    fn take(&mut self, result: Result<State, Problem>) {
        let fresh = std::mem::take(&mut self.fresh);
        if !fresh && self.state.as_ref() == Some(&result) {
            return;
        }
        // The desktop went back, or something else changed the layout.
        if !fresh {
            self.asked = None;
        }
        if let Ok(state) = &result {
            let chosen = match &self.state {
                Some(Ok(old)) => {
                    if !fresh && plan_of(old, &self.draft) != plan_of(old, &draft_of(old)) {
                        self.note = Some("The displays changed, so your changes were dropped.");
                    }
                    old.monitors.get(self.selected).map(|m| m.ids.clone())
                }
                _ => None,
            };
            self.draft = draft_of(state);
            self.drag = None;
            self.selected = chosen
                .and_then(|ids| state.monitors.iter().position(|m| m.ids == ids))
                .or_else(|| self.draft.iter().position(|item| item.primary))
                .unwrap_or(0);
        }
        self.state = Some(result);
    }

    fn follow_apply(&mut self, ui: &Ui) {
        let Some(result) = self.applying.finished() else {
            return;
        };
        match result {
            Ok(()) => self.asked = Some(Instant::now()),
            Err(reason) => self.note = Some(refusal(&reason)),
        }
        // Show what the system really has now.
        self.fresh = true;
        self.last_read = None;
        self.read = Job::default();
        ui.ctx().request_repaint();
    }

    fn picture(&mut self, ui: &mut Ui, state: &State) {
        let colors = palette(ui.ctx());
        let (frame, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), PICTURE_HEIGHT), Sense::hover());
        ui.painter().rect(
            frame,
            10,
            colors.surface,
            Stroke::new(1.0_f32, colors.line),
            StrokeKind::Inside,
        );
        let groups = groups(&self.draft);
        let (zoom, origin) = match &self.drag {
            Some(drag) => (drag.zoom, drag.origin),
            None => fit(
                frame,
                &groups
                    .iter()
                    .map(|members| area(state, &self.draft, members[0]))
                    .collect::<Vec<_>>(),
            ),
        };
        let near = (12. / zoom) as i32;
        let movable = groups.len() > 1;
        for members in &groups {
            let lead = members
                .iter()
                .copied()
                .find(|&m| m == self.selected)
                .unwrap_or(members[0]);
            let first = members[0];
            // The dragged one is drawn where letting go would put it.
            let mut shown = self.draft.clone();
            if let Some(drag) = self.drag.as_ref().filter(|d| members.contains(&d.index)) {
                let desired = (drag.at.0 as i32, drag.at.1 as i32);
                place(state, &mut shown, drag.index, desired, near);
            }
            let place_now = area(state, &shown, first);
            let rect = Rect::from_min_size(
                origin + vec2(place_now.x as f32, place_now.y as f32) * zoom,
                vec2(place_now.w as f32, place_now.h as f32) * zoom,
            )
            .shrink(1.5);
            let sense = if movable {
                Sense::click_and_drag()
            } else {
                Sense::click()
            };
            let response = ui.interact(rect, Id::new(("display-box", first)), sense);
            let names: Vec<_> = members
                .iter()
                .map(|&m| state.monitors[m].name.as_str())
                .collect();
            let numbers: Vec<_> = members.iter().map(|m| (m + 1).to_string()).collect();
            let label = format!("Display {}, {}", numbers.join(" and "), names.join(" and "));
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    true,
                    members.contains(&self.selected),
                    &label,
                )
            });
            let selected = members.contains(&self.selected);
            let main = shown[first].primary;
            let painter = ui.painter().with_clip_rect(frame);
            painter.rect(
                rect,
                7,
                if main { colors.active } else { colors.bg },
                Stroke::new(
                    if selected { 2.5_f32 } else { 1.0 },
                    if selected || response.has_focus() {
                        colors.accent
                    } else {
                        colors.line
                    },
                ),
                StrokeKind::Inside,
            );
            let inside = painter.with_clip_rect(rect.intersect(frame));
            inside.text(
                rect.center() - vec2(0., 7.),
                Align2::CENTER_CENTER,
                numbers.join(" · "),
                fonts::font(ui.ctx(), 19., fonts::HEADING),
                colors.text,
            );
            let detail = if main && movable {
                "Main display".to_owned()
            } else {
                names.join(", ")
            };
            inside.text(
                rect.center() + vec2(0., 13.),
                Align2::CENTER_CENTER,
                detail,
                fonts::font(ui.ctx(), 11.5, fonts::REGULAR),
                colors.muted,
            );
            if response.clicked() || response.drag_started() {
                self.selected = lead;
                response.request_focus();
            }
            if response.drag_started() {
                let start = area(state, &self.draft, first);
                self.drag = Some(Drag {
                    index: first,
                    at: (start.x as f32, start.y as f32),
                    zoom,
                    origin,
                });
            }
            if let Some(drag) = self.drag.as_mut().filter(|d| d.index == first) {
                let moved = response.drag_delta() / drag.zoom;
                drag.at = (drag.at.0 + moved.x, drag.at.1 + moved.y);
                if response.drag_stopped() {
                    let desired = (drag.at.0 as i32, drag.at.1 as i32);
                    place(state, &mut self.draft, first, desired, near);
                    normalize(&mut self.draft);
                    self.drag = None;
                    self.note = None;
                }
            }
            if movable && response.has_focus() {
                self.arrows(ui, state, response.id, lead);
            }
        }
        if state.monitors.len() > 1 {
            if movable {
                center::muted(ui, "Drag the displays to arrange them.");
            }
            self.names(ui, state);
            self.sharing(ui, state);
        }
    }

    fn arrows(&mut self, ui: &mut Ui, state: &State, id: Id, index: usize) {
        // Otherwise the arrows move the focus to another control.
        ui.memory_mut(|memory| {
            let filter = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            };
            memory.set_focus_lock_filter(id, filter);
        });
        for (key, direction) in [
            (Key::ArrowLeft, (-1, 0)),
            (Key::ArrowRight, (1, 0)),
            (Key::ArrowUp, (0, -1)),
            (Key::ArrowDown, (0, 1)),
        ] {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                nudge(state, &mut self.draft, index, direction);
                self.note = None;
                ui.ctx().request_repaint();
            }
        }
    }

    /// Needed for displays that are off or share a box in the picture.
    fn names(&mut self, ui: &mut Ui, state: &State) {
        if !mirrored(&self.draft) && self.draft.iter().all(|item| item.on) {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (index, monitor) in state.monitors.iter().enumerate() {
                let off = if self.draft[index].on { "" } else { " (off)" };
                let text = format!("{}  {}{off}", index + 1, monitor.name);
                ui.selectable_value(&mut self.selected, index, text);
            }
        });
    }

    fn sharing(&mut self, ui: &mut Ui, state: &State) {
        if !state.can_mirror {
            return;
        }
        let all: Vec<usize> = (0..state.monitors.len()).collect();
        let possible = !resolutions(state, &all).is_empty();
        let was = mirrored(&self.draft);
        let mut same = was;
        ui.horizontal_wrapped(|ui| {
            wiz_ui::radio_value(ui, &mut same, false, "Extend");
            ui.add_enabled_ui(possible, |ui| {
                wiz_ui::radio_value(ui, &mut same, true, "Show the same on all");
            });
        });
        if !possible {
            center::muted(ui, "These displays have no picture size in common.");
        }
        if same != was {
            if same {
                mirror(state, &mut self.draft);
            } else {
                extend(state, &mut self.draft);
            }
            self.note = None;
        }
    }

    fn choices(&mut self, ui: &mut Ui, state: &State) {
        let index = self.selected.min(state.monitors.len() - 1);
        let monitor = &state.monitors[index];
        let title = if state.monitors.len() > 1 {
            format!("{}  {}", index + 1, monitor.name)
        } else {
            monitor.name.clone()
        };
        let before = self.draft.clone();
        let draft = &mut self.draft;
        settings_card(ui, &title, None, |ui| {
            let same = mirrored(draft);
            if state.monitors.len() > 1 && !same {
                let count = draft.iter().filter(|item| item.on).count();
                let mut on = draft[index].on;
                ui.add_enabled_ui(!on || count > 1, |ui| {
                    crate::desktop::switch_row(ui, "Use this display", &mut on);
                });
                set_on(state, draft, index, on);
            }
            if !draft[index].on {
                return;
            }
            size_rows(ui, state, draft, index);
            if monitor.underscan.is_some() {
                crate::desktop::switch_row(ui, "Adjust for TV", &mut draft[index].underscan);
            }
            if groups(draft).len() > 1 {
                let was = draft[index].primary;
                let mut main = was;
                ui.add_enabled_ui(!was, |ui| {
                    crate::desktop::switch_row(ui, "Main display", &mut main);
                });
                if main && !was {
                    set_main(draft, index);
                }
            }
        });
        if self.draft != before {
            // A display that is off has no place, so only its switch moves others.
            settle(state, &before, &mut self.draft);
            self.note = None;
        }
    }

    /// Apply and Cancel while something is changed, and what came of it.
    fn apply_row(&mut self, ui: &mut Ui, state: &State) {
        let saved = draft_of(state);
        if plan_of(state, &self.draft) != plan_of(state, &saved) {
            let row = ui.horizontal(|ui| {
                let apply = Button::primary(Icon::Check, "Apply");
                if ui.add_enabled(self.drag.is_none(), apply).clicked() {
                    self.note = None;
                    self.asked = None;
                    let plan = plan_of(state, &self.draft);
                    self.applying.start(ui, move || native::apply(&plan));
                }
                if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                    self.draft = saved;
                    self.note = None;
                }
            });
            if std::mem::take(&mut self.to_apply) {
                row.response.scroll_to_me(Some(egui::Align::Center));
            }
        } else if self.asked.is_some_and(|at| at.elapsed() < CONFIRM) {
            center::muted(ui, "Answer the question on the screen to keep this.");
        }
        if let Some(note) = self.note {
            center::warning(ui, note);
        }
    }

    fn brightness(&mut self, ui: &mut Ui) {
        if let Some(levels) = self.light_read.finished() {
            for (slider, level) in self.lights.iter_mut().zip(levels) {
                if slider.settled() {
                    slider.level = level;
                }
            }
        }
        if !self.light_read.busy()
            && self.lights.iter().all(Slider::settled)
            && self
                .lights_read_at
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.lights_read_at = Some(Instant::now());
            self.light_read
                .start(ui, || LIGHTS.map(|(light, ..)| native::brightness(light)));
        }
        if self.lights.iter().any(|slider| slider.level.is_some()) {
            settings_card(ui, "Brightness", None, |ui| {
                for (slider, (_, name, least)) in self.lights.iter_mut().zip(LIGHTS) {
                    let Some(level) = slider.level else {
                        continue;
                    };
                    let mut value = slider.wanted.unwrap_or(level);
                    let changed = center::row(ui, name, "", |ui| {
                        ui.spacing_mut().slider_width = 220.;
                        // The rail must be seen on the card.
                        let colors = palette(ui.ctx());
                        ui.visuals_mut().selection.bg_fill = colors.accent;
                        ui.visuals_mut().widgets.inactive.bg_fill = colors.line;
                        let bar = egui::Slider::new(&mut value, least..=100)
                            .suffix(" %")
                            .trailing_fill(true);
                        ui.add(bar).changed()
                    });
                    if changed {
                        slider.wanted = Some(value);
                    }
                    if let Some(error) = &slider.error {
                        center::warning(ui, error);
                    }
                }
            });
        }
        for (slider, (light, ..)) in self.lights.iter_mut().zip(LIGHTS) {
            slider.send(ui, light);
        }
    }
}

/// Resolution, refresh rate, scale and rotation of one display.
fn size_rows(ui: &mut Ui, state: &State, draft: &mut [Item], index: usize) {
    let monitor = &state.monitors[index];
    let current = draft[index].mode;
    let size = pixels(&monitor.modes[current]);
    let text = |(w, h): (i32, i32)| format!("{w} × {h}");

    let mut chosen = size;
    let sizes = resolutions(state, &group_of(draft, index));
    center::row(ui, "Resolution", "", |ui| {
        ComboBox::from_id_salt("resolution")
            .selected_text(text(size))
            .width(170.)
            .show_ui(ui, |ui| {
                for size in sizes {
                    ui.selectable_value(&mut chosen, size, text(size));
                }
            });
    });
    if chosen != size {
        set_resolution(state, draft, index, chosen);
        return;
    }

    let mut mode = current;
    center::row(ui, "Refresh rate", "", |ui| {
        ComboBox::from_id_salt("refresh")
            .selected_text(hertz(monitor.modes[current].refresh))
            .width(170.)
            .show_ui(ui, |ui| {
                for rate in rates(monitor, size, current) {
                    ui.selectable_value(&mut mode, rate, hertz(monitor.modes[rate].refresh));
                }
            });
    });
    if mode != current {
        draft[index].mode = mode;
        set_scale(state, draft, index, draft[index].scale);
    }

    let percent = |scale: f64| format!("{} %", (scale * 100.).round());
    let mut scale = draft[index].scale;
    let offered = scales(state, draft, index);
    center::row(ui, "Scale", "", |ui| {
        ComboBox::from_id_salt("scale")
            .selected_text(percent(scale))
            .width(170.)
            .show_ui(ui, |ui| {
                for choice in offered {
                    ui.selectable_value(&mut scale, choice, percent(choice));
                }
            });
    });
    if !same_scale(scale, draft[index].scale) {
        set_scale(state, draft, index, scale);
    }

    let mut turn = draft[index].transform;
    let name = |turn| {
        TURNS
            .iter()
            .find(|(value, _)| *value == turn)
            .map_or("Flipped", |(_, name)| name)
    };
    center::row(ui, "Rotation", "", |ui| {
        ComboBox::from_id_salt("rotation")
            .selected_text(name(turn))
            .width(170.)
            .show_ui(ui, |ui| {
                for (value, name) in TURNS {
                    ui.selectable_value(&mut turn, value, name);
                }
            });
    });
    if turn != draft[index].transform {
        for member in group_of(draft, index) {
            draft[member].transform = turn;
        }
    }
}

/// How large one desktop position is drawn, and where 0,0 goes. Leaves room to
/// drag the largest display to either side and above or below.
fn fit(frame: Rect, areas: &[Area]) -> (f32, Pos2) {
    let left = areas.iter().map(|a| a.x).min().unwrap_or(0) as f32;
    let top = areas.iter().map(|a| a.y).min().unwrap_or(0) as f32;
    let right = areas.iter().map(|a| a.right()).max().unwrap_or(1) as f32;
    let bottom = areas.iter().map(|a| a.bottom()).max().unwrap_or(1) as f32;
    let room = |longest: Option<i32>| match longest {
        Some(longest) if areas.len() > 1 => longest as f32,
        _ => 0.,
    };
    let wide = right - left + 2. * room(areas.iter().map(|a| a.w).max());
    let high = bottom - top + room(areas.iter().map(|a| a.h).max());
    let zoom = ((frame.width() - 24.) / wide).min((frame.height() - 24.) / high);
    let middle = vec2(left + right, top + bottom) / 2.;
    (
        zoom,
        pos2(frame.center().x, frame.center().y) - middle * zoom,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: i32, height: i32, refresh: f64, scales: &[f64]) -> Mode {
        Mode {
            id: format!("{width}x{height}@{refresh}"),
            width,
            height,
            refresh,
            scales: scales.to_vec(),
            preferred: false,
            current: false,
            interlaced: false,
        }
    }

    fn monitor(name: &str, mut modes: Vec<Mode>) -> Monitor {
        modes[0].preferred = true;
        modes[0].current = true;
        Monitor {
            ids: (name.into(), "V".into(), "P".into(), name.into()),
            name: name.into(),
            builtin: false,
            modes,
            underscan: None,
            color_mode: None,
            rgb_range: None,
        }
    }

    /// A laptop panel with a smaller screen to its right.
    fn two() -> State {
        let big = monitor(
            "A",
            vec![
                mode(1920, 1080, 60., &[1., 2.]),
                mode(1280, 720, 60., &[1.]),
                mode(1920, 1080, 48., &[1., 2.]),
            ],
        );
        let small = monitor(
            "B",
            vec![
                mode(1600, 900, 75., &[1., 1.25]),
                mode(1280, 720, 60., &[1.]),
                mode(1280, 720, 75., &[1.]),
            ],
        );
        let logical = |x, primary, monitor: &Monitor| native::Logical {
            x,
            y: 0,
            scale: 1.,
            transform: 0,
            primary,
            monitors: vec![monitor.ids.clone()],
        };
        State {
            logical: vec![logical(0, true, &big), logical(1920, false, &small)],
            monitors: vec![big, small],
            scaled_positions: false,
            one_scale: true,
            can_mirror: true,
            layout_mode: None,
        }
    }

    fn places(draft: &[Item]) -> Vec<(i32, i32)> {
        draft.iter().map(|item| (item.x, item.y)).collect()
    }

    #[test]
    fn a_dragged_display_snaps_to_an_edge_without_overlap() {
        let others = [Area {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        }];
        let at = |desired| snap((1600, 900), desired, &others, 40);
        assert_eq!(at((-1500, 10)), (-1600, 0));
        assert_eq!(at((1900, 200)), (1920, 180));
        assert_eq!(at((250, 1000)), (250, 1080));
        // Far away still touches by more than a corner.
        assert_eq!(at((5000, 5000)).1, 1080 - 90);
        assert_eq!(snap((10, 10), (7, 7), &[], 1), (0, 0));
    }

    #[test]
    fn dragging_to_the_left_moves_the_start_to_zero() {
        let state = two();
        let mut draft = draft_of(&state);
        place(&state, &mut draft, 1, (-1700, 0), 20);
        normalize(&mut draft);
        assert_eq!(places(&draft), [(1600, 0), (0, 0)]);
    }

    #[test]
    fn arrows_move_to_the_other_side_and_along_an_edge() {
        let state = two();
        let mut draft = draft_of(&state);
        nudge(&state, &mut draft, 1, (-1, 0));
        assert_eq!(places(&draft), [(1600, 0), (0, 0)]);
        nudge(&state, &mut draft, 1, (0, 1));
        assert!(draft[1].y > 0 && draft[1].x == 0);
    }

    #[test]
    fn a_smaller_or_turned_display_leaves_no_gap() {
        let state = two();
        let before = draft_of(&state);
        let mut draft = before.clone();
        set_resolution(&state, &mut draft, 0, (1280, 720));
        settle(&state, &before, &mut draft);
        assert_eq!(places(&draft), [(0, 0), (1280, 0)]);
        let before = draft.clone();
        draft[0].transform = 1;
        settle(&state, &before, &mut draft);
        assert_eq!(places(&draft), [(0, 0), (720, 0)]);
    }

    #[test]
    fn scaled_positions_count_scaled_sizes() {
        let mut state = two();
        state.scaled_positions = true;
        let mut draft = draft_of(&state);
        draft[0].scale = 2.;
        assert_eq!(size(&state, 0, &draft[0]), (960, 540));
    }

    #[test]
    fn choices_follow_the_modes_of_the_display() {
        let state = two();
        assert_eq!(resolutions(&state, &[0]), [(1920, 1080), (1280, 720)]);
        assert_eq!(rates(&state.monitors[0], (1920, 1080), 0), [0, 2]);
        assert_eq!(mode_for(&state.monitors[1], (1280, 720), None), Some(2));
        assert_eq!(
            mode_for(&state.monitors[1], (1280, 720), Some(60.)),
            Some(1)
        );
        assert_eq!(hertz(60.020423), "60.02 Hz");
        assert_eq!(hertz(120.), "120 Hz");
        // One scale for all: only what both have.
        let mut draft = draft_of(&state);
        assert_eq!(scales(&state, &draft, 0), [1.]);
        set_on(&state, &mut draft, 1, false);
        assert_eq!(scales(&state, &draft, 0), [1., 2.]);
        set_scale(&state, &mut draft, 0, 1.9);
        assert_eq!(draft[0].scale, 2.);
    }

    #[test]
    fn mirroring_uses_the_largest_common_size() {
        let state = two();
        let mut draft = draft_of(&state);
        assert!(mirror(&state, &mut draft));
        assert!(mirrored(&draft));
        assert_eq!((draft[0].mode, draft[1].mode), (1, 2));
        let plan = plan_of(&state, &draft);
        assert_eq!(plan.groups.len(), 1);
        assert_eq!(plan.groups[0].outputs.len(), 2);
        assert!(plan.groups[0].primary);
        extend(&state, &mut draft);
        assert_eq!(places(&draft), [(0, 0), (1920, 0)]);
        assert!(draft[0].primary && !draft[1].primary);
    }

    #[test]
    fn the_last_display_stays_on_and_the_main_one_moves() {
        let state = two();
        let mut draft = draft_of(&state);
        set_on(&state, &mut draft, 0, false);
        assert!(!draft[0].on && draft[1].primary);
        set_on(&state, &mut draft, 1, false);
        assert!(draft[1].on);
        let before = draft.clone();
        set_on(&state, &mut draft, 0, true);
        settle(&state, &before, &mut draft);
        assert_eq!(places(&draft), [(1600, 0), (0, 0)]);
    }

    #[test]
    fn defaults_are_preferred_sizes_with_the_main_display_first() {
        let state = two();
        let mut draft = draft_of(&state);
        set_main(&mut draft, 1);
        draft[0].mode = 1;
        draft[0].transform = 2;
        let reset = defaults(&state, &draft);
        assert_eq!((reset[0].mode, reset[0].transform), (0, 0));
        assert_eq!(places(&reset), [(1600, 0), (0, 0)]);
    }

    #[test]
    fn a_refusal_is_told_in_plain_words() {
        assert_eq!(
            refusal("Logical monitors not adjacent"),
            "The displays must touch each other."
        );
        assert_eq!(
            refusal("Scale 1.5 not valid for resolution 800x600"),
            "This scale does not work at this resolution."
        );
        assert_eq!(
            refusal("GDBus.Error: something internal"),
            "The system did not accept this layout."
        );
    }
}
