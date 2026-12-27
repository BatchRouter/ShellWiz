//! Pictures of the screens for screenshots, recordings and screen sharing.
//! Other programs get them with a protocol that they already know from other
//! desktops (`wlr-screencopy`), and the shell asks over its own line.

use std::{
    error::Error,
    fs::File,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{Bind, ExportMem, Offscreen, damage::OutputDamageTracker, gles::GlesTexture},
    },
    output::Output,
    reexports::{
        wayland_protocols_wlr::screencopy::v1::server::{
            zwlr_screencopy_frame_v1::{self as frame, ZwlrScreencopyFrameV1 as Frame},
            zwlr_screencopy_manager_v1::{self as manager, ZwlrScreencopyManagerV1 as Manager},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
            protocol::{wl_buffer::WlBuffer, wl_output::WlOutput, wl_shm},
        },
    },
    utils::{Logical, Physical, Rectangle, Size, Transform},
    wayland::shm::{BufferData, with_buffer_contents_mut},
};

use crate::{layout::Area, screen::background, state::State};

/// The part of a screen that a program asked for.
#[derive(Clone, Debug)]
pub struct Wanted {
    output: Output,
    part: Rectangle<i32, Physical>,
    cursor: bool,
}

pub struct FrameData {
    wanted: Option<Wanted>,
    used: AtomicBool,
}

/// A picture that is handed over with the next drawing.
pub struct Pending {
    frame: Frame,
    buffer: WlBuffer,
    wanted: Wanted,
    /// It waits until something on the screen is different.
    changes: bool,
}

/// Red, green, blue and alpha of every pixel, row by row.
pub struct Picture {
    pub size: Size<i32, Physical>,
    pub pixels: Vec<u8>,
}

pub fn offer(display: &DisplayHandle) {
    display.create_global::<State, Manager, ()>(3, ());
}

impl State {
    /// Hands over the pictures. `drawn` are the screens that just changed.
    pub fn send_pictures(&mut self, drawn: &[usize]) {
        for pending in std::mem::take(&mut self.pictures) {
            let output = &pending.wanted.output;
            let index = self
                .monitors
                .iter()
                .position(|monitor| monitor.output == *output);
            if pending.changes && index.is_some_and(|index| !drawn.contains(&index)) {
                self.pictures.push(pending);
                continue;
            }
            if !pending.frame.is_alive() {
                continue;
            }
            let Wanted { part, cursor, .. } = pending.wanted;
            let picture = index.ok_or_else(|| "the screen is gone".into());
            let picture = picture.and_then(|index| self.picture(index, part, cursor));
            match picture.and_then(|picture| Ok(fill(&pending.buffer, &picture)?)) {
                Ok(()) => pending.done(),
                Err(error) => {
                    eprintln!("A picture of the screen failed: {error}");
                    pending.frame.failed();
                }
            }
        }
    }

