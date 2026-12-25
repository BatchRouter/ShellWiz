//! The displays as they are now: which are plugged in, trying another layout,
//! and the windows that wait for their display to come back.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use smithay::utils::{Logical, Point};

use crate::{
    arrange::{self, Known, Memory},
    layout,
    messages::{Arranged, Display, News, Refused, Role},
    screen::Screen,
    state::State,
    windows::Mode,
};

/// A layout that shows nothing is gone after this long.
const TRIAL: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Displays {
    pub known: Vec<Known>,
    now: Vec<Arranged>,
    memory: Memory,
    /// `None` when nothing is kept.
    file: Option<PathBuf>,
    trial: Option<Trial>,
    /// For all displays that have no layout yet.
    pub scale: Option<f64>,
    lid_closed: bool,
    /// Goes up with every change.
    pub version: u64,
}

struct Trial {
    until: Instant,
    before: Vec<Arranged>,
}

/// Where a window was, on a display that is gone.
#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    display: String,
    /// Counted from the corner of that display.
    at: Point<i32, Logical>,
    /// The place it got instead. A window that was moved since then stays.
    moved_to: Point<i32, Logical>,
}

/// Where a window is on its display, while the displays move.
struct Stood {
    window: u64,
    display: String,
    at: Point<i32, Logical>,
}

/// `$XDG_CONFIG_HOME`, or `~/.config`.
fn settings() -> Option<PathBuf> {
    let folder = |name| std::env::var_os(name).map(PathBuf::from);
    folder("XDG_CONFIG_HOME")
        .filter(|path| path.is_absolute())
        .or_else(|| Some(folder("HOME")?.join(".config")))
}

impl Displays {
    /// Without a closed laptop's own display, when there is another one.
    fn open_ones(&self, layout: Vec<Arranged>) -> Vec<Arranged> {
        if !self.lid_closed {
            return layout;
        }
        let builtin = |name: &str| {
            let mut known = self.known.iter();
            known.any(|known| known.name == name && known.builtin)
        };
        let left = arrange::without(&layout, builtin);
        if left.is_empty() { layout } else { left }
    }

    fn chosen(&self) -> Vec<Arranged> {
        let kept = self.memory.find(&self.known);
        self.open_ones(kept.unwrap_or_else(|| arrange::first(&self.known, self.scale)))
    }

    /// When the layout that is tried ends.
    pub fn due(&self) -> Option<Instant> {
        self.trial.as_ref().map(|trial| trial.until)
    }

    pub fn news(&self) -> News {
        let all = self.known.iter().map(|known| Display {
            name: known.name.clone(),
            maker: known.maker.clone(),
            model: known.model.clone(),
            serial: known.serial.clone(),
            builtin: known.builtin,
            shapes: known.shapes.clone(),
            preferred: known.preferred,
            now: self.now.iter().find(|now| now.name == known.name).cloned(),
        });
        News::Displays {
            all: all.collect(),
            trial: self.trial.is_some(),
        }
    }
}

impl State {
    /// Real displays keep their layouts in a file.
    pub fn remember_displays(&mut self) {
        let file = settings().map(|folder| folder.join("ShellWiz").join("displays.json"));
        self.displays.memory = file.as_deref().map(Memory::read).unwrap_or_default();
        self.displays.file = file;
    }

    /// Something was plugged in or out.
    pub fn plugged(&mut self, mut known: Vec<Known>) {
        arrange::name_them(&mut known);
        if known == self.displays.known {
            return;
        }
        self.displays.known = known;
        self.displays.trial = None;
        let _ = self.arrange(&self.displays.chosen());
    }

    /// The lid of a laptop.
    pub fn close_lid(&mut self, closed: bool) {
        if self.displays.lid_closed == closed {
            return;
        }
        self.displays.lid_closed = closed;
        let chosen = self.displays.chosen();
        if chosen != self.displays.now {
            self.displays.trial = None;
            let _ = self.arrange(&chosen);
        }
    }

    /// Shows another layout, until it is kept or the time is over.
    pub fn try_displays(&mut self, on: &[Arranged]) -> Result<(), Refused> {
        let wanted = arrange::check(on, &self.displays.known)?;
        if wanted == self.displays.now {
            return Ok(());
        }
        let trial = self.displays.trial.take();
        let before = trial.map_or_else(|| self.displays.now.clone(), |trial| trial.before);
        if self.arrange(&wanted).is_err() {
            let _ = self.arrange(&before);
            return Err(Refused::Card);
        }
        if wanted != before {
            let until = Instant::now() + TRIAL;
            self.displays.trial = Some(Trial { until, before });
        }
        Ok(())
    }

    pub fn keep_displays(&mut self, on: bool) {
        let Some(trial) = self.displays.trial.take() else {
            return;
        };
        self.displays.version += 1;
        if !on {
            let _ = self.arrange(&trial.before);
            return;
        }
        let Self { displays, .. } = self;
        displays.memory.keep(&displays.known, &displays.now);
        if let Some(file) = &displays.file
            && let Err(error) = displays.memory.write(file)
        {
            eprintln!("The displays are not kept for the next time: {error}");
        }
    }

