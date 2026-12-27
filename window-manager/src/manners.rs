//! How a window opens that somebody has given a place: because of a rule for
//! its app, or because it belongs to a saved set of windows.

use std::time::{Duration, Instant};

use smithay::utils::{Logical, Size};

use crate::{
    layout::{self, Area, Edges},
    link,
    messages::{Manner, Role},
    motion::Motion,
    snap,
    state::State,
    windows::{Managed, Mode},
};

/// An app that needs longer than this to open a window is not waited for.
const LONGEST: Duration = Duration::from_secs(60);
/// A window that would hide another one of its app opens this much beside it.
const STEP: i32 = 32;

#[derive(Default)]
pub struct Manners {
    /// For every window of these apps.
    pub apps: Vec<(String, Manner)>,
    /// For the next window of an app only.
    expected: Vec<(Instant, String, Manner)>,
}

impl Manners {
    pub fn expect(&mut self, app: String, manner: Manner, now: Instant) {
        self.expected.push((now, app, manner));
    }

    /// The manner of a new window with these names, and whether it is a rule.
    fn take(&mut self, names: &[String], now: Instant) -> Option<(Manner, bool)> {
        let same = |app: &str| {
            let mut names = names.iter();
            !app.is_empty() && names.any(|name| name.eq_ignore_ascii_case(app))
        };
        self.expected
            .retain(|(since, ..)| now.duration_since(*since) < LONGEST);
        if let Some(at) = self.expected.iter().position(|(_, app, _)| same(app)) {
            return Some((self.expected.remove(at).2, false));
        }
        let mut apps = self.apps.iter();
        apps.find(|(app, _)| same(app))
            .map(|(_, manner)| (manner.clone(), true))
    }
}

/// The place beside all of `taken`, as long as there is one.
fn beside(mut area: Area, taken: &[Area], free: Area) -> Area {
    for _ in 0..taken.len() {
        if !taken.iter().any(|other| other.loc == area.loc) {
            break;
        }
        area.loc += (STEP, STEP).into();
        area = layout::inside(area, free);
    }
    area
}

fn size_of(managed: &Managed) -> Size<i32, Logical> {
    managed.window.geometry().size
}

impl State {
    /// Looks for the manner of a window before it is drawn, so that the app
    /// can begin with the right size.
    pub fn prepare(&mut self, index: usize) {
        let managed = &self.windows[index];
        let title = managed.names().0;
        let own = self.has_dress(managed.pid, title);
        if own || self.above_of(index).is_some() {
            return;
        }
        let mut names = vec![managed.names().1];
        names.extend(managed.window.x11_surface().map(|own| own.instance()));
        let Some((manner, rule)) = self.manners.take(&names, Instant::now()) else {
            return;
        };
        let most = self.workspaces - 1;
        let managed = &mut self.windows[index];
        if manner.everywhere {
            managed.workspace = None;
        } else if let Some(number) = manner.workspace {
            managed.workspace = Some(number.min(most));
        }
        managed.on_top |= manner.on_top;
        if let Some(percent) = manner.solid {
            managed.see_through(percent);
        }
        if manner.maximized && managed.mode == Mode::Normal {
            managed.mode = Mode::Maximized;
        }
        managed.minimized = manner.minimized;
        managed.manner = Some((manner, rule));
    }

