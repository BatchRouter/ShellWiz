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
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::gles::GlesRenderer,
        session::{Event as SessionEvent, Session, libseat::LibSeatSession},
        udev::{UdevBackend, UdevEvent, all_gpus, primary_gpu},
    },
    output::Mode,
    reexports::{
        calloop::LoopHandle,
        drm::control::{Device, ModeTypeFlags, connector, crtc},
        input::Libinput,
        rustix::fs::OFlags,
    },
    utils::DeviceFd,
};

use crate::{
    monitors::{Monitor, Target},
    screen::{Elements, Screen},
    state::State,
};

type Allocator = GbmAllocator<DrmDeviceFd>;
type Exporter = GbmFramebufferExporter<DrmDeviceFd>;
type Picture = DrmOutput<Allocator, Exporter, (), DrmDeviceFd>;

/// The way of pictures to one screen.
pub struct Surface {
    picture: Picture,
    connector: connector::Handle,
    /// The screen was turned off, until there is something to draw.
    off: bool,
}

impl Surface {
    pub fn turn_off(&mut self) {
        if !self.off {
            match self.picture.with_compositor(|picture| picture.clear()) {
                Ok(()) => self.off = true,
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
        })
    }

    /// Draws a picture and sends it. Returns whether the screen has to show it
    /// before the next one can come.
    pub fn draw(
        &mut self,
        surface: &mut Surface,
        elements: &[Elements<GlesRenderer>],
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
                    if let Target::Hardware(surface) = &monitor.target
                        && let Err(error) = surface.picture.frame_submitted()
                    {
                        eprintln!("A picture was lost: {error}");
                        monitor.dirty = true;
                    }
                }
            }
            DrmEvent::Error(error) => eprintln!("The graphics card reports: {error}"),
        }
    }

    /// Takes in screens that were plugged in, and lets go of the others.
    pub fn find_monitors(&mut self) {
        let Screen::Hardware(hardware) = &mut self.screen else {
            return;
        };
        let card = hardware.card.device();
        let connectors: Vec<connector::Info> = match card.resource_handles() {
            Ok(all) => {
                let infos = all.connectors().iter();
                infos
                    .filter_map(|connector| card.get_connector(*connector, true).ok())
                    .collect()
            }
            Err(error) => {
                eprintln!("The screens cannot be read: {error}");
                return;
            }
        };
        let plugged = |handle: connector::Handle| {
            connectors.iter().any(|connector| {
                connector.handle() == handle && connector.state() == connector::State::Connected
            })
        };
        for index in (0..self.monitors.len()).rev() {
            if let Target::Hardware(surface) = &self.monitors[index].target
                && !plugged(surface.connector)
            {
                self.remove_monitor(index);
            }
        }
        for connector in &connectors {
            let known = self.monitors.iter().any(|monitor| {
                matches!(&monitor.target, Target::Hardware(surface) if surface.connector == connector.handle())
            });
            if plugged(connector.handle()) && !known {
                let name = format!(
                    "{}-{}",
                    connector.interface().as_str(),
                    connector.interface_id()
                );
                if let Err(error) = self.add_monitor(connector, name.clone()) {
                    eprintln!("The screen {name} stays dark: {error}");
                }
            }
        }
        self.line_up();
    }

    fn add_monitor(
        &mut self,
        connector: &connector::Info,
        name: String,
    ) -> Result<(), Box<dyn Error>> {
        let scale = self.scale;
        let Screen::Hardware(hardware) = &mut self.screen else {
            return Ok(());
        };
        let modes = connector.modes();
        let mode = modes
            .iter()
            .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED));
        let mode = *mode.or(modes.first()).ok_or("it names no size")?;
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
        // The screen gets its size first, because the surface asks for it.
        let shape = Mode::from(mode);
        let mut monitor = Monitor::new(&self.display, name, size, Target::Window(None));
        monitor.set(shape, scale);
        let nothing: DrmOutputRenderElements<GlesRenderer, Elements<GlesRenderer>> =
            DrmOutputRenderElements::new();
        let picture = hardware.card.initialize_output(
            crtc,
            mode,
            &[connector.handle()],
            &monitor.output,
            None,
            &mut hardware.renderer,
            &nothing,
        )?;
        monitor.target = Target::Hardware(Box::new(Surface {
            picture,
            connector: connector.handle(),
            off: false,
        }));
        self.monitors.push(monitor);
        self.dirty = true;
        Ok(())
    }
}
