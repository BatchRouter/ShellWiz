//! The last picture of a window whose app has closed it, for the moment that
//! it takes to leave the screen. The app is gone by then and draws nothing.

use std::{error::Error, time::Instant};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, Offscreen, Renderer,
            damage::OutputDamageTracker,
            element::{Id, Kind, texture::TextureRenderElement, utils::RescaleRenderElement},
            gles::{GlesRenderer, GlesTexture},
        },
    },
    utils::{Logical, Physical, Point, Scale, Size, Transform},
};

use crate::{
    layout::Area,
    messages::Role,
    motion::{self, Motion, Shown},
    screen::{Elements, Part, whole_window},
    state::State,
    windows::Managed,
};

pub struct Closing {
    id: Id,
    texture: GlesTexture,
    /// Its place with the header and its own shadow.
    area: Area,
    real: Shown,
    motion: Motion,
}

impl Closing {
    fn new(
        renderer: &mut GlesRenderer,
        managed: &mut Managed,
        scale: f64,
        now: Instant,
    ) -> Result<Self, Box<dyn Error>> {
        let own = managed.window.bbox();
        let corner = managed.area.loc - managed.window.geometry().loc;
        let area = managed.outer().merge(Area::new(corner + own.loc, own.size));
        let size: Size<i32, Physical> = area.size.to_physical_precise_ceil(scale);
        let buffer = size.to_logical(1).to_buffer(1, Transform::Normal);
        let mut texture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, buffer)?;
        let at = managed.area.loc - area.loc;
        let parts = whole_window(renderer, managed, at, scale, 1.0)?;
        {
            let mut target = renderer.bind(&mut texture)?;
            let mut tracker = OutputDamageTracker::new(size, scale, Transform::Normal);
            tracker.render_output(renderer, &mut target, 0, &parts, [0.0; 4])?;
        }
        // One that leaves in the middle of another movement goes on from there.
        let (shown, _) = managed.shown(now);
        let real = Shown {
            area: area.to_f64(),
            solid: managed.solid,
        };
        let from = Shown {
            area: shown.with_edge(managed.outer(), area),
            solid: shown.solid,
        };
        Ok(Self {
            id: Id::new(),
            texture,
            area,
            real,
            motion: Motion::close(now, from),
        })
    }

    /// `None` when it has left.
    pub fn element(
        &self,
        renderer: &GlesRenderer,
        screen: Point<i32, Logical>,
        scale: f64,
        now: Instant,
    ) -> Option<Elements> {
        let shown = self.motion.at(now, self.real)?;
        let corner = (shown.area.loc - screen.to_f64()).to_physical(scale);
        let element = TextureRenderElement::from_static_texture(
            self.id.clone(),
            renderer.context_id(),
            corner,
            self.texture.clone(),
            1,
            Transform::Normal,
            Some(shown.solid),
            None,
            Some(self.area.size),
            None,
            Kind::Unspecified,
        );
        let factor = Scale::from((
            shown.area.size.w / f64::from(self.area.size.w.max(1)),
            shown.area.size.h / f64::from(self.area.size.h.max(1)),
        ));
        let origin = corner.to_i32_round();
        let small = RescaleRenderElement::from_element(Part::Last(element), origin, factor);
        Some(Elements::Small(small))
    }

    pub fn moves(&self, now: Instant) -> bool {
        self.motion.at(now, self.real).is_some()
    }
}

impl State {
    /// Keeps the last picture of a window, right before its app takes it away.
    pub fn farewell(&mut self, index: usize) {
        let managed = &self.windows[index];
        let seen = managed.placed && !managed.minimized && !managed.away;
        let monitor = self.monitor_of(managed.area).filter(|_| {
            // Otherwise nobody would see it.
            seen && managed.role == Role::App
                && motion::on()
                && self.locked.is_none()
                && !self.keeper.dark
        });
        let Some(monitor) = monitor else {
            return;
        };
        let scale = self.monitors[monitor].scale();
        let managed = &mut self.windows[index];
        match Closing::new(self.screen.renderer(), managed, scale, Instant::now()) {
            Ok(closing) => self.closing.push(closing),
            Err(error) => eprintln!("A closed window has no last picture: {error}"),
        }
    }

    /// Takes a window off the list, and lets it leave the screen softly.
    pub fn remove(&mut self, index: usize) {
        self.farewell(index);
        let mut managed = self.windows.remove(index);
        managed.unlist();
        if self.is_active(&managed.window) {
            self.focus_next();
        }
        self.dirty = true;
    }
}