    /// Draws a screen once more, for the memory instead of for the eyes.
    fn picture(
        &mut self,
        index: usize,
        part: Rectangle<i32, Physical>,
        cursor: bool,
    ) -> Result<Picture, Box<dyn Error>> {
        let elements = self.elements(index, cursor, cursor)?;
        let monitor = &self.monitors[index];
        let whole = monitor.pixels();
        let scale = monitor.scale();
        let renderer = self.screen.renderer();
        let buffer = whole.to_logical(1).to_buffer(1, Transform::Normal);
        let mut texture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, buffer)?;
        let mut target = renderer.bind(&mut texture)?;
        let mut tracker = OutputDamageTracker::new(whole, scale, Transform::Normal);
        tracker.render_output(renderer, &mut target, 0, &elements, background())?;
        let area = Rectangle::new(
            (part.loc.x, part.loc.y).into(),
            (part.size.w, part.size.h).into(),
        );
        let mapping = renderer.copy_framebuffer(&target, area, Fourcc::Abgr8888)?;
        let pixels = renderer.map_texture(&mapping)?.to_vec();
        Ok(Picture {
            size: part.size,
            pixels,
        })
    }

    /// A picture of a part of the desktop, over all screens that it is on.
    /// It has as many pixels as the sharpest of them.
    pub fn picture_of(&mut self, area: Area, cursor: bool) -> Result<Picture, Box<dyn Error>> {
        let on: Vec<usize> = (0..self.monitors.len())
            .filter(|index| self.monitors[*index].area.overlaps(area))
            .collect();
        let scales = on.iter().map(|index| self.monitors[*index].scale());
        let scale = scales.fold(0.0, f64::max);
        if scale <= 0.0 {
            return Err("there is no screen at this place".into());
        }
        let size = area.size.to_f64().to_physical(scale).to_i32_round();
        let mut whole = Picture::black(size);
        for index in on {
            let screen = self.monitors[index].area;
            let own = self.monitors[index].scale();
            let Some(shared) = screen.intersection(area) else {
                continue;
            };
            let part = |shared: Area, scale: f64, corner| {
                let shared = Rectangle::<i32, Logical>::new(shared.loc - corner, shared.size);
                shared.to_f64().to_physical(scale).to_i32_round()
            };
            let source = part(shared, own, screen.loc);
            let bounds = Rectangle::from_size(self.monitors[index].pixels());
            let Some(source) = source.intersection(bounds) else {
                continue;
            };
            let picture = self.picture(index, source, cursor)?;
            whole.paste(&picture, part(shared, scale, area.loc));
        }
        Ok(whole)
    }

    /// Leaves a picture in a file that only this person can read. It starts
    /// with the width and the height, four bytes each.
    pub fn picture_file(&mut self, area: Area, cursor: bool) -> Result<PathBuf, Box<dyn Error>> {
        // Nobody takes a picture of a locked screen.
        if self.locked.is_some() {
            return Err("the screen is locked".into());
        }
        let picture = self.picture_of(area, cursor)?;
        let folder = std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is missing")?;
        self.next_file += 1;
        let name = format!("wiz-picture-{}-{}", std::process::id(), self.next_file);
        let path = PathBuf::from(folder).join(name);
        let mut file = File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        for side in [picture.size.w, picture.size.h] {
            file.write_all(&side.to_le_bytes())?;
        }
        file.write_all(&picture.pixels)?;
        Ok(path)
    }
}

impl Picture {
    fn black(size: Size<i32, Physical>) -> Self {
        let count = size.w.max(0) as usize * size.h.max(0) as usize;
        Self {
            size,
            pixels: [0, 0, 0, 255].repeat(count),
        }
    }

    /// Puts another picture into this one, larger if the place is larger.
    fn paste(&mut self, other: &Self, place: Rectangle<i32, Physical>) {
        let Some(shared) = place.intersection(Rectangle::from_size(self.size)) else {
            return;
        };
        for y in shared.loc.y..shared.loc.y + shared.size.h {
            let from_y = (y - place.loc.y) * other.size.h / place.size.h;
            for x in shared.loc.x..shared.loc.x + shared.size.w {
                let from_x = (x - place.loc.x) * other.size.w / place.size.w;
                let from = (from_y * other.size.w + from_x) as usize * 4;
                let to = (y * self.size.w + x) as usize * 4;
                self.pixels[to..to + 4].copy_from_slice(&other.pixels[from..from + 4]);
            }
        }
    }
}

impl Pending {
    fn done(&self) {
        if self.changes {
            let Rectangle { size, .. } = self.wanted.part;
            self.frame.damage(0, 0, size.w as u32, size.h as u32);
        }
        self.frame.flags(frame::Flags::empty());
        let time = smithay::utils::Clock::<smithay::utils::Monotonic>::new().now();
        let time = std::time::Duration::from(time);
        let seconds = time.as_secs();
        self.frame
            .ready((seconds >> 32) as u32, seconds as u32, time.subsec_nanos());
    }
}

/// Whether a program made its buffer as it was told to.
fn fits(data: &BufferData, size: Size<i32, Physical>) -> bool {
    let known = matches!(
        data.format,
        wl_shm::Format::Xrgb8888 | wl_shm::Format::Argb8888
    );
    known && data.width == size.w && data.height == size.h && data.stride == size.w * 4
}

