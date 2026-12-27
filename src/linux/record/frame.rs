//! A thin frame around what is recorded. It is just outside, so that it is not
//! in the video. A whole screen has none, because nothing is outside of it.

use crate::record::{Area, Target};
use eframe::egui;
use std::{sync::Arc, thread};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xproto::{
            AtomEnum, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _,
            CreateWindowAux, EventMask, PropMode, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

const WIDE: i32 = 3;

pub struct Frame {
    connection: Arc<RustConnection>,
    sides: [u32; 4],
}

/// Above, below, left and right of the area: x, y, width and height.
fn around([left, top, right, bottom]: Area) -> [[i32; 4]; 4] {
    let wide = right - left + 2 * WIDE;
    let high = (bottom - top).max(1);
    [
        [left - WIDE, top - WIDE, wide, WIDE],
        [left - WIDE, bottom, wide, WIDE],
        [left - WIDE, top, WIDE, high],
        [right, top, WIDE, high],
    ]
}

/// The color for warnings, as the chosen look has it.
fn color() -> u32 {
    let ctx = egui::Context::default();
    shellwiz::configure_ui(&ctx, false);
    if let Ok(chosen) = wiz_ui::theme::read() {
        wiz_ui::theme::apply(&ctx, wiz_ui::Product::ShellWiz, chosen);
    }
    let [red, green, blue, _] = wiz_ui::palette(&ctx).warning.to_array();
    u32::from_be_bytes([0, red, green, blue])
}

impl Frame {
    fn open(area: Area) -> Option<Self> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        let look = CreateWindowAux::new()
            .background_pixel(color())
            .override_redirect(1);
        let mut sides = [0; 4];
        for (side, [x, y, width, height]) in sides.iter_mut().zip(around(area)) {
            *side = connection.generate_id().ok()?;
            connection
                .create_window(
                    0,
                    *side,
                    root,
                    x as i16,
                    y as i16,
                    width as u16,
                    height as u16,
                    0,
                    WindowClass::INPUT_OUTPUT,
                    0,
                    &look,
                )
                .ok()?;
            connection
                .change_property8(
                    PropMode::REPLACE,
                    *side,
                    AtomEnum::WM_NAME,
                    AtomEnum::STRING,
                    b"Recording frame",
                )
                .ok()?;
            connection.map_window(*side).ok()?;
        }
        connection.flush().ok()?;
        Some(Self {
            connection: Arc::new(connection),
            sides,
        })
    }

    pub fn put(&self, area: Area) {
        for (side, [x, y, width, height]) in self.sides.iter().zip(around(area)) {
            let place = ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(width as u32)
                .height(height as u32);
            // A frame that stays behind does not harm the recording.
            let _ = self.connection.configure_window(*side, &place);
        }
        let _ = self.connection.flush();
    }

    /// Where a window of the X server is now.
    fn place(&self, window: u32, root: u32) -> Option<Area> {
        let size = self.connection.get_geometry(window).ok()?.reply().ok()?;
        let at = self
            .connection
            .translate_coordinates(window, root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let (left, top) = (i32::from(at.dst_x), i32::from(at.dst_y));
        Some([
            left,
            top,
            left + i32::from(size.width),
            top + i32::from(size.height),
        ])
    }

    /// Keeps the frame around a window of another desktop while it moves.
    fn follow(&self, window: u32) {
        let Some(root) = self.connection.setup().roots.first().map(|root| root.root) else {
            return;
        };
        let moves = ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY);
        if self
            .connection
            .change_window_attributes(window, &moves)
            .is_err()
        {
            return;
        }
        loop {
            if let Some(area) = self.place(window, root) {
                self.put(area);
            }
            match self.connection.wait_for_event() {
                Ok(Event::DestroyNotify(_)) | Err(_) => return,
                Ok(_) => {}
            }
        }
    }
}

/// Shows the frame for as long as this process lives. It is given back when the
/// caller has to move it.
pub fn show(target: Target) -> Option<Frame> {
    if matches!(target, Target::Screen(_)) {
        return None;
    }
    let frame = Frame::open(target.area())?;
    match target {
        Target::Window { id, .. } if crate::wm::ours::get().is_none() => {
            thread::spawn(move || frame.follow(id as u32));
            None
        }
        // It stays up; our own window manager's feed moves it.
        _ => Some(frame),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_is_outside() {
        let area = [100, 50, 200, 90];
        for [x, y, width, height] in around(area) {
            let inside = x < area[2] && x + width > area[0] && y < area[3] && y + height > area[1];
            assert!(!inside, "{x} {y} {width} {height}");
        }
    }
}
