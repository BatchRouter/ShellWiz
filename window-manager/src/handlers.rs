//! What apps can ask for, in the words of Wayland.

use std::borrow::Cow;

use smithay::{
    backend::{input::KeyState, renderer::utils::on_commit_buffer_handler},
    desktop::{
        LayerSurface, PopupKeyboardGrab, PopupKind, PopupPointerGrab, PopupUngrabStrategy, Window,
        find_popup_root_surface, get_popup_toplevel_coords, layer_map_for_output,
    },
    input::{
        Seat, SeatHandler, SeatState,
        keyboard::{KeyboardTarget, KeysymHandle, LedState, ModifiersState},
        pointer::{self, CursorImageStatus},
    },
    reexports::{
        wayland_protocols::xdg::{
            decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as Decoration,
            shell::server::xdg_toplevel::ResizeEdge,
        },
        wayland_server::{
            Client, Resource,
            protocol::{
                wl_buffer::WlBuffer, wl_output::WlOutput, wl_seat::WlSeat, wl_surface::WlSurface,
            },
        },
    },
    utils::{IsAlive, Logical, Point, Serial},
    wayland::{
        buffer::BufferHandler,
        compositor::{
            BufferAssignment, CompositorClientState, CompositorHandler, CompositorState,
            SurfaceAttributes, get_parent, is_sync_subsurface, with_states,
        },
        output::OutputHandler,
        seat::WaylandFocus,
        selection::{
            SelectionHandler, SelectionSource, SelectionTarget,
            data_device::{
                ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
                set_data_device_focus,
            },
            primary_selection::{
                PrimarySelectionHandler, PrimarySelectionState, set_primary_focus,
            },
        },
        session_lock::LockSurface,
        shell::{
            wlr_layer::{
                KeyboardInteractivity, Layer, LayerSurface as WlrLayerSurface, LayerSurfaceData,
                WlrLayerShellHandler, WlrLayerShellState,
            },
            xdg::{
                PopupSurface, PositionerState, ShellClient, ToplevelSurface, XdgShellHandler,
                XdgShellState, decoration::XdgDecorationHandler,
            },
        },
        shm::{ShmHandler, ShmState},
    },
    xwayland::{X11Surface, XWaylandClientData},
};

use crate::{
    layout::Edges,
    state::{ClientState, State},
    windows::Mode,
};

/// What gets the keyboard.
#[derive(Clone, Debug, PartialEq)]
pub enum Focus {
    Window(Window),
    Layer(LayerSurface),
    Popup(PopupKind),
    Lock(LockSurface),
}

impl IsAlive for Focus {
    fn alive(&self) -> bool {
        match self {
            Self::Window(window) => window.alive(),
            Self::Layer(layer) => layer.alive(),
            Self::Popup(popup) => popup.alive(),
            Self::Lock(surface) => surface.alive(),
        }
    }
}

impl WaylandFocus for Focus {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        match self {
            Self::Window(window) => window.wl_surface(),
            Self::Layer(layer) => Some(Cow::Borrowed(layer.wl_surface())),
            Self::Popup(popup) => Some(Cow::Borrowed(popup.wl_surface())),
            Self::Lock(surface) => Some(Cow::Borrowed(surface.wl_surface())),
        }
    }
}

impl From<PopupKind> for Focus {
    fn from(popup: PopupKind) -> Self {
        Self::Popup(popup)
    }
}

impl From<Focus> for WlSurface {
    fn from(focus: Focus) -> Self {
        // Only menus of Wayland apps come here, and those always have a surface.
        focus
            .wl_surface()
            .expect("a window with a Wayland menu has a surface")
            .into_owned()
    }
}

impl Focus {
    /// Old X11 windows take the keyboard in their own way.
    fn x11(&self) -> Option<&X11Surface> {
        match self {
            Self::Window(window) => window.x11_surface(),
            _ => None,
        }
    }
}

