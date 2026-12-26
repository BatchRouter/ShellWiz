//! The real screens, the mouse and the keyboard.
//!
//! The session service (`logind` or `seatd`) hands over the devices. No part
//! of this needs more rights than the signed-in user has.

use std::error::Error;

use smithay::{
    backend::{
        allocator::{
            Fourcc,
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
        },
        drm::{
            DrmDevice, DrmDeviceFd, DrmEvent, DrmNode,
            compositor::{FrameFlags, PrimaryPlaneElement},
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
        },
        egl::{EGLContext, EGLDisplay},
        input::InputEvent,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::gles::GlesRenderer,
        session::{Event as SessionEvent, Session, libseat::LibSeatSession},
        udev::{UdevBackend, UdevEvent, all_gpus, primary_gpu},
    },
    output::Mode,
    reexports::{
        calloop::LoopHandle,
        drm::control::{
            Device, Mode as DrmMode, ModeFlags, ModeTypeFlags, connector, connector::Interface,
            crtc,
        },
        input::Libinput,
        rustix::fs::OFlags,
    },
    utils::DeviceFd,
};

use crate::{
    arrange::Known,
    messages::{Arranged, Shape},
    monitors::{Monitor, Target},
    screen::{Elements, Screen},
    state::State,
    tint::Gamma,
};

type Allocator = GbmAllocator<DrmDeviceFd>;
type Exporter = GbmFramebufferExporter<DrmDeviceFd>;
type Picture = DrmOutput<Allocator, Exporter, (), DrmDeviceFd>;

/// The way of pictures to one screen.
pub struct Surface {
    picture: Picture,
    /// The screen was turned off, until there is something to draw.
    off: bool,
    /// Its gamma table, where it has one.
    pub gamma: Option<Gamma>,
}

impl Surface {
    pub fn turn_off(&mut self) {
        if !self.off {
            match self.picture.with_compositor(|picture| picture.clear()) {
                Ok(()) => {
                    self.off = true;
                    if let Some(gamma) = &mut self.gamma {
                        gamma.stale = true;
                    }
                }
                Err(error) => eprintln!("A screen stays on: {error}"),
            }
        }
    }
}

pub struct Hardware {
    session: LibSeatSession,
    pub renderer: GlesRenderer,
    card: DrmOutputManager<Allocator, Exporter, (), DrmDeviceFd>,
    input: Libinput,
    /// The graphics card, for the gamma tables.
    file: DrmDeviceFd,
    /// The displays that are plugged in.
    connectors: Vec<connector::Info>,
}

impl Hardware {
    pub fn open(handle: &LoopHandle<'static, State>) -> Result<Self, Box<dyn Error>> {
        let (mut session, changes) = LibSeatSession::new()
            .map_err(|error| format!("There is no session to run in: {error}"))?;
        let seat = session.seat();
        let path = match primary_gpu(&seat)? {
            Some(path) => path,
            None => all_gpus(&seat)?
                .into_iter()
                .next()
                .ok_or("There is no graphics card")?,
        };
        let flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK;
        let file = DrmDeviceFd::new(DeviceFd::from(session.open(&path, flags)?));
        let own = file.clone();
        let (card, pictures) = DrmDevice::new(file.clone(), true)?;
        let device = card.device_id();
        let gbm = GbmDevice::new(file)?;
        // SAFETY: the display and the context stay on this thread, and the card
        // stays open for as long as they exist.
        let display = unsafe { EGLDisplay::new(gbm.clone())? };
        let context = EGLContext::new(&display)?;
        let formats = context.dmabuf_render_formats().clone();
        // SAFETY: as above, and no other renderer uses this context.
        let renderer = unsafe { GlesRenderer::new(context)? };
        let node = DrmNode::from_dev_id(device).ok();
        let card = DrmOutputManager::new(
            card,
            GbmAllocator::new(
                gbm.clone(),
                GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
            ),
            GbmFramebufferExporter::new(gbm.clone(), node),
            Some(gbm),
            [Fourcc::Xrgb8888, Fourcc::Argb8888],
            formats,
        );

        let mut input = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
        input
            .udev_assign_seat(&seat)
            .map_err(|()| "Mouse and keyboard cannot be opened")?;
        handle.insert_source(
            LibinputInputBackend::new(input.clone()),
            |event, _, state| {
                match &event {
                    InputEvent::DeviceAdded { device } => state.device_comes(device),
                    InputEvent::DeviceRemoved { device } => state.device_leaves(device),
                    _ => {}
                }
                state.input(event);
            },
        )?;
        handle.insert_source(changes, |event, (), state| state.session_changed(event))?;
        handle.insert_source(pictures, |event, _, state| state.picture_shown(event))?;
        handle.insert_source(
            UdevBackend::new(&seat)?,
            move |event, (), state| match event {
                UdevEvent::Changed { device_id } if device_id == device => state.find_monitors(),
                _ => {}
            },
        )?;
        Ok(Self {
            session,
            renderer,
            card,
            input,
            file: own,
            connectors: Vec::new(),
        })
    }

