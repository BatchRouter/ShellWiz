//! Everything that is open, and what happens to it.

use std::{collections::HashMap, ffi::OsString, sync::Arc, time::Instant};

use smithay::{
    desktop::{PopupManager, Window, layer_map_for_output, utils::output_update},
    input::{
        Seat, SeatState,
        keyboard::{Keycode, XkbConfig},
        pointer::CursorImageStatus,
    },
    reexports::{
        calloop::{LoopHandle, RegistrationToken},
        wayland_server::{DisplayHandle, Resource, protocol::wl_surface::WlSurface},
    },
    utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Size},
    wayland::{
        compositor::CompositorState,
        output::OutputManagerState,
        seat::WaylandFocus,
        selection::{data_device::DataDeviceState, primary_selection::PrimarySelectionState},
        shell::{
            wlr_layer::WlrLayerShellState,
            xdg::{XdgShellState, decoration::XdgDecorationState},
        },
        shm::ShmState,
        xwayland_shell::XWaylandShellState,
    },
    xwayland::{X11Surface, X11Wm},
};

use crate::{
    capture,
    closing::Closing,
    devices::Devices,
    displays::Displays,
    frame::Command,
    gestures::Swipe,
    habits::Chosen,
    handlers::Focus,
    input::Drag,
    input::Hint,
    keeper::Keeper,
    layout::{self, Area, Edges},
    layouts::Command as Part,
    link::Link,
    list::List,
    login::Login,
    messages::Role,
    monitors::Monitor,
    motion::Motion,
    pointers::Pointers,
    protocols::{Locked, Protocols},
    screen::Screen,
    snap::{self, Moving},
    windows::{Dress, Managed, Mode},
};

pub struct State {
    pub display: DisplayHandle,
    pub handle: LoopHandle<'static, State>,
    pub running: bool,
    /// Alt is held to choose another window.
    pub switching: bool,
    /// The key of a shortcut that repeats while it is held.
    pub repeating: Option<(Keycode, RegistrationToken)>,
    /// When the person asked to sign out.
    pub leaving: Option<std::time::Instant>,
    pub desktop: crate::session::Shell,
    /// Apps that were asked for a sign of life.
    pub unanswered: Vec<smithay::wayland::shell::xdg::ShellClient>,
    /// The name apps connect to.
    pub socket: OsString,
    pub start: Instant,
    pub screen: Screen,
    pub monitors: Vec<Monitor>,

    pub compositor: CompositorState,
    pub shell: XdgShellState,
    pub layers: WlrLayerShellState,
    pub shm: ShmState,
    pub seats: SeatState<State>,
    pub data_device: DataDeviceState,
    pub primary: PrimarySelectionState,
    pub xwayland_shell: XWaylandShellState,
    pub popups: PopupManager,
    pub seat: Seat<State>,
    /// These only have to stay alive.
    _others: (OutputManagerState, XdgDecorationState),
    pub protocols: Protocols,
    pub locked: Option<Locked>,
    pub keeper: Keeper,
    pub login: Login,
    pub displays: Displays,
    pub devices: Devices,

    /// From the lowest to the one on top.
    pub windows: Vec<Managed>,
    /// Windows that are on their way out because their app has closed them.
    pub closing: Vec<Closing>,
    /// Menus and tooltips of old X11 apps, which place themselves.
    pub loose: Vec<X11Surface>,
    pub xwm: Option<X11Wm>,
    pub list: List,
    pub next_id: u64,
    /// Pictures of the screen that programs wait for.
    pub pictures: Vec<capture::Pending>,
    pub next_file: u64,
    pub link: Link,
    /// The Super key that is held down with nothing else, and since when.
    pub tapped: Option<(u32, u32)>,
    /// The workspace on the screens, counted from 0.
    pub workspace: usize,
    pub workspaces: usize,
    /// What the shell said about its own windows, by program and title.
    dresses: HashMap<(u32, String), Dress>,
    pub moving: Moving,
    pub chosen: Chosen,