    /// Gives a new window its place once its size is known.
    pub fn place(&mut self, index: usize, size: Size<i32, Logical>) {
        self.put_on(index);
        if self.windows[index].role != Role::App {
            self.show_part(index, size);
            return;
        }
        if self.windows[index].manner.is_none() {
            // Old X11 apps get here without having asked for a size.
            self.prepare(index);
        }
        let manner = self.windows[index].manner.take();
        let (manner, rule) = manner.unwrap_or_default();
        let monitor = self
            .display_of(&manner)
            .or_else(|| self.monitor_at(self.pointer));
        let free = self.free(monitor);
        let large = self.windows[index].mode != Mode::Normal;
        // A large one opens large and has no other size to return to yet.
        let size = if large {
            (free.size.w * 2 / 3, free.size.h * 2 / 3).into()
        } else {
            size
        };
        let usual = Area::new(self.opens_at(index, free, size), size);
        let mut given = self.given(index, &manner, monitor);
        if rule && manner.part.is_none() {
            // A second window of the app must not hide the first.
            given = given.map(|area| self.beside_others(index, area, free));
        }
        let area = given.unwrap_or(usual);
        let managed = &mut self.windows[index];
        // Its middle says which display it is on.
        managed.area = area;
        if large {
            managed.placed = true;
            managed.before = Some(area);
            self.show_as(index, self.windows[index].mode);
            let size = size_of(&self.windows[index]);
            self.windows[index].drawn(size);
        } else {
            managed.part = manner.part;
            managed.before = manner.part.map(|_| usual);
            if given.is_some() || managed.window.x11_surface().is_some() {
                managed.ask(area, Edges::default(), false);
                managed.drawn(size);
            }
            managed.placed = true;
        }
        let managed = &mut self.windows[index];
        managed.away = managed
            .workspace
            .is_some_and(|number| number != self.workspace);
        if managed.away || managed.minimized {
            // It waits where it belongs, and nobody is taken there.
            self.dirty = true;
            return;
        }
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

    /// Gives an open window this manner, above all other windows.
    pub fn settle(&mut self, index: usize, manner: &Manner) {
        self.part_ways(index);
        let mut managed = self.windows.remove(index);
        if let (Some(surface), Some(xwm)) = (managed.window.x11_surface(), &mut self.xwm) {
            let _ = xwm.raise_window(surface);
        }
        managed.on_top = manner.on_top;
        managed.see_through(manner.solid.unwrap_or(100));
        if manner.everywhere {
            managed.workspace = None;
        } else if let Some(number) = manner.workspace {
            managed.workspace = Some(number.min(self.workspaces - 1));
        }
        if managed.minimized && !manner.minimized {
            managed.minimized = false;
            managed.motion = Some(Motion::out_of(Instant::now(), self.button_of(&managed)));
        }
        self.windows.push(managed);
        let index = self.windows.len() - 1;
        let monitor = self
            .display_of(manner)
            .or_else(|| self.monitor_of(self.windows[index].area));
        let given = self.given(index, manner, monitor);
        if manner.maximized {
            // It is made large on the display that it is on.
            let there = self.free(monitor);
            if self.monitor_of(self.windows[index].area) != monitor {
                self.windows[index].move_to(there.loc);
            }
            self.show_as(index, Mode::Maximized);
        } else if let Some(area) = given {
            let area = self.windows[index].outer_of(area);
            self.snap(index, area);
            let managed = &mut self.windows[index];
            managed.part = manner.part;
            if manner.part.is_none() {
                managed.before = None;
            }
        }
        if manner.minimized && !self.windows[index].minimized {
            self.minimize(index);
        }
        self.show_workspace(self.workspace);
    }

    /// The display that a manner names, while it is on.
    pub fn display_of(&self, manner: &Manner) -> Option<usize> {
        let name = manner.display.as_ref()?;
        let mut monitors = self.monitors.iter();
        monitors.position(|monitor| monitor.output.name() == *name)
    }

    /// The room for the contents that a manner gives a window.
    pub fn given(&self, index: usize, manner: &Manner, monitor: Option<usize>) -> Option<Area> {
        let managed = &self.windows[index];
        let free = self.free(monitor);
        if let Some(area) = manner.part.and_then(|part| snap::place(part, free)) {
            return Some(managed.fill(area));
        }
        let mut area = link::area(manner.area?)?;
        area.loc += self.whole(monitor).loc;
        let area = layout::inside(area, free);
        Some(managed.fill(area))
    }

    fn beside_others(&self, index: usize, area: Area, free: Area) -> Area {
        let managed = &self.windows[index];
        let app = managed.names().1;
        let others = self
            .windows
            .iter()
            .filter(|other| other.id != managed.id && other.visible() && other.role == Role::App);
        let taken: Vec<_> = others
            .filter(|other| other.names().1 == app)
            .map(|other| other.outer())
            .collect();
        managed.fill(beside(managed.outer_of(area), &taken, free))
    }

    /// The size that a new window should begin with, if it has a manner.
    pub fn first_size(&self, index: usize) -> Option<Size<i32, Logical>> {
        let (manner, _) = self.windows[index].manner.as_ref()?;
        let monitor = self
            .display_of(manner)
            .or_else(|| self.monitor_at(self.pointer));
        Some(self.given(index, manner, monitor)?.size)
    }

    /// The window that a dialog belongs to.
    pub fn above_of(&self, index: usize) -> Option<usize> {
        let window = &self.windows[index].window;
        if let Some(surface) = window.x11_surface() {
            let owner = surface.is_transient_for()?;
            return self.windows.iter().position(|other| {
                let other = other.window.x11_surface();
                other.is_some_and(|other| other.window_id() == owner)
            });
        }
        self.find_surface(&window.toplevel()?.parent()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(workspace: usize) -> Manner {
        Manner {
            workspace: Some(workspace),
            ..Manner::default()
        }
    }

    #[test]
    fn an_expected_window_goes_before_the_rule_and_only_once() {
        let mut manners = Manners {
            apps: vec![("org.made.Up".into(), on(1))],
            ..Manners::default()
        };
        let now = Instant::now();
        let names = ["org.made.up".to_owned(), String::new()];
        manners.expect("org.made.Up".into(), on(2), now);
        manners.expect("org.made.Up".into(), on(3), now);
        assert_eq!(manners.take(&names, now), Some((on(2), false)));
        assert_eq!(manners.take(&names, now), Some((on(3), false)));
        assert_eq!(manners.take(&names, now), Some((on(1), true)));
        manners.expect("org.made.Up".into(), on(2), now);
        assert_eq!(manners.take(&names, now + LONGEST), Some((on(1), true)));
        assert_eq!(manners.take(&["other".into()], now), None);
        // An app without a name has no rule, whatever the rules say.
        manners.apps.push((String::new(), on(4)));
        assert_eq!(manners.take(&[String::new()], now), None);
    }

    #[test]
    fn a_second_window_opens_beside_the_first() {
        let free = Area::new((0, 0).into(), (1000, 800).into());
        let area = Area::new((100, 100).into(), (400, 300).into());
        assert_eq!(beside(area, &[], free), area);
        let second = Area::new((132, 132).into(), area.size);
        assert_eq!(beside(area, &[area], free), second);
        let third = Area::new((164, 164).into(), area.size);
        assert_eq!(beside(area, &[area, second], free), third);
        // Without any room left it stays on the screen.
        let corner = Area::new((600, 500).into(), area.size);
        assert_eq!(beside(corner, &[corner], free), corner);
    }
}