impl KeyboardTarget<State> for Focus {
    fn enter(
        &self,
        seat: &Seat<State>,
        state: &mut State,
        keys: Vec<KeysymHandle<'_>>,
        serial: Serial,
    ) {
        match self.x11() {
            Some(surface) => KeyboardTarget::enter(surface, seat, state, keys, serial),
            None => {
                if let Some(surface) = self.wl_surface() {
                    KeyboardTarget::enter(&*surface, seat, state, keys, serial);
                }
            }
        }
    }

    fn leave(&self, seat: &Seat<State>, state: &mut State, serial: Serial) {
        match self.x11() {
            Some(surface) => KeyboardTarget::leave(surface, seat, state, serial),
            None => {
                if let Some(surface) = self.wl_surface() {
                    KeyboardTarget::leave(&*surface, seat, state, serial);
                }
            }
        }
    }

    fn key(
        &self,
        seat: &Seat<State>,
        state: &mut State,
        key: KeysymHandle<'_>,
        pressed: KeyState,
        serial: Serial,
        time: u32,
    ) {
        match self.x11() {
            Some(surface) => KeyboardTarget::key(surface, seat, state, key, pressed, serial, time),
            None => {
                if let Some(surface) = self.wl_surface() {
                    KeyboardTarget::key(&*surface, seat, state, key, pressed, serial, time);
                }
            }
        }
    }

    fn modifiers(
        &self,
        seat: &Seat<State>,
        state: &mut State,
        held: ModifiersState,
        serial: Serial,
    ) {
        match self.x11() {
            Some(surface) => KeyboardTarget::modifiers(surface, seat, state, held, serial),
            None => {
                if let Some(surface) = self.wl_surface() {
                    KeyboardTarget::modifiers(&*surface, seat, state, held, serial);
                }
            }
        }
    }
}

impl SeatHandler for State {
    type KeyboardFocus = Focus;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seats
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focus: Option<&Focus>) {
        let surface = focus.and_then(WaylandFocus::wl_surface);
        let client = surface.and_then(|surface| self.display.get_client(surface.id()).ok());
        set_data_device_focus(&self.display, seat, client.clone());
        set_primary_focus(&self.display, seat, client);
        let surface = focus.and_then(WaylandFocus::wl_surface);
        self.protocols
            .text
            .focus(surface.map(|surface| surface.into_owned()));
    }

    fn led_state_changed(&mut self, _: &Seat<Self>, lights: LedState) {
        self.show_locks(lights);
    }

    fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
        self.set_cursor(image);
    }
}

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        if let Some(xwayland) = client.get_data::<XWaylandClientData>() {
            return &xwayland.compositor_state;
        }
        let own = client.get_data::<ClientState>();
        &own.expect("every client is added with this state")
            .compositor
    }

    fn commit(&mut self, surface: &WlSurface) {
        let emptied = with_states(surface, |states| {
            let mut now = states.cached_state.get::<SurfaceAttributes>();
            matches!(now.current().buffer, Some(BufferAssignment::Removed))
        });
        if emptied {
            self.surface_leaves(surface);
        }
        on_commit_buffer_handler::<Self>(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(index) = self.find_surface(&root) {
                self.committed(index);
            }
        }
        self.popups.commit(surface);
        if let Some(PopupKind::Xdg(popup)) = self.popups.find_popup(surface)
            && !popup.is_initial_configure_sent()
        {
            // The first answer cannot fail, because nothing was sent before it.
            let _ = popup.send_configure();
        }
        self.layer_committed(surface);
        self.dirty = true;
    }

    fn destroyed(&mut self, surface: &WlSurface) {
        self.surface_leaves(surface);
    }
}

impl State {
    /// An app that hides its window, closes it or ends takes the picture along.
    fn surface_leaves(&mut self, surface: &WlSurface) {
        if let Some(index) = self
            .find_surface(surface)
            .filter(|index| self.windows[*index].placed)
        {
            self.farewell(index);
            self.windows[index].placed = false;
            if self.is_active(&self.windows[index].window) {
                self.focus_next();
            }
            self.dirty = true;
        }
    }