    /// Where the dragged window goes when it is let go.
    pub hint: Option<Hint>,
    /// The windows that made room for the desktop.
    put_aside: Vec<u64>,
    pub focus: Option<Focus>,
    pub drag: Option<Drag>,
    pub pointer: Point<f64, Logical>,
    /// Fingers that go to another workspace.
    pub swipe: Option<Swipe>,
    pub cursor: CursorImageStatus,
    pub pointers: Pointers,
    /// The scale of screens that have no other one set.
    pub scale: f64,
    /// Something changed, and it may be on any screen.
    pub dirty: bool,
}

impl State {
    pub fn new(
        display: DisplayHandle,
        handle: LoopHandle<'static, State>,
        mut screen: Screen,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let keeper = Keeper::default();
        let mut seats = SeatState::new();
        let mut seat = seats.new_wl_seat(&display, "seat0");
        seat.add_keyboard(XkbConfig::default(), 400, 30)?;
        seat.add_pointer();
        capture::offer(&display);
        let others = (
            OutputManagerState::new_with_xdg_output::<Self>(&display),
            XdgDecorationState::new::<Self>(&display),
        );
        Ok(Self {
            compositor: CompositorState::new::<Self>(&display),
            shell: XdgShellState::new::<Self>(&display),
            layers: WlrLayerShellState::new::<Self>(&display),
            shm: ShmState::new::<Self>(&display, Vec::new()),
            data_device: DataDeviceState::new::<Self>(&display),
            primary: PrimarySelectionState::new::<Self>(&display),
            xwayland_shell: XWaylandShellState::new::<Self>(&display),
            list: List::new(&display),
            seats,
            seat,
            _others: others,
            protocols: Protocols::new(&display, &handle, &mut screen, keeper.program.clone()),
            locked: None,
            keeper,
            login: Login::default(),
            displays: Displays::default(),
            devices: Devices::default(),
            display,
            handle,
            running: true,
            switching: false,
            repeating: None,
            leaving: None,
            desktop: Default::default(),
            unanswered: Vec::new(),
            socket: OsString::new(),
            start: Instant::now(),
            screen,
            monitors: Vec::new(),
            popups: PopupManager::default(),
            windows: Vec::new(),
            closing: Vec::new(),
            swipe: None,
            loose: Vec::new(),
            xwm: None,
            next_id: 0,
            pictures: Vec::new(),
            next_file: 0,
            link: Link::default(),
            tapped: None,
            workspace: 0,
            workspaces: 1,
            dresses: HashMap::new(),
            moving: Moving::default(),
            chosen: Chosen::default(),

            hint: None,
            put_aside: Vec::new(),
            focus: None,
            drag: None,
            pointer: Point::default(),
            cursor: CursorImageStatus::default_named(),
            pointers: Pointers::new(),
            scale: 1.0,
            dirty: true,
        })
    }

    pub fn find(&self, window: &Window) -> Option<usize> {
        self.windows
            .iter()
            .position(|managed| managed.window == *window)
    }

    pub fn find_surface(&self, surface: &WlSurface) -> Option<usize> {
        use smithay::wayland::seat::WaylandFocus;
        self.windows.iter().position(|managed| {
            managed
                .window
                .wl_surface()
                .is_some_and(|own| *own == *surface)
        })
    }

    pub fn find_x11(&self, surface: &X11Surface) -> Option<usize> {
        self.windows
            .iter()
            .position(|managed| managed.window.x11_surface() == Some(surface))
    }

    pub fn is_active(&self, window: &Window) -> bool {
        matches!(&self.focus, Some(Focus::Window(active)) if active == window)
    }

    pub fn add(&mut self, window: Window, framed: bool) {
        self.next_id += 1;
        let mut managed = Managed::new(window, framed, self.next_id);
        managed.pid = self.pid_of(&managed.window);
        managed.workspace = Some(self.workspace);
        self.windows.push(managed);
    }

