//! One window with everything the window manager knows about it.

use std::time::Instant;

use smithay::{
    backend::renderer::element::solid::SolidColorBuffer,
    desktop::Window,
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel,
    utils::{IsAlive, Logical, Point, Size},
    wayland::{
        compositor::with_states,
        shell::xdg::{SurfaceCachedState, XdgToplevelSurfaceData},
    },
};

use crate::{
    frame::{Frame, Look},
    layout::{self, Area, Edges, Limits},
    layouts::Command,
    list::Line,
    messages::{Manner, Role, Side},
    motion::{Motion, Shown},
    places::Places,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    Maximized,
    Fullscreen,
}

/// The place an app was asked to fill, until it has drawn itself there.
#[derive(Clone, Copy, Debug)]
pub struct Goal {
    pub area: Area,
    pub edges: Edges,
    /// Its look before, when it moves there by itself.
    pub from: Option<Shown>,
}

/// The clothes of a window that belongs to the shell itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dress {
    pub role: Role,
    pub area: Option<Area>,
    pub reserve: i32,
    pub edge: Side,
}

pub struct Managed {
    pub window: Window,
    /// The contents on the screen.
    pub area: Area,
    /// Whether we draw the header.
    pub framed: bool,
    pub frame: Frame,
    pub mode: Mode,
    /// Where it returns to from being maximized.
    pub before: Option<Area>,
    pub minimized: bool,
    /// It is on a workspace that is not shown.
    pub away: bool,
    /// `None` is on all workspaces.
    pub workspace: Option<usize>,
    pub on_top: bool,
    /// The part of the screen that it was put into.
    pub part: Option<Command>,
    /// How it opens, until it has, and whether that is a rule for its app.
    pub manner: Option<(Manner, bool)>,
    /// How much of it can be seen, 1 for all.
    pub solid: f32,
    pub role: Role,
    pub motion: Option<Motion>,
    /// Where it was with other displays.
    pub places: Places,
    /// The windows beside it that come to the front with it.
    pub group: Option<u64>,
    /// Its button in the taskbar, where it goes when it is minimized.
    pub button: Option<Area>,
    /// The live pictures of other windows on this one.
    pub pictures: Vec<(u64, Area)>,
    /// Units that a bar keeps free at its edge of the screen.
    pub reserve: i32,
    pub edge: Side,
    /// The parts that take clicks, counted from its corner. `None` is all of it.
    pub parts: Option<Vec<Area>>,
    pub pid: u32,
    /// The app does not answer any more.
    pub stuck: bool,
    pub goal: Option<Goal>,
    /// It has drawn something and has a place.
    pub placed: bool,
    /// The first answer to the app is on its way.
    pub started: bool,
    /// Left, right and lower line.
    pub border: [SolidColorBuffer; 3],
    /// Names the window in the lists of taskbars.
    pub id: u64,
    pub lines: Vec<Line>,
}

impl Managed {
    pub fn new(window: Window, framed: bool, id: u64) -> Self {
        Self {
            window,
            area: Area::default(),
            framed,
            frame: Frame::new(),
            mode: Mode::Normal,
            before: None,
            places: Places::default(),
            group: None,
            minimized: false,
            away: false,
            workspace: None,
            on_top: false,
            part: None,
            manner: None,
            solid: 1.0,
            role: Role::App,
            motion: None,
            button: None,
            pictures: Vec::new(),
            reserve: 0,
            edge: Side::default(),
            parts: None,
            pid: 0,
            stuck: false,
            goal: None,
            placed: false,
            started: false,
            border: Default::default(),
            id,
            lines: Vec::new(),
        }
    }

    /// Lets what is behind it shine through.
    pub fn see_through(&mut self, percent: u8) {
        // Nobody finds a window again that cannot be seen at all.
        self.solid = f32::from(percent.clamp(20, 100)) / 100.0;
    }

    pub fn visible(&self) -> bool {
        self.placed && !self.minimized && !self.away && self.window.alive()
    }

    /// Whether the header is on the screen right now.
    pub fn header(&self) -> bool {
        self.framed && self.role == Role::App && self.mode != Mode::Fullscreen
    }

    /// Whether it has a place on its workspace.
    pub fn in_use(&self) -> bool {
        self.placed && !self.minimized
    }

    /// Whether fingers hold it on its way.
    pub fn held(&self) -> bool {
        self.motion.is_some_and(|motion| motion.held_still())
    }

    /// Its look when nothing moves.
    pub fn real(&self) -> Shown {
        Shown {
            area: self.outer().to_f64(),
            solid: self.solid,
        }
    }

    /// Its look on the screen right now, and whether it is still moving.
    pub fn shown(&self, now: Instant) -> (Shown, bool) {
        let real = self.real();
        let moving = self.motion.and_then(|motion| motion.at(now, real));
        (moving.unwrap_or(real), moving.is_some())
    }

    /// Whether it is drawn: also on its way out.
    pub fn drawable(&self, now: Instant) -> bool {
        let leaving = || self.motion.is_some_and(|motion| motion.leaves()) && self.shown(now).1;
        self.visible() || self.placed && self.window.alive() && leaving()
    }

    /// Whether its next picture is another one without anybody doing anything.
    pub fn goes_on(&self, now: Instant) -> bool {
        self.shown(now).1 && !self.held()
    }

