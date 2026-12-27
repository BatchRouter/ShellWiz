//! Mouse and keyboard: what belongs to a frame stays here, the rest goes to the apps.

use std::time::Duration;

use egui::pos2;
use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent,
        KeyState, KeyboardKeyEvent, MouseButton, PointerAxisEvent, PointerButtonEvent,
        PointerMotionEvent, Switch, SwitchState, SwitchToggleEvent,
    },
    backend::renderer::element::solid::SolidColorBuffer,
    desktop::{Window, WindowSurfaceType, layer_map_for_output},
    input::{
        keyboard::{FilterResult, Keycode, ModifiersState, keysyms},
        pointer::{AxisFrame, ButtonEvent, CursorIcon, CursorImageStatus, MotionEvent},
    },
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{Clock, Logical, Monotonic, Point, SERIAL_COUNTER},
    wayland::shell::wlr_layer::Layer,
};

use crate::{
    handlers::Focus,
    layout::{self, Area, Edges, Hit},
    layouts::Command,
    link::Wanted,
    messages::{Role, Step},
    monitors::Monitor,
    screen::Screen,
    snap,
    state::State,
    windows::{Managed, Mode},
};

/// A window that follows the pointer.
#[derive(Clone)]
pub struct Drag {
    pub window: Window,
    /// The pointer and the window at the start.
    from: Point<f64, Logical>,
    start: Area,
    /// Without edges, the window moves.
    edges: Edges,
    /// Letting go of it ends the drag.
    pub button: MouseButton,
}

/// Keys that no app gets.
enum Own {
    Shortcut(Wanted),
    Close,
    /// The menu of the window in use.
    Menu,
    /// Another session, by its number.
    Terminal(i32),
    /// Another keyboard layout, and whether it is the one before.
    Layout(bool),
    Step(Step),
}

/// The part of a screen that is offered to a dragged window.
pub struct Hint {
    pub part: Command,
    pub area: Area,
    pub monitor: usize,
    pub color: SolidColorBuffer,
}

/// What is under the pointer.
#[derive(Clone)]
#[allow(clippy::large_enum_variant, reason = "there is only one at a time")]
pub enum Under {
    /// A surface of an app, with the place of its corner.
    Surface(WlSurface, Point<f64, Logical>, Option<Focus>),
    Header(Window),
    Edge(Window, Edges),
    Nothing,
}

impl State {
    pub fn input<B: InputBackend>(&mut self, event: InputEvent<B>) {
        use InputEvent as E;
        if let E::SwitchToggle { event } = &event {
            if event.switch() == Some(Switch::Lid) {
                self.close_lid(event.state() == SwitchState::On);
            }
            return;
        }
        // Screens that come and go are events too, and say nothing about people.
        let person = !matches!(event, E::DeviceAdded { .. } | E::DeviceRemoved { .. });
        if person && self.stay_awake() {
            // The key that brings back the light is not meant for an app.
            if let E::Keyboard { event } = &event {
                self.swallow::<B>(event);
                return;
            }
            // Nor is the finger: without its start the rest of it means nothing.
            if let E::PointerButton { .. } | E::PointerAxis { .. } | E::TouchDown { .. } = event {
                return;
            }
        }
        // Another place may be written in after this.
        if matches!(
            event,
            E::PointerButton { .. }
                | E::TouchDown { .. }
                | E::TabletToolTip { .. }
                | E::TabletToolButton { .. }
        ) {
            self.codes.wipe();
        }
        match event {
            InputEvent::Keyboard { event } => {
                let (code, time) = (event.key_code(), Event::time_msec(&event));
                self.key_at(code, event.state(), time);
            }
            InputEvent::PointerMotion { event } => {
                let at = layout::within(&self.areas(), self.pointer + event.delta());
                self.pointer_to(at, Event::time_msec(&event));
                self.pick();
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let area = self.whole(self.monitor_at(self.pointer));
                let at = event.position_transformed(area.size) + area.loc.to_f64();
                self.pointer_to(at, Event::time_msec(&event));
                self.pick();
            }
            InputEvent::PointerButton { event } => {
                let (button, code) = (event.button(), event.button_code());
                self.button_at(button, code, event.state(), Event::time_msec(&event));
            }
            InputEvent::PointerAxis { event } => self.wheel::<B>(&event),
            other => {
                if !self.touch(&other) {
                    self.gesture(other);
                }
            }
        }
        self.look_at_corner();
    }