    /// Gives a new window its place once its size is known.
    pub fn place(&mut self, index: usize, size: Size<i32, Logical>) {
        self.put_on(index);
        if self.windows[index].role != Role::App {
            self.show_part(index, size);
            return;
        }
        let free = self.free(self.monitor_at(self.pointer));
        let large = self.windows[index].mode != Mode::Normal;
        // A large one opens large and has no other size to return to yet.
        let size = if large {
            (free.size.w * 2 / 3, free.size.h * 2 / 3).into()
        } else {
            size
        };
        let area = Area::new(self.opens_at(free, size), size);
        let managed = &mut self.windows[index];
        managed.placed = true;
        if !large {
            managed.area = area;
            if let Some(surface) = managed.window.x11_surface() {
                let _ = surface.configure(managed.area);
            }
        } else {
            managed.before = Some(area);
            self.show_as(index, self.windows[index].mode);
            let size = size_of(&self.windows[index]);
            self.windows[index].drawn(size);
        }
        let managed = &mut self.windows[index];
        managed.motion = Some(Motion::open(Instant::now(), managed.outer()));
        let window = managed.window.clone();
        self.activate(Some(window));
        self.dirty = true;
    }

    /// Shows a bar, a panel or the desktop. The shell says where it goes.
    fn show_part(&mut self, index: usize, size: Size<i32, Logical>) {
        let managed = &mut self.windows[index];
        managed.placed = true;
        managed.drawn(size);
        if managed.role == Role::Panel {
            let window = managed.window.clone();
            self.activate(Some(window));
        }
        self.refit();
    }

    /// Brings a window to the front and gives it the keyboard.
    pub fn activate(&mut self, window: Option<Window>) {
        if let Some(index) = window.as_ref().and_then(|window| self.find(window)) {
            let mut managed = self.windows.remove(index);
            if managed.minimized {
                managed.minimized = false;
                managed.motion = Some(Motion::out_of(Instant::now(), self.button_of(&managed)));
            }
            let elsewhere = managed.workspace.filter(|_| managed.away);
            managed.away = false;
            if let (Some(surface), Some(xwm)) = (managed.window.x11_surface(), &mut self.xwm) {
                let _ = xwm.raise_window(surface);
            }
            self.windows.push(managed);
            if let Some(number) = elsewhere {
                self.show_workspace(number);
            }
        }

        self.set_focus(window.map(Focus::Window));
    }

