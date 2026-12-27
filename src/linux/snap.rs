//! Snaps the app window that was used last.
pub use crate::layouts::Command;
use crate::{
    layouts::{Bounds, Manner},
    window::Op,
    window_sets, wm,
};
use eframe::egui;
pub use wm::Place;

/// Our own window manager puts new windows in their places itself, before
/// anybody sees them. Returns whether it does.
pub fn keep_rules(rules: &[window_sets::Rule]) -> bool {
    let Some(ours) = wm::ours::get() else {
        return false;
    };
    let rules = rules.iter();
    let apps = rules.map(|rule| (rule.app.clone(), rule.manner.clone()));
    let ask = wm::ours::Ask::Manners {
        apps: apps.collect(),
    };
    if let Err(error) = ours.ask(&ask) {
        crate::log(&error);
    }
    true
}

/// The same for the next window of one app.
pub fn expect(app: &str, manner: &Manner) -> bool {
    let (app, manner) = (app.to_owned(), manner.clone());
    let expect = |ours: &wm::ours::Ours| ours.ask(&wm::ours::Ask::Expect { app, manner });
    wm::ours::get().is_some_and(|ours| expect(ours).is_ok())
}

#[derive(Default)]
pub struct Snap {
    recent: isize,
}

impl Snap {
    /// The app window that a snap command would move.
    pub fn target(&self) -> Result<isize, String> {
        if self.recent == 0 {
            Err("Activate an app window before using Snap.".into())
        } else {
            Ok(self.recent)
        }
    }

    pub fn command(&mut self, command: Command) -> Result<(), String> {
        wm::get().snap(self.target()?, command)
    }

    /// The free part of the display that a window is on. A window of another
    /// workspace has none.
    pub fn free_around(&self, id: isize, _pid: u32) -> Option<Bounds> {
        let windows = wm::get();
        let now = windows.workspaces().0;
        let window = windows
            .windows()
            .into_iter()
            .find(|window| window.id == id)?;
        let here = window.workspace.is_none_or(|on| on == now);
        here.then(|| windows.free_around(id)).flatten()
    }

    pub fn place_of(&self, id: isize, _pid: u32) -> Option<Place> {
        wm::get().place_of(id)
    }

    pub fn fill(&self, id: isize, _pid: u32, area: Bounds) -> Result<(), String> {
        let maximized = false;
        wm::get().put(id, Place { area, maximized })
    }

    pub fn put_back(&self, id: isize, _pid: u32, place: Place) -> Result<(), String> {
        wm::get().put(id, place)
    }

    /// All windows, from the lowest to the one on top.
    pub fn stack(&self) -> Vec<isize> {
        wm::get().stack()
    }

    /// How this window would open again. Dialogs belong to another one.
    pub fn manner_of(&self, id: isize, _pid: u32) -> Option<Manner> {
        let windows = wm::get();
        let mut all = windows.windows().into_iter();
        let window = all.find(|window| window.id == id && !window.dialog)?;
        let place = windows.place_of(id)?;
        let screens = window_sets::screens();
        let mut manner = window_sets::manner(place.area, windows.free_around(id), &screens);
        if place.maximized {
            (manner.maximized, manner.area, manner.part) = (true, None, None);
        }
        manner.minimized = window.minimized;
        if windows.workspaces().1 > 1 {
            manner.workspace = window.workspace;
            manner.everywhere = window.workspace.is_none();
        }
        if let Some(state) = wm::ours::get().and_then(|ours| ours.menu_state(id)) {
            manner.on_top = state.on_top;
            manner.solid = (state.solid < 100).then_some(state.solid);
        }
        Some(manner)
    }

    /// Puts an open window where it belongs.
    pub fn settle(&self, id: isize, _pid: u32, manner: &Manner) -> Result<(), String> {
        if let Some(ours) = wm::ours::get() {
            let (id, manner) = (id as u64, manner.clone());
            return ours.ask(&wm::ours::Ask::Settle { id, manner });
        }
        let windows = wm::get();
        let mut all = windows.windows().into_iter();
        let window = all.find(|window| window.id == id);
        let window = window.ok_or("The window is no longer available.")?;
        if window.minimized && !manner.minimized {
            windows.apply(Op::Restore, id)?;
        }
        if manner.everywhere || manner.workspace.is_some() {
            windows.move_to(id, manner.workspace)?;
        }
        let place = windows.place_of(id).ok_or("The window has no place yet.")?;
        let (free, screens) = (windows.free_around(id), window_sets::screens());
        if let Some(area) = window_sets::target(manner, place.area, free, &screens) {
            let maximized = false;
            windows.put(id, Place { area, maximized })?;
        }
        if manner.maximized {
            windows.put(
                id,
                Place {
                    maximized: true,
                    ..place
                },
            )?;
        }
        if manner.minimized && !window.minimized {
            windows.apply(Op::Minimize, id)?;
        }
        Ok(())
    }

    /// Makes sure that there are so many workspaces.
    pub fn have_workspaces(&self, count: usize) -> Result<(), String> {
        let windows = wm::get();
        if windows.workspaces().1 >= count {
            return Ok(());
        }
        windows.set_workspaces(count)
    }

    /// Remembers the active app window, because the picker takes the focus.
    /// The window manager has its own snapping for title bar drags.
    pub fn update(&mut self, _ctx: &egui::Context, _auto_drag: bool) -> Option<String> {
        let active = wm::get().active();
        if active != 0 && !crate::native::shared_bar(active) {
            self.recent = active;
        }
        None
    }
}