    /// Remembers that a key is held, and tells nobody.
    fn swallow<B: InputBackend>(&mut self, event: &B::KeyboardKeyEvent) {
        if let Some(keyboard) = self.seat.get_keyboard() {
            let (serial, time) = (SERIAL_COUNTER.next_serial(), Event::time_msec(event));
            keyboard.input::<(), _>(
                self,
                event.key_code(),
                event.state(),
                serial,
                time,
                |_, _, _| FilterResult::Intercept(()),
            );
        }
    }

    pub fn key_at(&mut self, code: Keycode, state: KeyState, time: u32) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let serial = SERIAL_COUNTER.next_serial();
        let pressed = state == KeyState::Pressed;
        let mut typed = None;
        let own = keyboard.input(self, code, state, serial, time, |state, held, key| {
            let locked = state.locked.is_some();
            let chord = held.ctrl || held.alt || held.logo;
            typed = Some((key.modified_sym().raw(), chord));
            let plain = key.raw_latin_sym_or_raw_current_sym().map(|key| key.raw());
            state.tap(key.raw_code().raw(), plain, pressed && !locked, time);
            let key = key.modified_sym().raw();
            let wanted = || plain.and_then(|key| state.shortcut(key, held));
            let own = if locked {
                // Only the way to another session stays open, and what
                // changes nothing but the sound or the light.
                match key {
                    keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12 => {
                        Own::Terminal((key - keysyms::KEY_XF86Switch_VT_1) as i32 + 1)
                    }
                    _ => match wanted() {
                        Some(wanted) => Own::Shortcut(wanted),
                        None => return FilterResult::Forward,
                    },
                }
            } else if let Some(step) = state.step(plain, held, pressed) {
                Own::Step(step)
            } else if held.alt && key == keysyms::KEY_F4 {
                Own::Close
            } else if held.alt && plain == Some(keysyms::KEY_space) && state.has_shell() {
                Own::Menu
            } else if (keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12).contains(&key)
            {
                Own::Terminal((key - keysyms::KEY_XF86Switch_VT_1) as i32 + 1)
            } else if let Some(wanted) = wanted() {
                Own::Shortcut(wanted)
            } else if let Some(back) = plain.and_then(|key| state.devices.switches(key, held)) {
                Own::Layout(back)
            } else {
                return FilterResult::Forward;
            };
            FilterResult::Intercept(own)
        });
        self.codes_key(code.raw(), typed, own.is_some(), pressed);
        // Letting go of Alt ends the choice. The app must hear of it too.
        if self.switching && !pressed && !keyboard.modifier_state().alt {
            self.switching = false;
            self.tell_step(Step::Done);
        }
        if self
            .repeating
            .is_some_and(|(held, _)| pressed || held == code)
        {
            self.stop_repeating();
        }
        match own.filter(|_| pressed) {
            Some(Own::Step(step)) => {
                self.switching = !matches!(step, Step::Cancel | Step::Done | Step::Overview);
                self.tell_step(step);
            }
            Some(Own::Close) => {
                if let Some(Focus::Window(window)) = &self.focus
                    && let Some(index) = self.find(window)
                {
                    self.windows[index].close();
                }
            }
            Some(Own::Menu) => {
                if let Some(Focus::Window(window)) = &self.focus
                    && let Some(index) = self.find(window)
                {
                    self.tell_menu(index, false);
                }
            }
            Some(Own::Shortcut(wanted)) => {
                self.tell_pressed(wanted);
                if wanted.repeats {
                    self.repeat(code, wanted);
                }
            }
            Some(Own::Layout(back)) => {
                keyboard.with_xkb_state(self, |mut layouts| {
                    if back {
                        layouts.cycle_prev_layout();
                    } else {
                        layouts.cycle_next_layout();
                    }
                });
                self.tell_keyboard();
            }
            Some(Own::Terminal(number)) => {
                if let Screen::Hardware(hardware) = &mut self.screen {
                    hardware.switch_to(number);
                }
            }
            None => {}
        }
    }

    fn stop_repeating(&mut self) {
        if let Some((_, timer)) = self.repeating.take() {
            self.handle.remove(timer);
        }
    }

    /// Presses a shortcut again and again until its key is let go.
    fn repeat(&mut self, code: Keycode, wanted: Wanted) {
        const DELAY: Duration = Duration::from_millis(400);
        const BETWEEN: Duration = Duration::from_millis(60);
        /// Another session can take the keyboard before the key is let go.
        const MOST: u32 = 100;
        let mut times = 0;
        let timer = Timer::from_duration(DELAY);
        let added = self.handle.insert_source(timer, move |_, _, state| {
            times += 1;
            if times < MOST && state.tell_pressed(wanted) {
                return TimeoutAction::ToDuration(BETWEEN);
            }
            state.repeating = None;
            TimeoutAction::Drop
        });
        self.repeating = added.ok().map(|timer| (code, timer));
    }

    /// What a key means for going through the windows. While that goes on, it
    /// gets every key that is pressed. Without a shell there is nothing to see,
    /// so the keys stay with the app.
    fn step(&self, key: Option<u32>, held: &ModifiersState, pressed: bool) -> Option<Step> {
        if !pressed || !self.has_shell() {
            return None;
        }
        let tab = matches!(key?, keysyms::KEY_Tab | keysyms::KEY_ISO_Left_Tab);
        let next = if held.shift {
            Step::Previous
        } else {
            Step::Next
        };
        if self.switching {
            return Some(match key? {
                _ if tab => next,
                keysyms::KEY_grave => Step::Same,
                keysyms::KEY_Right => Step::Next,
                keysyms::KEY_Left => Step::Previous,
                keysyms::KEY_Up => Step::Up,
                keysyms::KEY_Down => Step::Down,
                keysyms::KEY_q | keysyms::KEY_Delete => Step::Close,
                keysyms::KEY_Escape => Step::Cancel,
                keysyms::KEY_Return | keysyms::KEY_space => Step::Done,
                _ => return None,
            });
        }
        match key? {
            _ if held.ctrl => None,
            _ if tab && held.alt && !held.logo => Some(next),
            _ if tab && held.logo && !held.alt => Some(Step::Overview),
            keysyms::KEY_grave if held.alt && !held.logo => Some(Step::Same),
            _ => None,
        }
    }

    /// Watches for the Super key with nothing in between.
    fn tap(&mut self, code: u32, symbol: Option<u32>, pressed: bool, time: u32) {
        const LONGEST: u32 = 700;
        let is_super = matches!(symbol, Some(keysyms::KEY_Super_L | keysyms::KEY_Super_R));
        let held = self.tapped.take();
        if pressed {
            self.tapped = (is_super && held.is_none()).then_some((code, time));
        } else if held
            .is_some_and(|(held, since)| held == code && time.wrapping_sub(since) < LONGEST)
        {
            self.tell_super();
        }
    }

    pub fn under(&self, at: Point<f64, Logical>) -> Under {
        let Some(monitor) = self.monitor_at(at) else {
            return Under::Nothing;
        };
        if let Some(locked) = &self.locked {
            let Monitor { output, area, .. } = &self.monitors[monitor];
            let shown = locked.surfaces.iter().find(|(own, _)| own == output);
            return shown.map_or(Under::Nothing, |(_, lock)| {
                let focus = Focus::Lock(lock.clone());
                Under::Surface(lock.wl_surface().clone(), area.loc.to_f64(), Some(focus))
            });
        }
        let corner = self.monitors[monitor].area.loc;
        let layers = layer_map_for_output(&self.monitors[monitor].output);
        let on_layer = |layer| {
            let at = at - corner.to_f64();
            let found = layers.layer_under(layer, at)?;
            let place = layers.layer_geometry(found)?.loc;
            let (surface, inner) =
                found.surface_under(at - place.to_f64(), WindowSurfaceType::ALL)?;
            let focus = found
                .can_receive_keyboard_focus()
                .then(|| Focus::Layer(found.clone()));
            Some(Under::Surface(
                surface,
                (inner + place + corner).to_f64(),
                focus,
            ))
        };
        let full = self.full_window(monitor).is_some();
        let upper = on_layer(Layer::Overlay);
        if let Some(under) = upper.or_else(|| if full { None } else { on_layer(Layer::Top) }) {
            return under;
        }
        for surface in self.loose.iter().rev() {
            let area = surface.geometry();
            if area.to_f64().contains(at)
                && let Some(own) = surface.wl_surface()
            {
                return Under::Surface(own, area.loc.to_f64(), None);
            }
        }
        for index in self.order(monitor) {
            let managed = &self.windows[index];
            if !managed.takes(at) {
                continue;
            }
            let place = managed.area.loc - managed.window.geometry().loc;
            if let Some((surface, inner)) = managed
                .window
                .surface_under(at - place.to_f64(), WindowSurfaceType::ALL)
            {
                let focus = Focus::Window(managed.window.clone());
                return Under::Surface(surface, (inner + place).to_f64(), Some(focus));
            }
            if !managed.header() {
                continue;
            }
            match layout::hit(managed.area, at, managed.mode != Mode::Normal) {
                Hit::Header => return Under::Header(managed.window.clone()),
                Hit::Edge(edges) => return Under::Edge(managed.window.clone(), edges),
                Hit::Contents | Hit::Nothing => {}
            }
        }
        on_layer(Layer::Bottom)
            .or_else(|| on_layer(Layer::Background))
            .unwrap_or(Under::Nothing)
    }

    pub fn pointer_to(&mut self, at: Point<f64, Logical>, time: u32) {
        self.pointer = at;
        if self.drag.is_some() {
            self.drag_to(at);
            return;
        }
        // A header keeps the pointer from the press to the release, also when a
        // quick move leaves it at once.
        let held = self.windows.iter().find(|managed| managed.frame.held());
        let under = match held {
            Some(managed) => Under::Header(managed.window.clone()),
            None => self.under(at),
        };
        self.hover(&under);
        let focus = match &under {
            Under::Surface(surface, place, _) => Some((surface.clone(), *place)),
            _ => None,
        };
        if focus.is_none() {
            let icon = match under {
                Under::Edge(_, edges) => edge_cursor(edges),
                _ => CursorIcon::Default,
            };
            self.set_cursor(CursorImageStatus::Named(icon));
        }
        if let Some(pointer) = self.seat.get_pointer() {
            let event = MotionEvent {
                location: at,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            };
            pointer.motion(self, focus, &event);
            pointer.frame(self);
        }
    }

    /// Tells the headers where the pointer is.
    fn hover(&mut self, under: &Under) {
        let at = self.pointer;
        for managed in &mut self.windows {
            if !managed.header() {
                continue;
            }
            let frame = layout::outer(managed.area).loc.to_f64();
            let over = matches!(under, Under::Header(window) if *window == managed.window);
            let at = over.then(|| pos2((at.x - frame.x) as f32, (at.y - frame.y) as f32));
            managed.frame.pointer_at(at);
        }
    }

    pub fn button_at(
        &mut self,
        button: Option<MouseButton>,
        code: u32,
        state: ButtonState,
        time: u32,
    ) {
        let pressed = state == ButtonState::Pressed;
        let left = button == Some(MouseButton::Left);
        if !pressed {
            // A header hears of the release wherever the pointer is by now.
            let mut windows = self.windows.iter_mut();
            let held = left && windows.any(|managed| managed.frame.release());
            let ends = |drag: &mut Drag| button == Some(drag.button);
            if let Some(drag) = self.drag.take_if(ends) {
                self.end_drag(drag);
                return;
            }
            if held {
                return;
            }
        }
        let under = self.under(self.pointer);
        if pressed {
            // Super was held for the click, not to open Start.
            self.tapped = None;
            match &under {
                Under::Surface(_, _, Some(Focus::Window(window)))
                | Under::Header(window)
                | Under::Edge(window, _) => {
                    // The taskbar takes clicks and leaves the keyboard where it is.
                    let index = self.find(window);
                    if let Some(index) = index {
                        self.ask_alive(index);
                    }
                    let role = index.map(|index| self.windows[index].role);
                    let ready = index.is_none_or(|index| self.in_front(index));
                    if matches!(role, Some(Role::App | Role::Panel))
                        && !(ready && self.is_active(window))
                    {
                        self.activate(Some(window.clone()));
                    }
                }
                Under::Surface(_, _, Some(focus)) => self.set_focus(Some(focus.clone())),
                Under::Surface(_, _, None) => {}
                Under::Nothing => self.set_focus(None),
            }
        }
        if pressed && self.drag_from_anywhere(&under, button) {
            return;
        }
        match &under {
            // While a menu is open or a button is down, the apps hear everything.
            _ if self.button_down() => {}
            Under::Header(window) if pressed => {
                self.press_header(window, button, time);
                return;
            }
            Under::Edge(window, edges) if left && pressed => {
                self.start_resize(window, *edges);
                return;
            }
            _ => {}
        }
        if let Some(pointer) = self.seat.get_pointer() {
            let event = ButtonEvent {
                button: code,
                state,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            };
            pointer.button(self, &event);
            pointer.frame(self);
        }
    }

    fn wheel<B: InputBackend>(&mut self, event: &B::PointerAxisEvent) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let mut frame = AxisFrame::new(Event::time_msec(event)).source(event.source());
        for axis in [Axis::Horizontal, Axis::Vertical] {
            let steps = event.amount_v120(axis);
            let amount = event
                .amount(axis)
                .or(steps.map(|steps| steps * 15.0 / 120.0));
            match amount {
                Some(amount) if amount != 0.0 => {
                    frame = frame.value(axis, amount);
                    if let Some(steps) = steps {
                        frame = frame.v120(axis, steps as i32);
                    }
                }
                // A finger that leaves the touchpad ends the movement.
                Some(_) if event.source() == AxisSource::Finger => frame = frame.stop(axis),
                _ => {}
            }
        }
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    /// Turns the wheel without a hand, for a picture of a whole page.
    pub fn scroll_down(&mut self, at: [i32; 2], clicks: u32) {
        // A drag or a held button is somebody's hand.
        if self.locked.is_some() || self.drag.is_some() || self.button_down() {
            return;
        }
        let time = Clock::<Monotonic>::new().now().as_millis();
        let at = Point::from((at[0], at[1])).to_f64();
        if clicks == 0 {
            self.pointer_to(at, time);
            self.dirty = true;
        }
        // Some apps ignore the first turn after a movement, so it is not moved
        // each time. Somebody else who moved it wants to stop this.
        let away = self.pointer - at;
        if away.x.hypot(away.y) > 3.0 {
            return;
        }
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        for _ in 0..clicks.min(20) {
            let frame = AxisFrame::new(time)
                .source(AxisSource::Wheel)
                .value(Axis::Vertical, 15.0)
                .v120(Axis::Vertical, 120);
            pointer.axis(self, frame);
            pointer.frame(self);
        }
    }

    /// Whether an app has the pointer for itself, as it does with a button held.
    pub fn button_down(&self) -> bool {
        self.seat
            .get_pointer()
            .is_some_and(|pointer| pointer.is_grabbed())
    }

    /// Takes the pointer away from the apps until the button is released.
    fn take_pointer(&mut self) {
        if let Some(pointer) = self.seat.get_pointer() {
            let serial = SERIAL_COUNTER.next_serial();
            pointer.unset_grab(self, serial, 0);
            let event = MotionEvent {
                location: self.pointer,
                serial,
                time: 0,
            };
            pointer.motion(self, None, &event);
            pointer.frame(self);
        }
    }

    pub fn start_move(&mut self, index: usize) {
        self.take_pointer();
        let managed = &mut self.windows[index];
        if managed.mode == Mode::Fullscreen {
            return;
        }
        let mut start = managed.area;
        if managed.mode == Mode::Maximized || managed.before.is_some() {
            // The window gets its old size back and stays under the pointer.
            let old = managed.before.unwrap_or(start);
            let part = (self.pointer.x - f64::from(start.loc.x)) / f64::from(start.size.w.max(1));
            start.size = old.size;
            start.loc.x = (self.pointer.x - part * f64::from(old.size.w)) as i32;
            managed.mode = Mode::Normal;
            managed.before = None;
            managed.part = None;
            managed.ask(start, Edges::default(), false);
        }
        let window = managed.window.clone();
        self.drag = Some(Drag {
            window,
            from: self.pointer,
            start,
            edges: Edges::default(),
            button: MouseButton::Left,
        });
        self.set_cursor(CursorImageStatus::Named(CursorIcon::Default));
    }

    pub fn start_resize(&mut self, window: &Window, edges: Edges) {
        let Some(index) = self.find(window) else {
            return;
        };
        if self.windows[index].mode != Mode::Normal || !edges.any() {
            return;
        }
        self.take_pointer();
        // It is a window of its own size from now on.
        self.windows[index].part = None;
        self.windows[index].before = None;
        let start = self.windows[index].area;
        self.drag = Some(Drag {
            window: window.clone(),
            from: self.pointer,
            start,
            edges,
            button: MouseButton::Left,
        });
        self.set_cursor(CursorImageStatus::Named(edge_cursor(edges)));
    }

    fn drag_to(&mut self, at: Point<f64, Logical>) {
        let Some(drag) = self.drag.clone() else {
            return;
        };
        let Some(index) = self.find(&drag.window) else {
            self.drag = None;
            return;
        };
        let by = (at - drag.from).to_i32_round();
        let monitor = self.monitor_at(at);
        let free = self.free(monitor);
        // Ctrl turns the help off for one move.
        let help = !self.held().ctrl;
        let color = self.windows[index].frame.accent(0.3);
        self.offer(monitor.filter(|_| help && !drag.edges.any()), at, color);
        let others: Vec<Area> = self
            .windows
            .iter()
            .filter(|other| {
                other.visible() && other.role == Role::App && other.window != drag.window
            })
            .map(Managed::outer)
            .collect();
        let stick = if help { self.moving.stick } else { 0 };
        let managed = &mut self.windows[index];
        if drag.edges.any() {
            let area = layout::resize(drag.start, drag.edges, by, managed.limits());
            managed.ask(area, drag.edges, true);
        } else {
            let mut area = Area::new(drag.start.loc + by, managed.area.size);
            let place = managed.outer_of(area);
            area.loc += snap::stick(place, free, &others, stick);
            managed.move_to(if managed.framed {
                layout::keep_in_reach(area, free)
            } else {
                area.loc
            });
        }
        self.dirty = true;
    }

    pub fn held(&self) -> ModifiersState {
        let keyboard = self.seat.get_keyboard();
        keyboard
            .map(|keyboard| keyboard.modifier_state())
            .unwrap_or_default()
    }

    /// Shows where the window goes when it is let go here.
    fn offer(&mut self, monitor: Option<usize>, at: Point<f64, Logical>, color: [f32; 4]) {
        let found = monitor.filter(|_| self.moving.snap).and_then(|monitor| {
            let part = snap::part(at, self.monitors[monitor].area)?;
            let area = snap::place(part, self.free(Some(monitor)))?;
            Some((monitor, part, area))
        });
        let shown = self
            .hint
            .as_ref()
            .map(|hint| (hint.monitor, hint.part, hint.area));
        if found != shown {
            self.hint = found.map(|(monitor, part, area)| Hint {
                part,
                area,
                monitor,
                color: SolidColorBuffer::new(area.size, color),
            });
        }
    }

    fn end_drag(&mut self, drag: Drag) {
        if let Some(hint) = self.hint.take()
            && let Some(index) = self.find(&drag.window)
        {
            // Restored, the window is where the drag began.
            self.windows[index].before = Some(drag.start);
            self.put_into(index, hint.part);
            self.tell_snapped(index, hint.part);
        }
        // The app hears that the resizing is over, with the size it has now.
        for managed in &mut self.windows {
            if let Some(goal) = managed.goal.filter(|goal| goal.edges.any()) {
                managed.ask(goal.area, goal.edges, false);
            } else if let Some(toplevel) = managed.window.toplevel() {
                use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
                toplevel.with_pending_state(|state| state.states.unset(State::Resizing));
                toplevel.send_pending_configure();
            }
        }
        self.pointer_to(self.pointer, 0);
    }

    pub fn set_cursor(&mut self, cursor: CursorImageStatus) {
        if self.cursor != cursor {
            self.cursor = cursor;
            crate::screen::show_cursor(self);
        }
    }
}

fn edge_cursor(edges: Edges) -> CursorIcon {
    match (edges.left, edges.right, edges.top, edges.bottom) {
        (true, _, true, _) => CursorIcon::NwResize,
        (_, true, true, _) => CursorIcon::NeResize,
        (true, _, _, true) => CursorIcon::SwResize,
        (_, true, _, true) => CursorIcon::SeResize,
        (true, ..) => CursorIcon::WResize,
        (_, true, ..) => CursorIcon::EResize,
        (_, _, true, _) => CursorIcon::NResize,
        (_, _, _, true) => CursorIcon::SResize,
        _ => CursorIcon::Default,
    }
}