    fn committed(&mut self, index: usize) {
        let managed = &mut self.windows[index];
        managed.window.on_commit();
        if let Some(toplevel) = managed.window.toplevel()
            && !toplevel.is_initial_configure_sent()
        {
            let toplevel = toplevel.clone();
            self.first_answer(index, &toplevel);
            return;
        }
        let size = self.windows[index].window.geometry().size;
        let drawn = size.w > 0 && size.h > 0;
        match (self.windows[index].placed, drawn) {
            (false, true) => self.place(index, size),
            (true, true) => {
                self.windows[index].drawn(size);
            }
            (true, false) => {
                self.windows[index].placed = false;
                self.focus_next();
            }
            (false, false) => {}
        }
    }

    fn first_answer(&mut self, index: usize, toplevel: &ToplevelSurface) {
        self.windows[index].started = true;
        self.prepare(index);
        let free = self.free(self.monitor_at(self.pointer));
        let free = self.windows[index].fill(free).size;
        toplevel.with_pending_state(|state| state.bounds = Some(free));
        let mode = self.windows[index].mode;
        if mode == Mode::Normal {
            let size = self.first_size(index);
            toplevel.with_pending_state(|state| state.size = size);
            toplevel.send_configure();
        } else {
            self.show_as(index, mode);
        }
    }

    fn layer_committed(&mut self, surface: &WlSurface) {
        let Some((monitor, layer)) = self.layer_of(surface) else {
            return;
        };
        let mut layers = layer_map_for_output(&self.monitors[monitor].output);
        let before = layers.non_exclusive_zone();
        layers.arrange();
        let after = layers.non_exclusive_zone();
        drop(layers);
        let answered = with_states(surface, |states| {
            let data = states.data_map.get::<LayerSurfaceData>();
            data.is_some_and(|data| data.lock().is_ok_and(|data| data.initial_configure_sent))
        });
        if !answered {
            layer.layer_surface().send_configure();
            return;
        }
        let state = layer.cached_state();
        if state.keyboard_interactivity == KeyboardInteractivity::Exclusive
            && matches!(state.layer, Layer::Top | Layer::Overlay)
            && self.focus != Some(Focus::Layer(layer.clone()))
        {
            self.set_focus(Some(Focus::Layer(layer)));
        }
        if before != after {
            self.refit();
        }
    }

    /// Keeps a menu on the screen.
    fn place_popup(&self, popup: &PopupSurface, positioner: PositionerState) {
        let kind = PopupKind::Xdg(popup.clone());
        let root = find_popup_root_surface(&kind).ok();
        let corner = root.and_then(|root| {
            if let Some(index) = self.find_surface(&root) {
                return Some(self.windows[index].area.loc);
            }
            let (monitor, layer) = self.layer_of(&root)?;
            let monitor = &self.monitors[monitor];
            let place = layer_map_for_output(&monitor.output)
                .layer_geometry(&layer)?
                .loc;
            Some(place + monitor.area.loc)
        });
        let geometry = match corner {
            Some(corner) => {
                let mut room = self.whole(self.monitor_at(corner.to_f64()));
                room.loc -= corner + get_popup_toplevel_coords(&kind);
                positioner.get_unconstrained_geometry(room)
            }
            None => positioner.get_geometry(),
        };
        popup.with_pending_state(|state| {
            state.geometry = geometry;
            state.positioner = positioner;
        });
    }

    fn focus_of(&self, surface: &WlSurface) -> Option<Focus> {
        if let Some(index) = self.find_surface(surface) {
            return Some(Focus::Window(self.windows[index].window.clone()));
        }
        self.layer_of(surface).map(|(_, layer)| Focus::Layer(layer))
    }

    fn of_toplevel(&self, toplevel: &ToplevelSurface) -> Option<usize> {
        self.find_surface(toplevel.wl_surface())
    }

    /// Whether the app really has the mouse button that `serial` stands for.
    fn holds_button(&self, serial: Serial) -> bool {
        self.seat
            .get_pointer()
            .is_some_and(|pointer| pointer.has_grab(serial))
    }

