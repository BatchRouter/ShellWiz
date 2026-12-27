//! What apps can ask of the desktop beside windows: buffers of the graphics
//! card, sharp scales, cursors by name, being left alone while a film plays,
//! and the lock screen.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use smithay::{
    backend::{
        allocator::dmabuf::Dmabuf,
        egl::EGLDevice,
        input::TabletToolDescriptor,
        renderer::{ImportDma, gles::GlesRenderer},
    },
    input::pointer::CursorImageStatus,
    output::Output,
    reexports::{
        calloop::LoopHandle,
        wayland_server::{
            DisplayHandle,
            protocol::{wl_output::WlOutput, wl_surface::WlSurface},
        },
    },
    utils::{IsAlive, Logical, SERIAL_COUNTER, Size},
    wayland::{
        compositor::with_states,
        cursor_shape::CursorShapeManagerState,
        dmabuf::{DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        fractional_scale::{
            FractionalScaleHandler, FractionalScaleManagerState, with_fractional_scale,
        },
        idle_inhibit::{IdleInhibitHandler, IdleInhibitManagerState},
        idle_notify::{IdleNotifierHandler, IdleNotifierState},
        pointer_gestures::PointerGesturesState,
        session_lock::{LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker},
        single_pixel_buffer::SinglePixelBufferState,
        tablet_manager::TabletSeatHandler,
        viewporter::ViewporterState,
        xdg_activation::{
            XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
        },
    },
};

use crate::{
    handlers::Focus,
    screen::Screen,
    state::{ClientState, State},
};

/// A permission to come to the front is good for this long.
const RECENT: Duration = Duration::from_secs(10);

pub struct Protocols {
    buffers: DmabufState,
    activation: XdgActivationState,
    pub idle: IdleNotifierState<State>,
    /// Films and calls that keep the screen on.
    awake: Vec<WlSurface>,
    /// One of them can be seen.
    pub kept_awake: bool,
    /// Where apps take text.
    pub text: crate::text::Text,
    lock: SessionLockManagerState,
    /// These only have to stay alive.
    _others: (
        CursorShapeManagerState,
        FractionalScaleManagerState,
        IdleInhibitManagerState,
        PointerGesturesState,
        SinglePixelBufferState,
        ViewporterState,
    ),
}

/// The lock screen. While it is there, nothing else is drawn or gets input,
/// also when the program that shows it has ended.
#[derive(Default)]
pub struct Locked {
    pub surfaces: Vec<(Output, LockSurface)>,
    /// Hears that the apps are out of sight, once that is true on all screens.
    waiting: Option<SessionLocker>,
}

impl Locked {
    /// All apps are out of sight.
    pub fn hidden(&self) -> bool {
        self.waiting.is_none()
    }
}

impl Protocols {
    pub fn new(
        display: &DisplayHandle,
        handle: &LoopHandle<'static, State>,
        screen: &mut Screen,
        locker: Arc<AtomicU32>,
    ) -> Self {
        let mut buffers = DmabufState::new();
        if let Some(renderer) = screen.try_renderer() {
            offer_buffers(&mut buffers, display, renderer);
        }
        Self {
            buffers,
            activation: XdgActivationState::new::<State>(display),
            idle: IdleNotifierState::new(display, handle.clone()),
            awake: Vec::new(),
            kept_awake: false,
            text: crate::text::Text::offer(display),
            // Whoever locks can also unlock, so that is only for our own program.
            lock: SessionLockManagerState::new::<State, _>(display, move |client| {
                let pid = client.get_data::<ClientState>().map_or(0, |own| own.pid);
                pid != 0 && pid == locker.load(Ordering::Acquire)
            }),
            _others: (
                CursorShapeManagerState::new::<State>(display),
                FractionalScaleManagerState::new::<State>(display),
                IdleInhibitManagerState::new::<State>(display),
                PointerGesturesState::new::<State>(display),
                SinglePixelBufferState::new::<State>(display),
                ViewporterState::new::<State>(display),
            ),
        }
    }
}

/// Lets apps hand over pictures that already are in the graphics card.
fn offer_buffers(buffers: &mut DmabufState, display: &DisplayHandle, renderer: &GlesRenderer) {
    let formats = renderer.dmabuf_formats();
    let device = EGLDevice::device_for_display(renderer.egl_context().display());
    let node = device
        .ok()
        .and_then(|device| device.try_get_render_node().ok().flatten());
    let feedback = node.and_then(|node| {
        let builder = DmabufFeedbackBuilder::new(node.dev_id(), formats.clone());
        builder.build().ok()
    });
    match feedback {
        Some(feedback) => {
            buffers.create_global_with_default_feedback::<State>(display, &feedback);
        }
        None => {
            buffers.create_global::<State>(display, formats);
        }
    }
}

impl State {
    /// Only apps that can be seen keep the screen on.
    pub fn update_idle(&mut self) {
        self.protocols.awake.retain(IsAlive::alive);
        let mut awake = self.protocols.awake.iter();
        let awake = awake.any(|surface| {
            let mut root = surface.clone();
            while let Some(parent) = smithay::wayland::compositor::get_parent(&root) {
                root = parent;
            }
            let window = self.find_surface(&root);
            window.is_none_or(|index| self.windows[index].visible())
        });
        self.protocols.kept_awake = awake;
        self.protocols.idle.set_is_inhibited(awake);
    }

