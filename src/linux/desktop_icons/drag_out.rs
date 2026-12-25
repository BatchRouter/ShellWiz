//! Drags files to windows of other apps, as the source of XDND.
//!
//! The pointer stays with the desktop while its button is held, so a thread of
//! its own only has to look where it is and tell the window there.
use eframe::egui::Context;
use std::{
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    errors::ReplyOrIdError,
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask,
            KeyButMask, PropMode, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
            SelectionRequestEvent, Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

const LOOK: Duration = Duration::from_millis(15);
/// How long an app may take to answer or to fetch the files.
const PATIENCE: Duration = Duration::from_secs(5);
const VERSION: u32 = 5;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        XdndAware,
        XdndSelection,
        XdndEnter,
        XdndPosition,
        XdndStatus,
        XdndLeave,
        XdndDrop,
        XdndFinished,
        XdndActionCopy,
        TARGETS,
        URI_LIST: b"text/uri-list",
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
    }
}

/// One drag that can leave the desktop.
#[derive(Default)]
pub struct DragOut {
    outside: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    released: Arc<AtomicBool>,
}

impl DragOut {
    /// The pointer is over a window that is not the desktop.
    pub fn outside(&self) -> bool {
        self.outside.load(Ordering::Relaxed)
    }

    /// The button was let go. The window gets no word of that once the pointer
    /// has left it, so it has to be asked here.
    pub fn released(&self) -> bool {
        self.released.load(Ordering::Relaxed)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// `own` is the window of the desktop. Only X11 lets a program do this.
    /// Without files only the pointer is followed.
    pub fn start(ctx: &Context, paths: Vec<PathBuf>, own: isize) -> Option<Self> {
        let own = Window::try_from(own).ok().filter(|own| *own != NONE)?;
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return None;
        }
        let drag = Self::default();
        let shared = Self {
            outside: drag.outside.clone(),
            cancel: drag.cancel.clone(),
            released: drag.released.clone(),
        };
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("drag to other apps".into())
            .spawn(move || {
                if let Err(error) = run(&ctx, &uri_list(&paths), own, &shared) {
                    crate::log(&format!("Dragging to another app: {error}"));
                }
            })
            .ok()?;
        Some(drag)
    }
}

fn uri_list(paths: &[PathBuf]) -> Vec<u8> {
    let mut list = Vec::new();
    for path in paths {
        list.extend_from_slice(b"file://");
        for &byte in path.as_os_str().as_bytes() {
            if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
                list.push(byte);
            } else {
                list.extend_from_slice(format!("%{byte:02X}").as_bytes());
            }
        }
        list.extend_from_slice(b"\r\n");
    }
    list
}

struct Source {
    x: RustConnection,
    atoms: Atoms,
    window: Window,
    files: Vec<u8>,
}

impl Source {
    fn tell(&self, to: Window, kind: Atom, data: [u32; 5]) -> Result<(), ReplyOrIdError> {
        let message = ClientMessageEvent::new(32, to, kind, data);
        self.x.send_event(false, to, EventMask::NO_EVENT, message)?;
        Ok(())
    }

    fn property(&self, window: Window, name: Atom) -> Option<u32> {
        let reply = self
            .x
            .get_property(false, window, name, AtomEnum::ANY, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        reply.value32()?.next()
    }

    /// The window under the pointer that takes drops, and whether the pointer
    /// has left the desktop.
    fn under(&self, root: Window, own: Window) -> (Option<(Window, u32)>, bool) {
        let mut window = root;
        let mut found = None;
        let mut outside = false;
        for _ in 0..16 {
            let Some(child) = self
                .x
                .query_pointer(window)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .map(|reply| reply.child)
                .filter(|child| *child != NONE)
            else {
                break;
            };
            let kind = self.property(child, self.atoms._NET_WM_WINDOW_TYPE);
            if child == own || kind == Some(self.atoms._NET_WM_WINDOW_TYPE_DESKTOP) {
                return (None, false);
            }
            outside = true;
            if found.is_none() {
                found = self
                    .property(child, self.atoms.XdndAware)
                    .map(|version| (child, version.min(VERSION)));
            }
            window = child;
        }
        (found, outside)
    }

    fn hand_over(&self, asked: SelectionRequestEvent) -> Result<(), ReplyOrIdError> {
        let property = if asked.property == NONE {
            asked.target
        } else {
            asked.property
        };
        let given = if asked.selection != self.atoms.XdndSelection {
            NONE
        } else if asked.target == self.atoms.URI_LIST {
            self.x.change_property8(
                PropMode::REPLACE,
                asked.requestor,
                property,
                self.atoms.URI_LIST,
                &self.files,
            )?;
            property
        } else if asked.target == self.atoms.TARGETS {
            self.x.change_property32(
                PropMode::REPLACE,
                asked.requestor,
                property,
                AtomEnum::ATOM,
                &[self.atoms.TARGETS, self.atoms.URI_LIST],
            )?;
            property
        } else {
            NONE
        };
        let answer = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: asked.time,
            requestor: asked.requestor,
            selection: asked.selection,
            target: asked.target,
            property: given,
        };
        self.x
            .send_event(false, asked.requestor, EventMask::NO_EVENT, answer)?;
        Ok(())
    }
}