    /// Whether it is on its way to or from another workspace.
    pub fn slides(&self, now: Instant) -> bool {
        self.motion.is_some_and(|motion| motion.slides()) && self.shown(now).1
    }

    /// Whether this place on the desktop belongs to the window.
    pub fn takes(&self, at: Point<f64, Logical>) -> bool {
        let at = at - self.area.loc.to_f64();
        let inside = |parts: &Vec<Area>| parts.iter().any(|part| part.to_f64().contains(at));
        self.role != Role::Glance && self.parts.as_ref().is_none_or(inside)
    }

    /// Its place together with the header.
    pub fn outer(&self) -> Area {
        self.outer_of(self.area)
    }

    pub fn outer_of(&self, area: Area) -> Area {
        if self.header() {
            layout::outer(area)
        } else {
            area
        }
    }

    /// The room for the contents when the window fills `area`.
    pub fn fill(&self, area: Area) -> Area {
        if self.header() {
            layout::contents(area)
        } else {
            area
        }
    }

    /// The name in the header and the name of the app.
    pub fn names(&self) -> (String, String) {
        if let Some(surface) = self.window.x11_surface() {
            return (surface.title(), surface.class());
        }
        let Some(toplevel) = self.window.toplevel() else {
            return Default::default();
        };
        with_states(toplevel.wl_surface(), |states| {
            let Some(data) = states.data_map.get::<XdgToplevelSurfaceData>() else {
                return Default::default();
            };
            let data = data.lock().unwrap_or_else(|broken| broken.into_inner());
            (
                data.title.clone().unwrap_or_default(),
                data.app_id.clone().unwrap_or_default(),
            )
        })
    }

    pub fn look(&self, active: bool, scale: f32) -> Look {
        let (title, app) = self.names();
        let name = if title.trim().is_empty() {
            app.clone()
        } else {
            title
        };
        let name = if self.stuck {
            format!("{name} (does not answer)")
        } else {
            name
        };
        Look {
            name,
            app,
            width: self.area.size.w,
            maximized: self.mode == Mode::Maximized,
            active,
            scale,
        }
    }

    pub fn limits(&self) -> Limits {
        if let Some(surface) = self.window.x11_surface() {
            return Limits {
                min: surface.min_size().unwrap_or_default(),
                max: surface.max_size().unwrap_or_default(),
            };
        }
        let Some(toplevel) = self.window.toplevel() else {
            return Limits::default();
        };
        with_states(toplevel.wl_surface(), |states| {
            let mut cached = states.cached_state.get::<SurfaceCachedState>();
            let now = cached.current();
            Limits {
                min: now.min_size,
                max: now.max_size,
            }
        })
    }

    /// Asks the app for this size and tells it how it is shown.
    pub fn ask(&mut self, area: Area, edges: Edges, resizing: bool) {
        let from = (!resizing && self.placed).then(|| self.shown(Instant::now()).0);
        self.goal = Some(Goal { area, edges, from });
        if let Some(surface) = self.window.x11_surface() {
            let _ = surface.set_maximized(self.mode == Mode::Maximized);
            let _ = surface.set_fullscreen(self.mode == Mode::Fullscreen);
            if surface.configure(area).is_ok() {
                self.area.loc = area.loc;
            }
        }
        if let Some(toplevel) = self.window.toplevel() {
            let mode = self.mode;
            toplevel.with_pending_state(|state| {
                state.size = Some(area.size);
                let mut set = |name, on| {
                    if on {
                        state.states.set(name);
                    } else {
                        state.states.unset(name);
                    }
                };
                set(xdg_toplevel::State::Resizing, resizing);
                set(xdg_toplevel::State::Maximized, mode == Mode::Maximized);
                set(xdg_toplevel::State::Fullscreen, mode == Mode::Fullscreen);
            });
            toplevel.send_pending_configure();
        }
        if self.placed && !resizing && area.size == self.area.size {
            // The app has nothing new to draw, so nothing would move the window.
            self.drawn(area.size);
        }
    }

    /// Moves the window without a new size.
    pub fn move_to(&mut self, loc: Point<i32, Logical>) {
        self.area.loc = loc;
        if let Some(goal) = &mut self.goal {
            goal.area.loc = loc;
        }
        if let Some(surface) = self.window.x11_surface() {
            let _ = surface.configure(self.area);
        }
    }

    /// Takes over the size the app has drawn. Returns whether anything moved.
    pub fn drawn(&mut self, size: Size<i32, Logical>) -> bool {
        let old = self.area;
        self.area = match self.goal {
            Some(goal) => layout::place(goal.area, goal.edges, size),
            None => Area::new(self.area.loc, size),
        };
        if self.area != old
            && let Some(from) = self.goal.as_mut().and_then(|goal| goal.from.take())
        {
            self.motion = Some(Motion::go(Instant::now(), from));
        }
        if self.goal.is_some_and(|goal| goal.area.size == size) {
            self.goal = None;
        }
        self.area != old
    }

    pub fn close(&self) {
        if let Some(toplevel) = self.window.toplevel() {
            toplevel.send_close();
        }
        if let Some(surface) = self.window.x11_surface() {
            let _ = surface.close();
        }
    }
}
