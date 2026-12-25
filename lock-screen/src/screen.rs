//! Holds the lock, one page per screen, and listens to the keyboard.
use std::time::{Duration, Instant, SystemTime};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop, LoopHandle,
            channel::{Event as Told, Sender, channel},
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
        client::{
            Connection, QueueHandle,
            globals::registry_queue_init,
            protocol::{
                wl_keyboard::WlKeyboard,
                wl_output::{Transform, WlOutput},
                wl_seat::WlSeat,
                wl_shm::Format,
                wl_surface::WlSurface,
            },
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keymap, Keysym, Modifiers, RawModifiers},
    },
    session_lock::{
        SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface,
        SessionLockSurfaceConfigure,
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use zeroize::Zeroize as _;

use crate::{
    asking::{Heard, Kind, Try},
    brush::Brush,
    face::{Face, Mood},
    secret::Secret,
};

type Problem = Box<dyn std::error::Error>;

/// Text that was typed and forgotten goes away.
const FORGOTTEN: Duration = Duration::from_secs(30);
/// Between two tries when nobody was asked anything.
const PAUSE: Duration = Duration::from_secs(3);
const NOT_RIGHT: &str = "That was not right. Try again.";
const NOT_CHECKED: &str = "The password can’t be checked right now.";

/// One screen of the computer.
struct Page {
    output: WlOutput,
    surface: SessionLockSurface,
    brush: Brush,
    /// Not known until the window manager says it.
    size: Option<(u32, u32)>,
    scale: i32,
    dirty: bool,
}

struct Lock {
    connection: Connection,
    queue: QueueHandle<Self>,
    handle: LoopHandle<'static, Self>,
    registry: RegistryState,
    compositor: CompositorState,
    outputs: OutputState,
    seats: SeatState,
    shm: Shm,
    pool: SlotPool,
    lock: SessionLock,
    pages: Vec<Page>,
    keyboard: Option<WlKeyboard>,
    layouts: Vec<String>,
    control: bool,

    face: Face,
    secret: Secret,
    typed: Instant,
    current: Option<Try>,
    number: u64,
    /// PAM waits for an answer.
    asked: Option<Kind>,
    /// Something was answered during this try.
    answered: bool,
    told: Sender<(u64, Heard)>,
    end: Option<Result<(), &'static str>>,
}

/// Locks, and returns once the person is back.
pub fn run() -> Result<(), Problem> {
    let connection = Connection::connect_to_env()?;
    let (globals, events) = registry_queue_init(&connection)?;
    let queue: QueueHandle<Lock> = events.handle();
    let mut event_loop: EventLoop<Lock> = EventLoop::try_new()?;
    let handle = event_loop.handle();
    let shm = Shm::bind(&globals, &queue)?;
    let (told, hear) = channel();
    let lock = SessionLockState::new(&globals, &queue).lock(&queue)?;
    let name = crate::person::person().map(|person| person.name);
    let mut state = Lock {
        connection: connection.clone(),
        handle: handle.clone(),
        registry: RegistryState::new(&globals),
        compositor: CompositorState::bind(&globals, &queue)?,
        outputs: OutputState::new(&globals, &queue),
        seats: SeatState::new(&globals, &queue),
        pool: SlotPool::new(4096, &shm)?,
        shm,
        lock,
        queue,
        pages: Vec::new(),
        keyboard: None,
        layouts: Vec::new(),
        control: false,
        face: Face {
            name: name.unwrap_or_default(),
            ask: "Password".into(),
            ..Face::default()
        },
        secret: Secret::new(),
        typed: Instant::now(),
        current: None,
        number: 0,
        asked: None,
        answered: false,
        told,
        end: None,
    };
    WaylandSource::new(connection, events).insert(handle.clone())?;
    handle.insert_source(hear, |told, (), state| {
        if let Told::Msg((number, heard)) = told {
            state.heard(number, heard);
        }
    })?;
    handle.insert_source(Timer::immediate(), |_, _, state| {
        TimeoutAction::ToDuration(state.tick())
    })?;
    state.start();
    loop {
        event_loop.dispatch(None, &mut state)?;
        if let Some(end) = state.end {
            return end.map_err(Into::into);
        }
        state.paint()?;
    }
}

impl Lock {
    /// Shows the time, and returns how long it stays right.
    fn tick(&mut self) -> Duration {
        let (time, date) = crate::person::now();
        self.change(|face| (face.time, face.date) = (time, date));
        if self.typed.elapsed() > FORGOTTEN && self.face.mood != Mood::Checking {
            self.secret.clear();
            self.count();
        }
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let into = since.map_or(0, |since| since.as_millis() as u64 % 60_000);
        Duration::from_millis(60_010 - into)
    }

    fn change(&mut self, change: impl FnOnce(&mut Face)) {
        let before = self.face.clone();
        change(&mut self.face);
        if self.face != before {
            for page in &mut self.pages {
                page.dirty = true;
            }
        }
    }

    fn count(&mut self) {
        let letters = self.secret.letters();
        let open = (self.asked == Some(Kind::Shown))
            .then(|| String::from_utf8_lossy(self.secret.bytes()).into_owned());
        self.change(|face| (face.letters, face.open) = (letters, open));
    }

    fn start(&mut self) {
        self.number += 1;
        self.asked = None;
        self.answered = false;
        self.current = match Try::start(self.told.clone(), self.number) {
            Ok(current) => Some(current),
            Err(error) => {
                eprintln!("The password cannot be checked: {error}");
                self.failed(NOT_CHECKED.into());
                self.start_later();
                None
            }
        };
    }

    fn start_later(&mut self) {
        self.current = None;
        let added = self
            .handle
            .insert_source(Timer::from_duration(PAUSE), |_, _, state| {
                state.start();
                TimeoutAction::Drop
            });
        if added.is_err() {
            // The window manager starts this program again.
            self.end = Some(Err("there is no timer for the next try"));
        }
    }

    fn failed(&mut self, text: String) {
        self.secret.clear();
        self.change(|face| face.mood = Mood::Wrong(text));
        self.count();
    }

    fn heard(&mut self, number: u64, heard: Heard) {
        if number != self.number {
            return;
        }
        match heard {
            Heard::Said(kind, text) if kind.asks() => {
                self.asked = Some(kind);
                let ask = if text.is_empty() || text.to_lowercase().contains("password") {
                    "Password".to_owned()
                } else {
                    text.trim_end_matches(':').to_owned()
                };
                self.change(|face| {
                    face.ask = ask;
                    if face.mood == Mood::Checking {
                        // It wants to know one more thing.
                        face.mood = Mood::Ready;
                    }
                });
                self.count();
            }
            Heard::Said(Kind::Wrong, text) => self.change(|face| face.mood = Mood::Wrong(text)),
            Heard::Said(_, text) => self.change(|face| face.note = text),
            Heard::Ended(true) => self.open(),
            Heard::Ended(false) => {
                let said = match &self.face.mood {
                    Mood::Wrong(text) => Some(text.clone()),
                    _ => None,
                };
                let own = if self.answered {
                    NOT_RIGHT
                } else {
                    NOT_CHECKED
                };
                self.failed(said.unwrap_or_else(|| own.into()));
                self.change(|face| face.note.clear());
                if self.answered {
                    self.start();
                } else {
                    self.start_later();
                }
            }
        }
    }

    fn open(&mut self) {
        self.secret.clear();
        self.lock.unlock();
        // The program may only end after the window manager has heard it.
        self.end = Some(match self.connection.roundtrip() {
            Ok(_) => Ok(()),
            Err(_) => Err("the window manager did not answer"),
        });
    }

    fn submit(&mut self) {
        let Some(kind) = self.asked else {
            return;
        };
        let password = self.face.ask == "Password";
        if password && kind == Kind::Hidden && self.secret.letters() == 0 {
            return;
        }
        let sent = self
            .current
            .as_mut()
            .map(|current| current.answer(&self.secret));
        self.asked = None;
        self.answered = true;
        if !matches!(sent, Some(Ok(()))) {
            // The end of this try is on its way, and starts the next one.
            eprintln!("The answer did not reach the check");
        }
        self.change(|face| face.mood = Mood::Checking);
    }

    fn key(&mut self, event: KeyEvent) {
        self.typed = Instant::now();
        let mut text = event.utf8.unwrap_or_default();
        if self.face.mood != Mood::Checking {
            self.press(event.keysym, &text);
        }
        text.zeroize();
    }

    fn press(&mut self, key: Keysym, text: &str) {
        match key {
            Keysym::Return | Keysym::KP_Enter => return self.submit(),
            Keysym::Escape => self.secret.clear(),
            Keysym::BackSpace if self.control => self.secret.clear(),
            Keysym::BackSpace => self.secret.pop(),
            Keysym::u | Keysym::U if self.control => self.secret.clear(),
            _ if self.control || text.is_empty() || text.chars().any(char::is_control) => return,
            _ => {
                self.secret.push(text);
            }
        }
        self.change(|face| face.mood = Mood::Ready);
        self.count();
    }

    fn add_page(&mut self, output: WlOutput) {
        if self.pages.iter().any(|page| page.output == output) {
            return;
        }
        let surface = self.compositor.create_surface(&self.queue);
        let surface = self.lock.create_lock_surface(surface, &output, &self.queue);
        let scale = self
            .outputs
            .info(&output)
            .map_or(1, |info| info.scale_factor);
        self.pages.push(Page {
            output,
            surface,
            brush: Brush::new(),
            size: None,
            scale: scale.max(1),
            dirty: true,
        });
    }

    fn paint(&mut self) -> Result<(), Problem> {
        for page in self.pages.iter_mut().filter(|page| page.dirty) {
            let Some((width, height)) = page.size else {
                continue;
            };
            page.dirty = false;
            let [width, height] = [width, height].map(|side| side as i32 * page.scale);
            let (buffer, out) =
                self.pool
                    .create_buffer(width, height, width * 4, Format::Xrgb8888)?;
            let size = [width as usize, height as usize];
            let out = &mut out[..size[0] * size[1] * 4];
            page.brush.draw(&self.face, size, page.scale as f32, out);
            let surface = page.surface.wl_surface();
            surface.set_buffer_scale(page.scale);
            buffer.attach_to(surface)?;
            surface.damage_buffer(0, 0, width, height);
            surface.commit();
        }
        Ok(())
    }

    fn page(&mut self, surface: &WlSurface) -> Option<&mut Page> {
        let mut pages = self.pages.iter_mut();
        pages.find(|page| page.surface.wl_surface() == surface)
    }
}

impl SessionLockHandler for Lock {
    fn locked(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {}

    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        self.end = Some(Err("another program has locked the screen"));
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: SessionLockSurface,
        configure: SessionLockSurfaceConfigure,
        _: u32,
    ) {
        if let Some(page) = self.page(surface.wl_surface()) {
            let (width, height) = configure.new_size;
            page.size = (width > 0 && height > 0).then_some((width, height));
            page.dirty = true;
        }
    }
}

impl OutputHandler for Lock {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        self.add_page(output);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        self.pages.retain(|page| page.output != output);
    }
}