/// Copies a picture into the memory of the program that asked for it.
fn fill(buffer: &WlBuffer, picture: &Picture) -> Result<(), String> {
    let mut pixels = picture.pixels.clone();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let filled = with_buffer_contents_mut(buffer, |memory, length, data| {
        let start = usize::try_from(data.offset).unwrap_or(usize::MAX);
        let end = start.checked_add(pixels.len());
        if !fits(&data, picture.size) || end.is_none_or(|end| end > length) {
            return false;
        }
        // SAFETY: the place is inside of the memory that was handed in, and
        // nothing keeps a reference to it, since the program can write there.
        unsafe {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), memory.add(start), pixels.len());
        }
        true
    });
    match filled {
        Ok(true) => Ok(()),
        Ok(false) => Err("the buffer has another size".into()),
        Err(error) => Err(error.to_string()),
    }
}

impl GlobalDispatch<Manager, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        manager: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(manager, ());
    }
}

impl Dispatch<Manager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Manager,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let (frame, cursor, output, area) = match request {
            manager::Request::CaptureOutput {
                frame,
                overlay_cursor,
                output,
            } => (frame, overlay_cursor, output, None),
            manager::Request::CaptureOutputRegion {
                frame,
                overlay_cursor,
                output,
                x,
                y,
                width,
                height,
            } => {
                let area = Area::new((x, y).into(), (width.max(0), height.max(0)).into());
                (frame, overlay_cursor, output, Some(area))
            }
            _ => return,
        };
        let wanted = state.wanted(&output, area, cursor != 0);
        let used = AtomicBool::new(false);
        let data = FrameData {
            wanted: wanted.clone(),
            used,
        };
        let frame = init.init(frame, data);
        let Some(Wanted { part, .. }) = wanted else {
            frame.failed();
            return;
        };
        let (width, height) = (part.size.w as u32, part.size.h as u32);
        frame.buffer(wl_shm::Format::Xrgb8888, width, height, width * 4);
        if frame.version() >= 3 {
            frame.buffer_done();
        }
    }
}

impl State {
    fn wanted(&self, output: &WlOutput, area: Option<Area>, cursor: bool) -> Option<Wanted> {
        let output = Output::from_resource(output)?;
        let monitor = self
            .monitors
            .iter()
            .find(|monitor| monitor.output == output)?;
        let whole = Rectangle::from_size(monitor.pixels());
        let part = match area {
            None => whole,
            Some(area) => {
                let part = area.to_f64().to_physical(monitor.scale()).to_i32_round();
                whole.intersection(part)?
            }
        };
        (!part.is_empty()).then_some(Wanted {
            output,
            part,
            cursor,
        })
    }
}

impl Dispatch<Frame, FrameData> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        frame: &Frame,
        request: frame::Request,
        data: &FrameData,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let (buffer, changes) = match request {
            frame::Request::Copy { buffer } => (buffer, false),
            frame::Request::CopyWithDamage { buffer } => (buffer, true),
            _ => return,
        };
        let Some(wanted) = data.wanted.clone() else {
            return;
        };
        if data.used.swap(true, Ordering::Relaxed) {
            frame.post_error(frame::Error::AlreadyUsed, "a frame can be copied once");
            return;
        }
        let size = wanted.part.size;
        let right =
            smithay::wayland::shm::with_buffer_contents(&buffer, |_, _, data| fits(&data, size));
        if !right.unwrap_or(false) {
            frame.post_error(
                frame::Error::InvalidBuffer,
                "not the buffer that was asked for",
            );
            return;
        }
        let frame = frame.clone();
        state.pictures.push(Pending {
            frame,
            buffer,
            wanted,
            changes,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_put_together_from_several_screens() {
        let mut whole = Picture::black((4, 2).into());
        let one = Picture {
            size: (1, 1).into(),
            pixels: vec![9, 8, 7, 255],
        };
        // One pixel of a less sharp screen becomes four.
        whole.paste(&one, Rectangle::new((2, 0).into(), (2, 2).into()));
        let row = [0, 0, 0, 255, 0, 0, 0, 255, 9, 8, 7, 255, 9, 8, 7, 255];
        assert_eq!(whole.pixels, [row, row].concat());
        // What is outside does not matter.
        whole.paste(&one, Rectangle::new((9, 9).into(), (1, 1).into()));
        assert_eq!(whole.pixels, [row, row].concat());
    }
}
