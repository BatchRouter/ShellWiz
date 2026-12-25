//! Old apps that speak X11. They are windows like all others.

use std::os::fd::OwnedFd;

use smithay::{
    desktop::Window,
    utils::{Logical, Rectangle},
    wayland::{
        selection::{
            SelectionTarget,
            data_device::{
                clear_data_device_selection, current_data_device_selection_userdata,
                request_data_device_client_selection, set_data_device_selection,
            },
            primary_selection::{
                clear_primary_selection, current_primary_selection_userdata,
                request_primary_client_selection, set_primary_selection,
            },
        },
        xwayland_shell::{XWaylandShellHandler, XWaylandShellState},
    },
    xwayland::{
        X11Surface, X11Wm, XwmHandler,
        xwm::{Reorder, ResizeEdge, WmWindowProperty, WmWindowType, X11Window, XwmId},
    },
};

use crate::{handlers::Focus, layout::Edges, state::State, windows::Mode};

impl XWaylandShellHandler for State {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        &mut self.xwayland_shell
    }
}

/// Whether a window wants a header.
fn wants_header(window: &X11Surface) -> bool {
    let bare = matches!(
        window.window_type(),
        Some(
            WmWindowType::Splash
                | WmWindowType::Notification
                | WmWindowType::Tooltip
                | WmWindowType::Menu
                | WmWindowType::PopupMenu
                | WmWindowType::DropdownMenu
        )
    );
    // `is_decorated` means that the app draws its own.
    !bare && !window.is_decorated()
}

impl State {
    fn show_x11_as(&mut self, window: &X11Surface, mode: Mode) {
        if let Some(index) = self.find_x11(window) {
            self.show_as(index, mode);
        }
    }
}

impl XwmHandler for State {
    fn xwm_state(&mut self, _: XwmId) -> &mut X11Wm {
        self.xwm
            .as_mut()
            .expect("only a running X11 server sends events")
    }

    fn new_window(&mut self, _: XwmId, _: X11Surface) {}

    fn new_override_redirect_window(&mut self, _: XwmId, _: X11Surface) {}

    fn map_window_request(&mut self, _: XwmId, window: X11Surface) {
        if window.set_mapped(true).is_err() {
            return;
        }
        if self.find_x11(&window).is_none() {
            self.add(
                Window::new_x11_window(window.clone()),
                wants_header(&window),
            );
        }
        let Some(index) = self.find_x11(&window) else {
            return;
        };
        if window.is_fullscreen() {
            self.windows[index].mode = Mode::Fullscreen;
        } else if window.is_maximized() {
            self.windows[index].mode = Mode::Maximized;
        }
        self.place(index, window.geometry().size);
    }

    fn mapped_override_redirect_window(&mut self, _: XwmId, window: X11Surface) {
        self.loose.push(window);
        self.dirty = true;
    }

    fn unmapped_window(&mut self, _: XwmId, window: X11Surface) {
        self.loose.retain(|loose| *loose != window);
        if let Some(index) = self.find_x11(&window) {
            let mut managed = self.windows.remove(index);
            managed.unlist();
            if self.is_active(&managed.window) {
                self.focus_next();
            }
        }
        if !window.is_override_redirect() {
            let _ = window.set_mapped(false);
        }
        self.dirty = true;
    }

    fn destroyed_window(&mut self, xwm: XwmId, window: X11Surface) {
        if self.find_x11(&window).is_some() || self.loose.contains(&window) {
            self.unmapped_window(xwm, window);
        }
    }

    fn configure_request(
        &mut self,
        _: XwmId,
        window: X11Surface,
        _: Option<i32>,
        _: Option<i32>,
        w: Option<u32>,
        h: Option<u32>,
        _: Option<Reorder>,
    ) {
        // An app may choose its size, but where it opens is up to us.
        let index = self.find_x11(&window);
        let mut area = index.map_or_else(|| window.geometry(), |index| self.windows[index].area);
        if index.is_none_or(|index| self.windows[index].mode == Mode::Normal) {
            let side =
                |new: Option<u32>, old| new.and_then(|new| i32::try_from(new).ok()).unwrap_or(old);
            area.size = (side(w, area.size.w).max(1), side(h, area.size.h).max(1)).into();
        }
        let _ = window.configure(area);
        if let Some(index) = index {
            self.windows[index].area = area;
        }
        self.dirty = true;
    }