    /// Draws a picture and sends it. Returns whether the screen has to show it
    /// before the next one can come.
    pub fn draw(
        &mut self,
        surface: &mut Surface,
        elements: &[Elements],
        background: [f32; 4],
    ) -> Result<bool, Box<dyn Error>> {
        surface.off = false;
        let flags = FrameFlags::DEFAULT;
        let frame =
            surface
                .picture
                .render_frame(&mut self.renderer, elements, background, flags)?;
        if frame.is_empty {
            return Ok(false);
        }
        if frame.needs_sync()
            && let PrimaryPlaneElement::Swapchain(drawn) = &frame.primary_element
        {
            drawn.sync.wait()?;
        }
        drop(frame);
        surface.picture.queue_frame(())?;
        Ok(true)
    }

    /// Goes to another session, for example to a text console.
    pub fn switch_to(&mut self, terminal: i32) {
        if let Err(error) = self.session.change_vt(terminal) {
            eprintln!("Session {terminal} did not open: {error}");
        }
    }
}

impl State {
    fn session_changed(&mut self, event: SessionEvent) {
        let Screen::Hardware(hardware) = &mut self.screen else {
            return;
        };
        match event {
            SessionEvent::PauseSession => {
                hardware.input.suspend();
                hardware.card.pause();
            }
            SessionEvent::ActivateSession => {
                if hardware.input.resume().is_err() {
                    eprintln!("Mouse and keyboard did not come back");
                }
                if let Err(error) = hardware.card.activate(false) {
                    eprintln!("The screens did not come back: {error}");
                }
                for monitor in &mut self.monitors {
                    // The picture that was on its way never arrives.
                    monitor.waiting = false;
                    if let Target::Hardware(surface) = &monitor.target {
                        surface.picture.reset_buffers();
                    }
                }
                self.find_monitors();
                self.retint();
                self.dirty = true;
            }
        }
    }

    fn picture_shown(&mut self, event: DrmEvent) {
        match event {
            DrmEvent::VBlank(crtc) => {
                let shown = self.monitors.iter_mut().find(|monitor| {
                    matches!(&monitor.target, Target::Hardware(surface) if surface.picture.crtc() == crtc)
                });
                if let Some(monitor) = shown {
                    monitor.waiting = false;
                    if let Target::Hardware(surface) = &mut monitor.target {
                        if let Err(error) = surface.picture.frame_submitted() {
                            eprintln!("A picture was lost: {error}");
                            monitor.dirty = true;
                        }
                        // The screen is on again, so its table counts.
                        if let Some(gamma) = surface.gamma.as_mut().filter(|gamma| gamma.stale) {
                            gamma.apply(self.tint.kelvin());
                        }
                    }
                }
            }
            DrmEvent::Error(error) => eprintln!("The graphics card reports: {error}"),
        }
    }

    /// Looks which displays are plugged in.
    pub fn find_monitors(&mut self) {
        let Screen::Hardware(hardware) = &mut self.screen else {
            return;
        };
        match hardware.look() {
            Ok(known) => self.plugged(known),
            Err(error) => eprintln!("The displays cannot be read: {error}"),
        }
    }

    /// Shows an additional display.
    pub fn add_monitor(&mut self, one: &Arranged) -> Result<(), Box<dyn Error>> {
        let name = one.name.clone();
        let Screen::Hardware(hardware) = &mut self.screen else {
            let target = Target::Window(None);
            let mut monitor = Monitor::new(&self.display, name, (0, 0).into(), target);
            monitor.set(shape(one), one);
            self.monitors.push(monitor);
            return Ok(());
        };
        let connector = hardware.connector(&name)?;
        let mode = mode_of(connector, one).ok_or("it has no such size")?;
        let card = hardware.card.device();
        let resources = card.resource_handles()?;
        let busy: Vec<crtc::Handle> = self
            .monitors
            .iter()
            .filter_map(|monitor| match &monitor.target {
                Target::Hardware(surface) => Some(surface.picture.crtc()),
                Target::Window(_) => None,
            })
            .collect();
        let encoders = connector.encoders().iter();
        let crtc = encoders
            .filter_map(|encoder| card.get_encoder(*encoder).ok())
            .flat_map(|encoder| resources.filter_crtcs(encoder.possible_crtcs()))
            .find(|crtc| !busy.contains(crtc))
            .ok_or("the graphics card has no room for another one")?;
        let size = connector.size().unwrap_or_default();
        let size = (size.0 as i32, size.1 as i32).into();
        let handle = connector.handle();
        // The display gets its size first, because the surface asks for it.
        let mut monitor = Monitor::new(&self.display, name, size, Target::Window(None));
        monitor.set(Mode::from(mode), one);
        let nothing: DrmOutputRenderElements<GlesRenderer, Elements> =
            DrmOutputRenderElements::new();
        let picture = hardware.card.initialize_output(
            crtc,
            mode,
            &[handle],
            &monitor.output,
            None,
            &mut hardware.renderer,
            &nothing,
        )?;
        let gamma = Gamma::new(hardware.file.clone(), crtc);
        monitor.target = Target::Hardware(Box::new(Surface {
            picture,
            off: false,
            gamma,
        }));
        self.monitors.push(monitor);
        self.tint_now();
        Ok(())
    }