    /// Everything was drawn once more. The apps are out of sight now.
    pub fn confirm_lock(&mut self) {
        if let Some(waiting) = self
            .locked
            .as_mut()
            .and_then(|locked| locked.waiting.take())
        {
            waiting.lock();
            self.tell_locked();
        }
    }

    /// A screen got another size.
    pub fn fit_lock(&self) {
        for (output, surface) in self.locked.iter().flat_map(|locked| &locked.surfaces) {
            let mut monitors = self.monitors.iter();
            if let Some(monitor) = monitors.find(|monitor| monitor.output == *output)
                && surface.alive()
            {
                fit(surface, monitor.area.size);
            }
        }
    }

    fn focus_lock(&mut self) {
        let Some(locked) = &mut self.locked else {
            return;
        };
        locked.surfaces.retain(|(_, surface)| surface.alive());
        let first = locked.surfaces.first();
        let first = first.map(|(_, surface)| Focus::Lock(surface.clone()));
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, first, SERIAL_COUNTER.next_serial());
        }
        self.dirty = true;
    }
}

/// Tells the lock screen how large it has to be.
fn fit(surface: &LockSurface, size: Size<i32, Logical>) {
    let size = (size.w.max(0) as u32, size.h.max(0) as u32);
    surface.with_pending_state(|state| state.size = Some(size.into()));
    surface.send_configure();
}

impl DmabufHandler for State {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.protocols.buffers
    }

    fn dmabuf_imported(&mut self, _: &DmabufGlobal, dmabuf: Dmabuf, notifier: ImportNotifier) {
        let renderer = self.screen.try_renderer();
        if renderer.is_some_and(|renderer| renderer.import_dmabuf(&dmabuf, None).is_ok()) {
            let _ = notifier.successful::<State>();
        } else {
            notifier.failed();
        }
    }
}

impl FractionalScaleHandler for State {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let scale = self
            .monitor_at(self.pointer)
            .map(|index| self.monitors[index].scale());
        with_states(&surface, |states| {
            with_fractional_scale(states, |state| {
                state.set_preferred_scale(scale.unwrap_or(self.scale));
            });
        });
    }
}

impl TabletSeatHandler for State {
    fn tablet_tool_image(&mut self, _: &TabletToolDescriptor, image: CursorImageStatus) {
        self.set_cursor(image);
    }
}

impl XdgActivationHandler for State {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.protocols.activation
    }

    /// Only a program that is in use can hand the front to another one.
    fn token_created(&mut self, _: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        let Some((serial, seat)) = data.serial else {
            return false;
        };
        let seat = smithay::input::Seat::<State>::from_resource(&seat);
        let keyboard = seat.as_ref().and_then(|seat| seat.get_keyboard());
        let last = keyboard.and_then(|keyboard| keyboard.last_enter());
        let pointer = seat.as_ref().and_then(|seat| seat.get_pointer());
        let last_pointer = pointer.and_then(|pointer| pointer.last_enter());
        [last, last_pointer]
            .into_iter()
            .flatten()
            .any(|last| serial.is_no_older_than(&last))
    }

    fn request_activation(
        &mut self,
        token: XdgActivationToken,
        data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        if data.timestamp.elapsed() < RECENT
            && let Some(index) = self.find_surface(&surface)
        {
            let window = self.windows[index].window.clone();
            self.activate(Some(window));
        }
        self.protocols.activation.remove_token(&token);
    }
}

impl IdleNotifierHandler for State {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.protocols.idle
    }
}

impl IdleInhibitHandler for State {
    fn inhibit(&mut self, surface: WlSurface) {
        self.protocols.awake.push(surface);
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        self.protocols.awake.retain(|other| *other != surface);
    }
}

impl SessionLockHandler for State {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.protocols.lock
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        // A second lock screen may only take over from one that has ended.
        let shown = self.locked.iter().flat_map(|locked| &locked.surfaces);
        if shown.into_iter().any(|(_, surface)| surface.alive()) {
            return;
        }
        self.drag = None;
        self.hint = None;
        let surfaces = Vec::new();
        self.locked = Some(Locked {
            surfaces,
            waiting: Some(confirmation),
        });
        self.focus_lock();
        self.pointer_to(self.pointer, 0);
    }

    fn unlock(&mut self) {
        self.locked = None;
        self.tell_locked();
        self.focus_next();
        self.pointer_to(self.pointer, 0);
        self.dirty = true;
    }

    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        let Some(output) = Output::from_resource(&output) else {
            return;
        };
        let monitor = self
            .monitors
            .iter()
            .find(|monitor| monitor.output == output);
        if let (Some(monitor), Some(locked)) = (monitor, &mut self.locked) {
            fit(&surface, monitor.area.size);
            locked.surfaces.push((output, surface));
        }
        self.focus_lock();
    }
}

smithay::delegate_cursor_shape!(State);
smithay::delegate_dmabuf!(State);
smithay::delegate_fractional_scale!(State);
smithay::delegate_idle_inhibit!(State);
smithay::delegate_idle_notify!(State);
smithay::delegate_pointer_gestures!(State);
smithay::delegate_session_lock!(State);
smithay::delegate_single_pixel_buffer!(State);
smithay::delegate_viewporter!(State);
smithay::delegate_xdg_activation!(State);