    fn show_toplevel_as(&mut self, toplevel: &ToplevelSurface, mode: Mode) {
        if let Some(index) = self.of_toplevel(toplevel) {
            self.show_as(index, mode);
        }
        // An app that asks has to get an answer, also when nothing changes.
        if toplevel.is_initial_configure_sent() {
            toplevel.send_configure();
        }
    }
}

impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.shell
    }

    fn client_pong(&mut self, client: ShellClient) {
        self.answered(&client);
    }

    fn new_toplevel(&mut self, toplevel: ToplevelSurface) {
        // Apps that draw their own header do not ask for one. The others do so
        // in `XdgDecorationHandler`.
        self.add(Window::new_wayland_window(toplevel), false);
    }

    fn toplevel_destroyed(&mut self, toplevel: ToplevelSurface) {
        if let Some(index) = self.of_toplevel(&toplevel) {
            self.remove(index);
        }
    }

    fn new_popup(&mut self, popup: PopupSurface, positioner: PositionerState) {
        self.place_popup(&popup, positioner);
        let _ = self.popups.track_popup(PopupKind::Xdg(popup));
    }

    fn popup_destroyed(&mut self, _: PopupSurface) {
        self.dirty = true;
    }

    fn reposition_request(&mut self, popup: PopupSurface, positioner: PositionerState, token: u32) {
        self.place_popup(&popup, positioner);
        popup.send_repositioned(token);
    }

    fn grab(&mut self, popup: PopupSurface, seat: WlSeat, serial: Serial) {
        let Some(seat) = Seat::<Self>::from_resource(&seat) else {
            return;
        };
        let kind = PopupKind::Xdg(popup);
        let Some(root) = find_popup_root_surface(&kind)
            .ok()
            .and_then(|root| self.focus_of(&root))
        else {
            return;
        };
        let Ok(mut grab) = self.popups.grab_popup(root, kind, &seat, serial) else {
            return;
        };
        let before = grab.previous_serial().unwrap_or(serial);
        if let Some(keyboard) = seat.get_keyboard() {
            if keyboard.is_grabbed() && !keyboard.has_grab(serial) && !keyboard.has_grab(before) {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            keyboard.set_focus(self, grab.current_grab(), serial);
            keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        }
        if let Some(pointer) = seat.get_pointer() {
            if pointer.is_grabbed() && !pointer.has_grab(serial) && !pointer.has_grab(before) {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            pointer.set_grab(
                self,
                PopupPointerGrab::new(&grab),
                serial,
                pointer::Focus::Keep,
            );
        }
    }

    fn move_request(&mut self, toplevel: ToplevelSurface, _: WlSeat, serial: Serial) {
        if self.holds_button(serial)
            && let Some(index) = self.of_toplevel(&toplevel)
        {
            self.start_move(index);
        }
    }

    fn resize_request(
        &mut self,
        toplevel: ToplevelSurface,
        _: WlSeat,
        serial: Serial,
        edge: ResizeEdge,
    ) {
        if self.holds_button(serial)
            && let Some(index) = self.of_toplevel(&toplevel)
        {
            let window = self.windows[index].window.clone();
            self.start_resize(&window, edges(edge));
        }
    }

    /// An app that draws its own title bar was clicked there with the right button.
    fn show_window_menu(
        &mut self,
        toplevel: ToplevelSurface,
        _: WlSeat,
        _: Serial,
        _: Point<i32, Logical>,
    ) {
        if let Some(index) = self.of_toplevel(&toplevel) {
            self.tell_menu(index, false);
        }
    }

    fn maximize_request(&mut self, toplevel: ToplevelSurface) {
        self.show_toplevel_as(&toplevel, Mode::Maximized);
    }

    fn unmaximize_request(&mut self, toplevel: ToplevelSurface) {
        self.show_toplevel_as(&toplevel, Mode::Normal);
    }

    fn fullscreen_request(&mut self, toplevel: ToplevelSurface, _: Option<WlOutput>) {
        self.show_toplevel_as(&toplevel, Mode::Fullscreen);
    }

    fn unfullscreen_request(&mut self, toplevel: ToplevelSurface) {
        self.show_toplevel_as(&toplevel, Mode::Normal);
    }

    fn minimize_request(&mut self, toplevel: ToplevelSurface) {
        if let Some(index) = self.of_toplevel(&toplevel) {
            self.minimize(index);
        }
    }
}

fn edges(edge: ResizeEdge) -> Edges {
    use ResizeEdge as E;
    Edges {
        left: matches!(edge, E::Left | E::TopLeft | E::BottomLeft),
        right: matches!(edge, E::Right | E::TopRight | E::BottomRight),
        top: matches!(edge, E::Top | E::TopLeft | E::TopRight),
        bottom: matches!(edge, E::Bottom | E::BottomLeft | E::BottomRight),
    }
}

impl XdgDecorationHandler for State {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        self.decorate(&toplevel, Decoration::ServerSide);
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, mode: Decoration) {
        self.decorate(&toplevel, mode);
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        self.decorate(&toplevel, Decoration::ServerSide);
    }
}