    fn configure_notify(
        &mut self,
        _: XwmId,
        _: X11Surface,
        _: Rectangle<i32, Logical>,
        _: Option<X11Window>,
    ) {
        self.dirty = true;
    }

    fn property_notify(&mut self, _: XwmId, window: X11Surface, property: WmWindowProperty) {
        if property == WmWindowProperty::MotifHints
            && let Some(index) = self.find_x11(&window)
        {
            self.windows[index].framed = wants_header(&window);
        }
        self.dirty = true;
    }

    fn maximize_request(&mut self, _: XwmId, window: X11Surface) {
        self.show_x11_as(&window, Mode::Maximized);
    }

    fn unmaximize_request(&mut self, _: XwmId, window: X11Surface) {
        self.show_x11_as(&window, Mode::Normal);
    }

    fn fullscreen_request(&mut self, _: XwmId, window: X11Surface) {
        self.show_x11_as(&window, Mode::Fullscreen);
    }

    fn unfullscreen_request(&mut self, _: XwmId, window: X11Surface) {
        self.show_x11_as(&window, Mode::Normal);
    }

    fn minimize_request(&mut self, _: XwmId, window: X11Surface) {
        if let Some(index) = self.find_x11(&window) {
            self.minimize(index);
        }
    }

    fn unminimize_request(&mut self, _: XwmId, window: X11Surface) {
        if let Some(index) = self.find_x11(&window) {
            self.activate(Some(self.windows[index].window.clone()));
        }
    }

    fn resize_request(&mut self, _: XwmId, window: X11Surface, _: u32, edge: ResizeEdge) {
        if let Some(index) = self.find_x11(&window).filter(|_| self.button_down()) {
            let window = self.windows[index].window.clone();
            self.start_resize(&window, edges(edge));
        }
    }

    fn move_request(&mut self, _: XwmId, window: X11Surface, _: u32) {
        if let Some(index) = self.find_x11(&window).filter(|_| self.button_down()) {
            self.start_move(index);
        }
    }

    fn allow_selection_access(&mut self, _: XwmId, _: SelectionTarget) -> bool {
        // An app in the background must not read what was copied elsewhere.
        matches!(&self.focus, Some(Focus::Window(window)) if window.is_x11())
    }

    fn send_selection(&mut self, _: XwmId, kind: SelectionTarget, mime: String, to: OwnedFd) {
        // Nothing to hand over is not an error: the other side then reads nothing.
        match kind {
            SelectionTarget::Clipboard => {
                let _ = request_data_device_client_selection(&self.seat, mime, to);
            }
            SelectionTarget::Primary => {
                let _ = request_primary_client_selection(&self.seat, mime, to);
            }
        }
    }

    fn new_selection(&mut self, _: XwmId, kind: SelectionTarget, mimes: Vec<String>) {
        match kind {
            SelectionTarget::Clipboard => {
                set_data_device_selection(&self.display, &self.seat, mimes, ());
            }
            SelectionTarget::Primary => set_primary_selection(&self.display, &self.seat, mimes, ()),
        }
    }

    fn cleared_selection(&mut self, _: XwmId, kind: SelectionTarget) {
        match kind {
            SelectionTarget::Clipboard => {
                if current_data_device_selection_userdata(&self.seat).is_some() {
                    clear_data_device_selection(&self.display, &self.seat);
                }
            }
            SelectionTarget::Primary => {
                if current_primary_selection_userdata(&self.seat).is_some() {
                    clear_primary_selection(&self.display, &self.seat);
                }
            }
        }
    }

    fn disconnected(&mut self, _: XwmId) {
        self.xwm = None;
        self.loose.clear();
        for managed in self
            .windows
            .iter_mut()
            .filter(|managed| managed.window.is_x11())
        {
            managed.unlist();
        }
        self.windows.retain(|managed| !managed.window.is_x11());
        self.focus_next();
    }
}

fn edges(edge: ResizeEdge) -> Edges {
    use ResizeEdge as E;
    Edges {
        left: matches!(edge, E::Left | E::TopLeft | E::BottomLeft),
        right: matches!(edge, E::Right | E::TopRight | E::BottomRight),
        top: matches!(edge, E::Top | E::TopLeft | E::TopRight),
        bottom: matches!(edge, E::Bottom | E::BottomLeft | E::BottomRight),
    }
}
