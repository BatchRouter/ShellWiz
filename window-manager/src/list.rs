//! Tells taskbars which windows are open, with the protocol that they already
//! know from other desktops (`wlr-foreign-toplevel-management`).

use smithay::reexports::{
    wayland_protocols_wlr::foreign_toplevel::v1::server::{
        zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1 as Handle},
        zwlr_foreign_toplevel_manager_v1::{
            self as manager, ZwlrForeignToplevelManagerV1 as Manager,
        },
    },
    wayland_server::{
        Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, backend::ClientId,
    },
};

use crate::{
    state::State,
    windows::{Managed, Mode},
};

/// What a taskbar knows about a window.
#[derive(Clone, Debug, Default, PartialEq)]
struct Entry {
    title: String,
    app: String,
    states: Vec<handle::State>,
}

/// One window in the list of one taskbar.
#[derive(Debug)]
pub struct Line {
    manager: Manager,
    handle: Handle,
    told: Option<Entry>,
}

#[derive(Default)]
pub struct List {
    managers: Vec<Manager>,
}

impl List {
    pub fn new(display: &DisplayHandle) -> Self {
        display.create_global::<State, Manager, ()>(3, ());
        Self::default()
    }
}

fn entry(managed: &Managed, active: bool) -> Entry {
    let (title, app) = managed.names();
    let states = [
        (managed.mode == Mode::Maximized, handle::State::Maximized),
        (managed.minimized, handle::State::Minimized),
        (active, handle::State::Activated),
        (managed.mode == Mode::Fullscreen, handle::State::Fullscreen),
    ];
    let states = states
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, state)| state);
    Entry {
        title,
        app,
        states: states.collect(),
    }
}

impl State {
    /// Sends what is new. Nothing is sent while nothing changes.
    pub fn update_list(&mut self) {
        for index in 0..self.windows.len() {
            let active = self.is_active(&self.windows[index].window);
            let managed = &mut self.windows[index];
            if !managed.placed {
                managed.unlist();
                continue;
            }
            for manager in &self.list.managers {
                if !managed.lines.iter().any(|line| line.manager == *manager)
                    && let Some(client) = manager.client()
                    && let Ok(handle) = client.create_resource::<Handle, u64, Self>(
                        &self.display,
                        manager.version(),
                        managed.id,
                    )
                {
                    manager.toplevel(&handle);
                    managed.lines.push(Line {
                        manager: manager.clone(),
                        handle,
                        told: None,
                    });
                }
            }
            if managed.lines.is_empty() {
                continue;
            }
            let now = entry(managed, active);
            for line in &mut managed.lines {
                line.tell(&now);
            }
        }
    }

    fn of_handle(&self, id: u64) -> Option<usize> {
        self.windows.iter().position(|managed| managed.id == id)
    }
}

impl Line {
    fn tell(&mut self, now: &Entry) {
        if self.told.as_ref() == Some(now) {
            return;
        }
        let old = self.told.replace(now.clone());
        if old.as_ref().is_none_or(|old| old.title != now.title) {
            self.handle.title(now.title.clone());
        }
        if old.as_ref().is_none_or(|old| old.app != now.app) {
            self.handle.app_id(now.app.clone());
        }
        if old.as_ref().is_none_or(|old| old.states != now.states) {
            // The older version of the protocol does not know full screen.
            let known = |state: &&handle::State| {
                **state != handle::State::Fullscreen || self.handle.version() >= 2
            };
            let states = now.states.iter().filter(known);
            self.handle.state(
                states
                    .flat_map(|state| u32::from(*state).to_ne_bytes())
                    .collect(),
            );
        }
        self.handle.done();
    }
}

impl Managed {
    /// Takes the window out of all lists.
    pub fn unlist(&mut self) {
        for line in self.lines.drain(..) {
            line.handle.closed();
        }
    }
}

impl GlobalDispatch<Manager, ()> for State {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        manager: New<Manager>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        state.list.managers.push(init.init(manager, ()));
    }
}

impl Dispatch<Manager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        manager: &Manager,
        request: manager::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let manager::Request::Stop = request {
            manager.finished();
            state.forget(manager);
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, manager: &Manager, (): &()) {
        state.forget(manager);
    }
}

impl State {
    fn forget(&mut self, manager: &Manager) {
        self.list.managers.retain(|other| other != manager);
        for managed in &mut self.windows {
            managed.lines.retain(|line| line.manager != *manager);
        }
    }
}

impl Dispatch<Handle, u64> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Handle,
        request: handle::Request,
        id: &u64,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let Some(index) = state.of_handle(*id) else {
            return;
        };
        match request {
            handle::Request::Activate { .. } | handle::Request::UnsetMinimized => {
                let window = state.windows[index].window.clone();
                state.activate(Some(window));
            }
            handle::Request::SetMinimized => state.minimize(index),
            handle::Request::SetMaximized => state.show_as(index, Mode::Maximized),
            handle::Request::SetFullscreen { .. } => state.show_as(index, Mode::Fullscreen),
            handle::Request::UnsetMaximized | handle::Request::UnsetFullscreen => {
                state.show_as(index, Mode::Normal);
            }
            handle::Request::Close => state.windows[index].close(),
            // The place of its button, for the way it moves there. Not used yet.
            handle::Request::SetRectangle { .. } => {}
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, handle: &Handle, id: &u64) {
        if let Some(index) = state.of_handle(*id) {
            state.windows[index]
                .lines
                .retain(|line| line.handle != *handle);
        }
    }
}