    pub fn update_displays(&mut self) {
        if self.displays.due().is_some_and(|due| due <= Instant::now()) {
            self.keep_displays(false);
        }
    }

    /// Sets all displays up like this. Those that do not work stay off.
    fn arrange(&mut self, wanted: &[Arranged]) -> Result<(), ()> {
        let stood = self.stood();
        let find = |name: &str| wanted.iter().position(|one| one.name == name);
        for index in (0..self.monitors.len()).rev() {
            if find(&self.monitors[index].output.name()).is_none() {
                self.remove_monitor(index);
            }
        }
        let mut result = Ok(());
        for one in wanted {
            if let Err(error) = self.set_up(one) {
                eprintln!("The display {} does not work like this: {error}", one.name);
                result = Err(());
            }
        }
        self.monitors
            .sort_by_key(|monitor| find(&monitor.output.name()));
        for monitor in &mut self.monitors {
            let name = monitor.output.name();
            if let Some(index) = find(&name) {
                let [x, y] = wanted[index].at;
                monitor.put((x, y).into());
            }
            let mut known = self.displays.known.iter();
            let known = known.find(|known| known.name == name);
            monitor.id = known.map(|known| known.id.clone());
        }
        let works = |one: &&Arranged| {
            let mut monitors = self.monitors.iter();
            monitors.any(|monitor| monitor.output.name() == one.name)
        };
        self.displays.now = wanted.iter().filter(works).cloned().collect();
        self.displays.version += 1;
        self.pointer = layout::within(&self.areas(), self.pointer);
        self.move_along(stood);
        self.fit_lock();
        self.dirty = true;
        result
    }

    fn set_up(&mut self, one: &Arranged) -> Result<(), Box<dyn std::error::Error>> {
        if let Screen::Window(_) = self.screen
            && one.turn != 0
        {
            return Err("a window cannot be turned".into());
        }
        let monitors = self.monitors.iter();
        let known = monitors
            .enumerate()
            .find(|(_, monitor)| monitor.output.name() == one.name);
        match known.map(|(index, _)| index) {
            Some(index) => self.change_monitor(index, one),
            None => self.add_monitor(one),
        }
    }

    fn stood(&self) -> Vec<Stood> {
        let apps = self
            .windows
            .iter()
            .filter(|managed| managed.placed && managed.role == Role::App);
        let stood = apps.filter_map(|managed| {
            let Some(monitor) = self.monitor_of(managed.area) else {
                let home = managed.home.as_ref()?;
                return Some(Stood {
                    window: managed.id,
                    display: home.display.clone(),
                    at: home.at,
                });
            };
            Some(Stood {
                window: managed.id,
                display: self.monitors[monitor].id.clone()?,
                at: managed.area.loc - self.monitors[monitor].area.loc,
            })
        });
        stood.collect()
    }

    /// Windows stay where they were on their display. Without it they go to
    /// the first one, and return as soon as it is back.
    fn move_along(&mut self, stood: Vec<Stood>) {
        if self.monitors.is_empty() {
            // They all wait. Their places are still those of the last display.
            for Stood {
                window,
                display,
                at,
            } in stood
            {
                if let Some(managed) = self.windows.iter_mut().find(|other| other.id == window)
                    && managed.home.is_none()
                {
                    let moved_to = managed.area.loc;
                    managed.home = Some(Home {
                        display,
                        at,
                        moved_to,
                    });
                }
            }
            return;
        }
        let place = |id: &str| {
            let mut monitors = self.monitors.iter();
            monitors.position(|monitor| monitor.id.as_deref() == Some(id))
        };
        let mut moves = Vec::new();
        for Stood {
            window,
            display,
            at,
        } in stood
        {
            let Some(index) = self.windows.iter().position(|other| other.id == window) else {
                continue;
            };
            let managed = &self.windows[index];
            let home = managed
                .home
                .clone()
                .filter(|home| managed.mode != Mode::Normal || home.moved_to == managed.area.loc);
            let back = home
                .as_ref()
                .and_then(|home| Some((place(&home.display)?, home.at)));
            let (monitor, at, home) = match (back, place(&display)) {
                (Some((monitor, at)), _) => (monitor, at, None),
                (None, Some(monitor)) => (monitor, at, home),
                (None, None) => {
                    let moved_to = Point::default();
                    let new = Home {
                        display,
                        at,
                        moved_to,
                    };
                    (0, at, home.or(Some(new)))
                }
            };
            moves.push((index, monitor, at, home));
        }
        for (index, monitor, at, home) in &moves {
            let area = self.monitors[*monitor].area;
            let managed = &mut self.windows[*index];
            let by = area.loc + *at - managed.area.loc;
            if let Some(before) = &mut managed.before {
                before.loc += by;
            }
            managed.home.clone_from(home);
            if managed.mode == Mode::Normal {
                managed.move_to(area.loc + *at);
            } else {
                // The middle of it says which display it fills.
                managed.area = area;
            }
        }
        self.refit();
        for (index, ..) in moves {
            let managed = &mut self.windows[index];
            if let Some(home) = &mut managed.home {
                home.moved_to = managed.area.loc;
            }
        }
    }
}
