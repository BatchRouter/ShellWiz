//! Everything that is open, as the shell is told.

use crate::{
    layout,
    link::bounds,
    messages::{Desk, Role, Screen, Window},
    protocols::Locked,
    state::State,
    windows::{Managed, Mode},
};

impl State {
    pub fn desk(&self) -> Desk {
        let all = self.windows.iter().enumerate();
        let apps = all.filter(|(_, managed)| managed.placed && managed.role == Role::App);
        let apps = apps.map(|(index, managed)| Window {
            dialog: self.above_of(index).is_some(),
            takes_text: self.takes_text(managed),
            ..managed.about()
        });
        let active = self
            .windows
            .iter()
            .find(|managed| self.is_active(&managed.window));
        let screens = self
            .monitors
            .iter()
            .enumerate()
            .map(|(index, monitor)| Screen {
                name: monitor.output.name(),
                area: bounds(monitor.area),
                free: bounds(self.free(Some(index))),
                scale: monitor.scale(),
                primary: index == 0,
            });
        Desk {
            windows: apps.collect(),
            active: active
                .filter(|managed| managed.role == Role::App)
                .map(|managed| managed.id),
            screens: screens.collect(),
            workspace: self.workspace,
            workspaces: self.workspaces,
            locked: self.locked.as_ref().is_some_and(Locked::hidden),
            dark: self.keeper.dark,
        }
    }
}

impl Managed {
    fn about(&self) -> Window {
        let (title, app) = self.names();
        Window {
            id: self.id,
            pid: self.pid,
            title,
            app,
            instance: self
                .window
                .x11_surface()
                .map(|surface| surface.instance())
                .unwrap_or_default(),
            area: bounds(if self.header() {
                layout::outer(self.area)
            } else {
                self.area
            }),
            minimized: self.minimized,
            maximized: self.mode == Mode::Maximized,
            fullscreen: self.mode == Mode::Fullscreen,
            on_top: self.on_top,
            solid: (self.solid * 100.0).round() as u8,
            workspace: self.workspace,
            stuck: self.stuck,
            dialog: false,
            takes_text: false,
        }
    }
}