impl State {
    fn decorate(&mut self, toplevel: &ToplevelSurface, mode: Decoration) {
        toplevel.with_pending_state(|state| state.decoration_mode = Some(mode));
        if let Some(index) = self.of_toplevel(toplevel) {
            self.windows[index].framed = mode == Decoration::ServerSide;
        }
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
        self.dirty = true;
    }
}

impl WlrLayerShellHandler for State {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layers
    }

    fn new_layer_surface(
        &mut self,
        surface: WlrLayerSurface,
        wanted: Option<WlOutput>,
        _: Layer,
        namespace: String,
    ) {
        let layer = LayerSurface::new(surface, namespace);
        let wanted = wanted.and_then(|wanted| {
            self.monitors
                .iter()
                .position(|monitor| monitor.output.owns(&wanted))
        });
        match wanted.or_else(|| self.monitor_at(self.pointer)) {
            Some(index) => {
                // It fails only for a surface that is there already.
                let _ = layer_map_for_output(&self.monitors[index].output).map_layer(&layer);
            }
            None => layer.layer_surface().send_close(),
        }
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        if let Some((monitor, layer)) = self.layer_of(surface.wl_surface()) {
            layer_map_for_output(&self.monitors[monitor].output).unmap_layer(&layer);
            if self.focus == Some(Focus::Layer(layer)) {
                self.focus_next();
            }
            self.refit();
        }
    }
}

impl SelectionHandler for State {
    type SelectionUserData = ();

    fn new_selection(
        &mut self,
        kind: SelectionTarget,
        source: Option<SelectionSource>,
        _: Seat<Self>,
    ) {
        if let Some(xwm) = &mut self.xwm {
            let _ = xwm.new_selection(kind, source.map(|source| source.mime_types()));
        }
    }

    fn send_selection(
        &mut self,
        kind: SelectionTarget,
        mime: String,
        to: std::os::fd::OwnedFd,
        _: Seat<Self>,
        (): &(),
    ) {
        if let Some(xwm) = &mut self.xwm {
            let _ = xwm.send_selection(kind, mime, to, self.handle.clone());
        }
    }
}

impl DataDeviceHandler for State {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device
    }
}

impl PrimarySelectionHandler for State {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary
    }
}

impl ClientDndGrabHandler for State {}
impl ServerDndGrabHandler for State {}
impl OutputHandler for State {}

impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _: &WlBuffer) {}
}

impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}

smithay::delegate_compositor!(State);
smithay::delegate_data_device!(State);
smithay::delegate_layer_shell!(State);
smithay::delegate_output!(State);
smithay::delegate_primary_selection!(State);
smithay::delegate_seat!(State);
smithay::delegate_shm!(State);

smithay::delegate_xdg_decoration!(State);
smithay::delegate_xdg_shell!(State);
smithay::delegate_xwayland_shell!(State);
