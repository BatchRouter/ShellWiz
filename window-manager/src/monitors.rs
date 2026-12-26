//! The screens, and how they stand next to each other.

use std::time::{Duration, Instant};

use smithay::{
    backend::renderer::damage::OutputDamageTracker,
    desktop::{LayerSurface, WindowSurfaceType, layer_map_for_output},
    output::{Mode, Output, PhysicalProperties, Scale, Subpixel},
    reexports::wayland_server::{
        DisplayHandle, backend::GlobalId, protocol::wl_surface::WlSurface,
    },
    utils::{Logical, Physical, Point, Size, Transform},
};

use crate::{
    arrange,
    hardware::Surface,
    layout::{self, Area},
    messages::{Arranged, Role},
    state::State,
    windows,
};

/// Where the pictures of a screen go.
#[allow(clippy::large_enum_variant, reason = "there is one for each screen")]
pub enum Target {
    /// The window of a test, with the size and scale it was last drawn in.
    Window(Option<(Size<i32, Physical>, f64, OutputDamageTracker)>),
    Hardware(Box<Surface>),
}

pub struct Monitor {
    pub output: Output,
    /// Finds its windows again. It stays when the display is pulled out.
    pub id: Option<String>,
    global: GlobalId,
    /// Its place on the desktop.
    pub area: Area,
    pub target: Target,
    /// The next picture differs from the last one.
    pub dirty: bool,
    /// The last picture is not on the screen yet.
    pub waiting: bool,
    /// The earliest moment for the next picture.
    pub next_picture: Instant,
}

impl Monitor {
    pub fn new(
        display: &DisplayHandle,
        name: String,
        size: Size<i32, smithay::utils::Raw>,
        target: Target,
    ) -> Self {
        let about = PhysicalProperties {
            size,
            subpixel: Subpixel::Unknown,
            make: "Unknown".into(),
            model: name.clone(),
        };
        let output = Output::new(name, about);
        let global = output.create_global::<State>(display);
        Self {
            output,
            id: None,
            global,
            area: Area::default(),
            target,
            dirty: true,
            waiting: false,
            next_picture: Instant::now(),
        }
    }

    pub fn scale(&self) -> f64 {
        self.output.current_scale().fractional_scale()
    }

    /// The size in real pixels, as people see it.
    pub fn pixels(&self) -> Size<i32, Physical> {
        let mode = self.output.current_mode();
        let size = mode.map(|mode| mode.size).unwrap_or_default();
        self.output.current_transform().transform_size(size)
    }

    /// The time from one picture to the next.
    pub fn beat(&self) -> Duration {
        let refresh = self
            .output
            .current_mode()
            .map_or(60_000, |mode| mode.refresh.max(1_000));
        Duration::from_secs_f64(1_000.0 / f64::from(refresh))
    }

    /// Sets size, scale and turn, and keeps the place.
    pub fn set(&mut self, mode: Mode, one: &Arranged) {
        let place = self.area.loc;
        self.output.change_current_state(
            Some(mode),
            Some(turned(one.turn)),
            Some(Scale::Fractional(one.scale)),
            Some(place),
        );
        self.output.set_preferred(mode);
        let shape = [mode.size.w, mode.size.h, mode.refresh];
        let [width, height] = arrange::room(shape, one.scale, one.turn);
        self.area = Area::new(place, (width, height).into());
        layer_map_for_output(&self.output).arrange();
        self.dirty = true;
    }

    /// Moves it to another place of the desktop.
    pub fn put(&mut self, place: Point<i32, Logical>) {
        self.area.loc = place;
        let place = Some(place);
        self.output.change_current_state(None, None, None, place);
    }
}

/// Counted like the turns of displays in Wayland.
fn turned(turn: u8) -> Transform {
    match turn {
        1 => Transform::_90,
        2 => Transform::_180,
        3 => Transform::_270,
        4 => Transform::Flipped,
        5 => Transform::Flipped90,
        6 => Transform::Flipped180,
        7 => Transform::Flipped270,
        _ => Transform::Normal,
    }
}

impl State {
    pub fn areas(&self) -> Vec<Area> {
        self.monitors.iter().map(|monitor| monitor.area).collect()
    }

    /// The screen at this place, or the closest one.
    pub fn monitor_at(&self, at: Point<f64, Logical>) -> Option<usize> {
        layout::nearest(&self.areas(), at)
    }

    /// The screen that shows most of `area`.
    pub fn monitor_of(&self, area: Area) -> Option<usize> {
        let middle = area.loc.to_f64() + area.size.to_f64().downscale(2.0).to_point();
        self.monitor_at(middle)
    }

    /// The whole screen. Without any, there is still a size to work with.
    pub fn whole(&self, monitor: Option<usize>) -> Area {
        monitor.map_or(Area::from_size((1280, 720).into()), |index| {
            self.monitors[index].area
        })
    }

    /// The screen without its taskbar.
    pub fn free(&self, monitor: Option<usize>) -> Area {
        let whole = self.whole(monitor);
        let Some(index) = monitor else {
            return whole;
        };
        let mut zone = layer_map_for_output(&self.monitors[index].output).non_exclusive_zone();
        if zone.size.w <= 0 || zone.size.h <= 0 {
            return whole;
        }
        zone.loc += whole.loc;
        let bars = self
            .windows
            .iter()
            .filter(|managed| managed.reserve > 0 && managed.placed && matches!(managed.role, Role::Bar | Role::Keys));
        let bars = bars.map(|managed| (managed.area, managed.reserve, managed.edge));
        bars.fold(zone, |free, (bar, reserve, edge)| {
            layout::without(whole, free, bar, reserve, edge)
        })
    }

    /// The taskbar, panel or background this surface belongs to, with its screen.
    pub fn layer_of(&self, surface: &WlSurface) -> Option<(usize, LayerSurface)> {
        self.monitors
            .iter()
            .enumerate()
            .find_map(|(index, monitor)| {
                let layers = layer_map_for_output(&monitor.output);
                let layer = layers.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)?;
                Some((index, layer.clone()))
            })
    }

    /// The window that covers this whole screen, with the taskbar.
    pub fn full_window(&self, monitor: usize) -> Option<usize> {
        let top = self.windows.iter().rposition(|managed| {
            let app = managed.role == Role::App && managed.visible();
            app && self.monitor_of(managed.area) == Some(monitor)
        })?;
        (self.windows[top].mode == windows::Mode::Fullscreen).then_some(top)
    }

    pub fn remove_monitor(&mut self, index: usize) {
        let monitor = self.monitors.remove(index);
        for layer in layer_map_for_output(&monitor.output).layers() {
            layer.layer_surface().send_close();
        }
        for managed in &self.windows {
            managed
                .window
                .with_surfaces(|surface, _| monitor.output.leave(surface));
        }
        self.display.remove_global::<Self>(monitor.global);
    }
}