    pub fn set_focus(&mut self, focus: Option<Focus>) {
        if self.locked.is_some() {
            // It is remembered for later. The lock screen keeps the keyboard.
            self.focus = focus;
            return;
        }
        for managed in &self.windows {
            let active = matches!(&focus, Some(Focus::Window(window)) if *window == managed.window);
            if managed.window.set_activated(active)
                && let Some(toplevel) = managed.window.toplevel()
            {
                toplevel.send_pending_configure();
            }
        }
        self.focus = focus.clone();
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, focus, SERIAL_COUNTER.next_serial());
        }
        self.dirty = true;
    }

    /// The keyboard goes to the uppermost window that can be seen.
    pub fn focus_next(&mut self) {
        let next = self
            .windows
            .iter()
            .rev()
            .find(|managed| managed.visible() && managed.role == Role::App);
        let next = next.map(|managed| managed.window.clone());
        self.activate(next);
    }

    pub fn show_as(&mut self, index: usize, mode: Mode) {
        let monitor = if self.windows[index].placed {
            self.monitor_of(self.windows[index].area)
        } else {
            self.monitor_at(self.pointer)
        };
        let (free, whole) = (self.free(monitor), self.whole(monitor));
        let managed = &mut self.windows[index];
        if managed.mode == Mode::Normal && managed.placed && mode != Mode::Normal {
            managed.before = Some(managed.area);
        }
        managed.mode = mode;
        let waiting = managed.window.toplevel();
        if waiting.is_some_and(|toplevel| !toplevel.is_initial_configure_sent()) && !managed.started
        {
            // The app has not said that it is ready for an answer.
            return;
        }
        let area = match mode {
            Mode::Maximized => managed.fill(free),
            Mode::Fullscreen => managed.fill(whole),
            Mode::Normal => match managed.before.take() {
                Some(area) => area,
                None => return,
            },
        };
        managed.ask(area, Edges::default(), false);
        self.dirty = true;
    }

    /// Fits large windows to a screen or a taskbar with another size.
    pub fn refit(&mut self) {
        for index in 0..self.windows.len() {
            match self.windows[index].mode {
                Mode::Normal => {
                    let area = self.windows[index].area;
                    let free = self.free(self.monitor_of(area));
                    let part = self.windows[index].part;
                    if let Some(part) = part.and_then(|part| snap::place(part, free)) {
                        let managed = &mut self.windows[index];
                        let room = managed.fill(part);
                        if room != area {
                            managed.ask(room, Edges::default(), false);
                        }
                        continue;
                    }
                    let at = layout::keep_in_reach(area, free);
                    if self.windows[index].header() && at != area.loc {
                        self.windows[index].move_to(at);
                    }
                }
                mode => self.show_as(index, mode),
            }
        }
        self.dirty = true;
    }

    /// Puts a window into a part of the screen it is on.
    pub fn put_into(&mut self, index: usize, part: Part) {
        let free = self.free(self.monitor_of(self.windows[index].area));
        match part {
            Part::Maximize => self.show_as(index, Mode::Maximized),
            Part::Restore => self.restore(index),
            part => {
                if let Some(area) = snap::place(part, free) {
                    self.snap(index, area);
                    self.windows[index].part = Some(part);
                }
            }
        }
    }

    /// Puts a window with its header into this area.
    pub fn snap(&mut self, index: usize, area: Area) {
        let managed = &mut self.windows[index];
        if managed.mode != Mode::Normal {
            managed.mode = Mode::Normal;
        } else if managed.before.is_none() {
            managed.before = Some(managed.area);
        }
        managed.part = None;
        let room = managed.fill(area);
        managed.ask(room, Edges::default(), false);
        self.put_together(index);
        self.dirty = true;
    }

    /// Gives a snapped or maximized window its old place back.
    pub fn restore(&mut self, index: usize) {
        let managed = &mut self.windows[index];
        managed.mode = Mode::Normal;
        managed.part = None;
        if let Some(area) = managed.before.take() {
            managed.ask(area, Edges::default(), false);
        }
        self.dirty = true;
    }

    pub fn show_workspace(&mut self, number: usize) {
        self.swipe = None;
        let old = self.workspace;
        self.workspace = number.min(self.workspaces - 1);
        let now = Instant::now();
        for index in 0..self.windows.len() {
            let wide = self.whole(self.monitor_of(self.windows[index].area)).size.w;
            let managed = &mut self.windows[index];
            managed.workspace = managed.workspace.map(|own| own.min(self.workspaces - 1));
            let was = std::mem::replace(
                &mut managed.away,
                managed.workspace.is_some_and(|own| own != self.workspace),
            );
            let news = managed.away != was || managed.held();
            let Some(own) = managed.workspace.filter(|_| news && managed.in_use()) else {
                continue;
            };
            // The workspaces lie beside each other, the first one on the left.
            let other = if managed.away { self.workspace } else { old };
            let side = if own < other { -wide } else { wide };
            let (real, (shown, moves)) = (managed.real(), managed.shown(now));
            let at = (moves && managed.slides(now)).then_some(shown);
            managed.motion = Some(if managed.away {
                Motion::to_side(now, real, shown, side)
            } else {
                Motion::from_side(now, real, at, side)
            });
        }
        let gone = |managed: &Managed| self.is_active(&managed.window) && !managed.visible();
        if self.windows.iter().any(gone) || !matches!(self.focus, Some(Focus::Window(_))) {
            self.focus_next();
        }
        self.dirty = true;
    }

    /// Minimizes all windows, or brings back those that were minimized by it.
    pub fn show_desktop(&mut self, on: bool) {
        if on {
            for index in 0..self.windows.len() {
                if self.windows[index].role == Role::App && self.windows[index].visible() {
                    self.put_away(index);
                    self.put_aside.push(self.windows[index].id);
                }
            }
        } else {
            for id in std::mem::take(&mut self.put_aside) {
                if let Some(index) = self.windows.iter().position(|managed| managed.id == id) {
                    let button = self.button_of(&self.windows[index]);
                    self.windows[index].minimized = false;
                    self.windows[index].motion = Some(Motion::out_of(Instant::now(), button));
                }
            }
        }
        self.focus_next();
    }

    /// Notes how the shell wants to show its window with this title.
    pub fn dress(&mut self, pid: u32, title: String, dress: Dress) {
        self.dresses.insert((pid, title), dress);
        for index in 0..self.windows.len() {
            if self.windows[index].pid == pid {
                self.put_on(index);
            }
        }
        self.refit();
    }

    /// The window of the shell with this title.
    pub fn part_of(&self, pid: u32, title: &str) -> Option<usize> {
        self.windows
            .iter()
            .position(|managed| managed.pid == pid && managed.names().0 == title)
    }

    /// Gives a window of the shell its role and place.
    pub fn put_on(&mut self, index: usize) {
        let managed = &mut self.windows[index];
        let Some(dress) = self.dresses.get(&(managed.pid, managed.names().0)).copied() else {
            return;
        };
        managed.role = dress.role;
        managed.reserve = dress.reserve;
        if dress.role != Role::App {
            managed.workspace = None;
            managed.away = false;
        }
        if let Some(area) = dress.area {
            managed.ask(area, Edges::default(), false);
            managed.area.loc = area.loc;
        }
    }

    /// The windows on this screen, the uppermost first. Bars are above apps,
    /// except above one that fills the whole screen.
    pub fn order(&self, monitor: usize) -> Vec<usize> {
        let mut all = self.drawn_order(monitor, Instant::now());
        all.retain(|index| self.windows[*index].visible());
        all
    }

    /// The same, with those that are on their way out.
    pub fn drawn_order(&self, monitor: usize, now: Instant) -> Vec<usize> {
        let full = self.full_window(monitor);
        let rank = |index: usize| {
            let managed = &self.windows[index];
            match managed.role {
                Role::Glance => 6,
                Role::Panel => 5,
                // Its menus are open, so they go over a window on the whole screen.
                Role::Bar if self.is_active(&managed.window) => 5,
                _ if Some(index) == full => 4,
                Role::Bar => 3,
                Role::App if managed.on_top => 2,
                Role::App => 1,
                Role::Desktop => 0,
            }
        };
        let here = self.monitors[monitor].area;
        let mut all: Vec<usize> = (0..self.windows.len())
            .rev()
            .filter(|index| {
                let managed = &self.windows[*index];
                let moving = managed.shown(now).0.area.to_i32_up::<i32>();
                // On its way to another workspace it must not cross a second screen.
                if managed.slides(now) && self.monitor_of(managed.area) != Some(monitor) {
                    return false;
                }
                managed.drawable(now) && (managed.outer().overlaps(here) || moving.overlaps(here))
            })
            .collect();
        all.sort_by_key(|index| std::cmp::Reverse(rank(*index)));
        all
    }

    fn pid_of(&self, window: &Window) -> u32 {
        if let Some(surface) = window.x11_surface() {
            return surface
                .get_client_pid()
                .or(surface.pid().ok_or(()))
                .unwrap_or(0);
        }
        let client = window
            .toplevel()
            .and_then(|toplevel| toplevel.wl_surface().client());
        let peer = client.and_then(|client| client.get_credentials(&self.display).ok());
        peer.map_or(0, |peer| peer.pid.unsigned_abs())
    }

    fn put_away(&mut self, index: usize) {
        let button = self.button_of(&self.windows[index]);
        let (managed, now) = (&mut self.windows[index], Instant::now());
        managed.motion = Some(Motion::into(now, managed.shown(now).0, button));
        managed.minimized = true;
    }

    /// Where a minimized window goes: its button, or else the lower edge.
    pub fn button_of(&self, managed: &Managed) -> Area {
        managed.button.unwrap_or_else(|| {
            let screen = self.whole(self.monitor_of(managed.area));
            let size = (screen.size.w / 12, screen.size.h / 12);
            let x = managed.area.loc.x + (managed.area.size.w - size.0) / 2;
            Area::new(
                (x, screen.loc.y + screen.size.h - size.1).into(),
                size.into(),
            )
        })
    }

    pub fn minimize(&mut self, index: usize) {
        self.part_ways(index);
        self.put_away(index);
        self.focus_next();
        self.dirty = true;
    }

    /// Carries out what a button in a header asks for.
    pub fn command(&mut self, window: &Window, command: Command) {
        let Some(index) = self.find(window) else {
            return;
        };
        match command {
            Command::Move => self.start_move(index),
            Command::Minimize => self.minimize(index),
            Command::Maximize(on) => {
                self.show_as(index, if on { Mode::Maximized } else { Mode::Normal });
            }
            Command::Close => self.windows[index].close(),
            Command::Layouts => self.tell_menu(index, true),
        }
    }

    /// Draws the headers that changed.
    pub fn update_headers(&mut self) {
        let mut asked = Vec::new();
        for index in 0..self.windows.len() {
            let active = self.is_active(&self.windows[index].window);
            let monitor = self.monitor_of(self.windows[index].area);
            let scale = monitor.map_or(1.0, |monitor| self.monitors[monitor].scale()) as f32;
            let managed = &mut self.windows[index];
            if !managed.visible() || !managed.header() {
                continue;
            }
            let look = managed.look(active, scale);
            let (commands, new) = managed.frame.update(&look);
            self.dirty |= new;
            asked.extend(
                commands
                    .into_iter()
                    .map(|command| (managed.window.clone(), command)),
            );
        }
        for (window, command) in asked {
            self.command(&window, command);
        }
    }

    /// Forgets what is gone, and tells apps on which display they are.
    pub fn tidy(&mut self) {
        let count = self.windows.len();
        for managed in self
            .windows
            .iter_mut()
            .filter(|managed| !managed.window.alive())
        {
            managed.unlist();
        }
        self.windows.retain(|managed| managed.window.alive());
        self.loose.retain(IsAlive::alive);
        self.popups.cleanup();
        for monitor in &self.monitors {
            layer_map_for_output(&monitor.output).cleanup();
        }
        if self.windows.len() != count {
            self.focus_next();
        }
        for managed in &self.windows {
            for monitor in &self.monitors {
                tell_where(managed, monitor);
            }
        }
    }
}