fn run(
    ctx: &Context,
    files: &[u8],
    own: Window,
    drag: &DragOut,
) -> Result<(), Box<dyn std::error::Error>> {
    let (x, screen) = x11rb::connect(None)?;
    let root = x.setup().roots[screen].root;
    let atoms = Atoms::new(&x)?.reply()?;
    let window = x.generate_id()?;
    x.create_window(
        0,
        window,
        root,
        -10,
        -10,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::new(),
    )?;
    x.set_selection_owner(window, atoms.XdndSelection, CURRENT_TIME)?;
    let source = Source {
        x,
        atoms,
        window,
        files: files.to_vec(),
    };
    let atoms = &source.atoms;
    let me = source.window;
    let mut target: Option<(Window, u32)> = None;
    let (mut takes, mut waiting, mut told) = (false, None::<Instant>, None);
    let mut dropped = None::<Instant>;
    loop {
        while let Some(event) = source.x.poll_for_event()? {
            match event {
                Event::SelectionRequest(asked) => source.hand_over(asked)?,
                Event::ClientMessage(message) => {
                    let data = message.data.as_data32();
                    if target.is_some_and(|(to, _)| to == data[0]) {
                        if message.type_ == atoms.XdndStatus {
                            takes = data[1] & 1 != 0;
                            waiting = None;
                        } else if message.type_ == atoms.XdndFinished {
                            return Ok(());
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(at) = dropped {
            if at.elapsed() > PATIENCE {
                return Ok(());
            }
        } else {
            let pointer = source.x.query_pointer(root)?.reply()?;
            let (now, outside) = source.under(root, own);
            let held = pointer.mask.contains(KeyButMask::BUTTON1);
            // The last place stays known after the button is let go.
            if held {
                drag.outside.store(outside, Ordering::Relaxed);
            }
            if !held && !drag.released.swap(true, Ordering::Relaxed) {
                ctx.request_repaint();
            }
            let cancelled = drag.cancel.load(Ordering::Relaxed);
            let now = now.filter(|_| !source.files.is_empty());
            if now != target && held {
                if let Some((old, _)) = target {
                    source.tell(old, atoms.XdndLeave, [me, 0, 0, 0, 0])?;
                }
                target = now;
                (takes, waiting, told) = (false, None, None);
                if let Some((new, version)) = target {
                    let data = [me, version << 24, atoms.URI_LIST, 0, 0];
                    source.tell(new, atoms.XdndEnter, data)?;
                }
            }
            if let Some((to, _)) = target {
                let place = (pointer.root_x as u16 as u32) << 16 | pointer.root_y as u16 as u32;
                let answered = waiting.is_none_or(|since: Instant| since.elapsed() > LOOK * 20);
                if held && told != Some(place) && answered {
                    let data = [me, 0, place, CURRENT_TIME, atoms.XdndActionCopy];
                    source.tell(to, atoms.XdndPosition, data)?;
                    (told, waiting) = (Some(place), Some(Instant::now()));
                }
            }
            if !held || cancelled {
                // An app that has not answered yet gets a moment to do so.
                if !cancelled && waiting.is_some_and(|since| since.elapsed() < PATIENCE / 5) {
                    source.x.flush()?;
                    std::thread::sleep(LOOK);
                    continue;
                }
                let Some((to, _)) = target else {
                    return Ok(());
                };
                if cancelled || !takes {
                    source.tell(to, atoms.XdndLeave, [me, 0, 0, 0, 0])?;
                    source.x.flush()?;
                    return Ok(());
                }
                source.tell(to, atoms.XdndDrop, [me, 0, CURRENT_TIME, 0, 0])?;
                dropped = Some(Instant::now());
            }
        }
        source.x.flush()?;
        std::thread::sleep(LOOK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_written_as_addresses() {
        let list = uri_list(&["/a/b c#1.txt".into(), "/å".into()]);
        assert_eq!(list, b"file:///a/b%20c%231.txt\r\nfile:///%C3%A5\r\n");
    }
}