    /// Gives a display that is on another size, scale or turn.
    pub fn change_monitor(&mut self, index: usize, one: &Arranged) -> Result<(), Box<dyn Error>> {
        let monitor = &mut self.monitors[index];
        let new = shape(one);
        if let (Screen::Hardware(hardware), Target::Hardware(surface)) =
            (&mut self.screen, &mut monitor.target)
            && monitor.output.current_mode() != Some(new)
        {
            let connector = hardware.connector(&one.name)?;
            let mode = mode_of(connector, one).ok_or("it has no such size")?;
            let nothing: DrmOutputRenderElements<GlesRenderer, Elements> =
                DrmOutputRenderElements::new();
            let renderer = &mut hardware.renderer;
            surface.picture.use_mode(mode, renderer, &nothing)?;
            // The picture that was on its way had the old size.
            surface.picture.reset_buffers();
            monitor.waiting = false;
            if let Some(gamma) = &mut surface.gamma {
                gamma.stale = true;
            }
        }
        monitor.set(new, one);
        Ok(())
    }
}

fn shape(one: &Arranged) -> Mode {
    let [width, height, refresh] = one.shape;
    Mode {
        size: (width, height).into(),
        refresh,
    }
}

fn mode_of(connector: &connector::Info, one: &Arranged) -> Option<DrmMode> {
    let mut modes = connector.modes().iter().filter(|mode| usable(mode));
    modes.find(|mode| Mode::from(**mode) == shape(one)).copied()
}

/// Half pictures flicker, and no display needs them any more.
fn usable(mode: &DrmMode) -> bool {
    !mode.flags().contains(ModeFlags::INTERLACE)
}

/// What a display says about itself, or nothing.
fn label(card: &DrmDevice, connector: connector::Handle) -> Option<Vec<u8>> {
    let properties = card.get_properties(connector).ok()?;
    let mut all = properties.iter();
    let blob = all.find_map(|(id, value)| {
        let info = card.get_property(*id).ok()?;
        (info.name().to_bytes() == b"EDID").then_some(*value)
    })?;
    // 0 is a display without one.
    card.get_property_blob(blob)
        .ok()
        .filter(|data| blob != 0 && !data.is_empty())
}

impl Hardware {
    fn connector(&self, name: &str) -> Result<&connector::Info, Box<dyn Error>> {
        let mut all = self.connectors.iter();
        let found = all.find(|connector| plug(connector) == name);
        Ok(found.ok_or("it is not plugged in")?)
    }

    fn look(&mut self) -> std::io::Result<Vec<Known>> {
        let card = self.card.device();
        let all = card.resource_handles()?;
        let infos = all.connectors().iter();
        let infos = infos.filter_map(|connector| card.get_connector(*connector, true).ok());
        self.connectors = infos
            .filter(|connector| connector.state() == connector::State::Connected)
            .collect();
        let known = self.connectors.iter().map(|connector| {
            let modes: Vec<&DrmMode> = connector
                .modes()
                .iter()
                .filter(|mode| usable(mode))
                .collect();
            let preferred = modes
                .iter()
                .position(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED));
            let mut shapes: Vec<Shape> = Vec::new();
            for mode in &modes {
                let Mode { size, refresh } = Mode::from(**mode);
                let shape = [size.w, size.h, refresh];
                if !shapes.contains(&shape) {
                    shapes.push(shape);
                }
            }
            let best = preferred.map(|index| Mode::from(*modes[index]));
            let best = best.map(|mode| [mode.size.w, mode.size.h, mode.refresh]);
            let size = connector.size().unwrap_or_default();
            let mut known = Known {
                name: plug(connector),
                builtin: matches!(
                    connector.interface(),
                    Interface::EmbeddedDisplayPort | Interface::LVDS | Interface::DSI
                ),
                preferred: shapes
                    .iter()
                    .position(|shape| Some(*shape) == best)
                    .unwrap_or(0),
                shapes,
                millimeters: [size.0 as i32, size.1 as i32],
                ..Known::default()
            };
            if let Some(data) = label(card, connector.handle()) {
                crate::label::read(&data, &mut known);
            }
            known
        });
        Ok(known.collect())
    }
}

/// The name of a plug, for example "DP-1".
fn plug(connector: &connector::Info) -> String {
    let kind = connector.interface().as_str();
    format!("{kind}-{}", connector.interface_id())
}