/// Tells an app which of its surfaces are on this display.
///
/// `output_update` goes through a surface and all below it by itself. It must
/// not be called from `Window::with_surfaces`, which holds the same locks.
fn tell_where(managed: &Managed, monitor: &Monitor) {
    let Some(surface) = managed.window.wl_surface() else {
        return;
    };
    let on = |place: Point<i32, Logical>, seen: Rectangle<i32, Logical>| {
        let part = seen
            .intersection(monitor.area)
            .filter(|_| managed.visible());
        part.map(|part| Rectangle::new(part.loc - place, part.size))
    };
    let area = managed.area;
    let place = area.loc - managed.window.geometry().loc;
    output_update(&monitor.output, on(place, area), &surface);
    for (popup, offset) in PopupManager::popups_for_surface(&surface) {
        // A menu may reach out of its window, so its own surface counts.
        let place = area.loc + offset - popup.geometry().loc;
        let seen = Rectangle::new(place, monitor.area.size);
        output_update(&monitor.output, on(place, seen), popup.wl_surface());
    }
}

fn size_of(managed: &Managed) -> Size<i32, Logical> {
    managed.window.geometry().size
}

#[derive(Default)]
pub struct ClientState {
    pub compositor: smithay::wayland::compositor::CompositorClientState,
    /// The number of the program on the other end, or 0.
    pub pid: u32,
}

impl smithay::reexports::wayland_server::backend::ClientData for ClientState {}

pub fn client_state(stream: &std::os::unix::net::UnixStream) -> Arc<ClientState> {
    let peer = smithay::reexports::rustix::net::sockopt::socket_peercred(stream);
    Arc::new(ClientState {
        pid: peer.map_or(0, |peer| peer.pid.as_raw_nonzero().get().unsigned_abs()),
        ..ClientState::default()
    })
}