impl CompositorHandler for Lock {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &WlSurface,
        scale: i32,
    ) {
        if let Some(page) = self.page(surface)
            && page.scale != scale.max(1)
        {
            page.scale = scale.max(1);
            page.dirty = true;
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {}

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl SeatHandler for Lock {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        queue: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            let again = Box::new(|state: &mut Self, _: &WlKeyboard, event| state.key(event));
            let handle = self.handle.clone();
            let keyboard = self
                .seats
                .get_keyboard_with_repeat(queue, &seat, None, handle, again);
            match keyboard {
                Ok(keyboard) => self.keyboard = Some(keyboard),
                Err(error) => eprintln!("The keyboard cannot be used: {error}"),
            }
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard
            && let Some(keyboard) = self.keyboard.take()
        {
            keyboard.release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl KeyboardHandler for Lock {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
    ) {
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(event);
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(event);
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        layout: u32,
    ) {
        self.control = modifiers.ctrl;
        let several = self.layouts.len() > 1;
        let layout = self.layouts.get(layout as usize).filter(|_| several);
        let layout = layout.cloned().unwrap_or_default();
        self.change(|face| (face.caps, face.layout) = (modifiers.caps_lock, layout));
    }

    fn update_keymap(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        keymap: Keymap<'_>,
    ) {
        self.layouts = layouts(&keymap.as_string());
    }
}

/// The languages of a keyboard, from a line such as
/// `xkb_symbols "pc+se+us(intl):2+inet(evdev)" {`.
fn layouts(keymap: &str) -> Vec<String> {
    let mut lines = keymap.lines();
    let line = lines.find_map(|line| line.trim().strip_prefix("xkb_symbols \""));
    let names = line.and_then(|line| line.split('"').next());
    let mut found: Vec<(u32, String)> = Vec::new();
    for (index, part) in names.unwrap_or_default().split('+').enumerate() {
        let (name, group) = part.split_once(':').unwrap_or((part, "1"));
        let Ok(group) = group.parse() else { continue };
        let name = name.split('(').next().unwrap_or_default().to_uppercase();
        // The first part names the keys that all languages share.
        if index > 0 && !found.iter().any(|(own, _)| *own == group) {
            found.push((group, name));
        }
    }
    found.sort();
    found.into_iter().map(|(_, name)| name).collect()
}

impl ShmHandler for Lock {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Lock {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_compositor!(Lock);
smithay_client_toolkit::delegate_keyboard!(Lock);
smithay_client_toolkit::delegate_output!(Lock);
smithay_client_toolkit::delegate_registry!(Lock);
smithay_client_toolkit::delegate_seat!(Lock);
smithay_client_toolkit::delegate_session_lock!(Lock);
smithay_client_toolkit::delegate_shm!(Lock);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_languages_of_the_keyboard_are_found() {
        let keymap = |names: &str| {
            format!("xkb_keymap {{\nxkb_types \"complete\" {{}};\nxkb_symbols \"{names}\" {{\n}}")
        };
        let of = |names| layouts(&keymap(names));
        assert_eq!(of("pc+se+inet(evdev)"), ["SE"]);
        assert_eq!(
            of("pc+se+us(intl):2+group(alt_shift_toggle)+inet(evdev)"),
            ["SE", "US"]
        );
        assert_eq!(of("pc+us:1+ru:2+level3(ralt_switch):1"), ["US", "RU"]);
        assert!(layouts("nothing").is_empty());
    }
}
