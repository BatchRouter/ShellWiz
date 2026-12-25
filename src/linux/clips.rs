//! Hears about copies from the X server, reads them and offers a chosen one.
//! Our own window manager passes the clipboard on to Wayland apps.

use super::{
    Copied,
    list::{Content, PICTURE_MOST, TEXT_MOST},
    skip,
};
use crate::wm::ours;
use std::{
    collections::VecDeque,
    os::fd::AsRawFd,
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
        xfixes::{ConnectionExt as _, SelectionEvent, SelectionEventMask},
        xproto::{
            Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask,
            PropMode, Property, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
            SelectionRequestEvent, Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};
use zbus::blocking::{Connection as Bus, Proxy};

/// How long a program gets to hand over what it has.
const PATIENCE: Duration = Duration::from_secs(2);
const IMAGE: &str = "image/png";
/// So soon after an owner is gone, the next one only holds what it had.
const TAKE_OVER: Duration = Duration::from_millis(500);
const TEXTS: [&str; 4] = [
    "UTF8_STRING",
    "text/plain;charset=utf-8",
    "text/plain",
    "STRING",
];

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        INCR,
        WIZ_CLIP_A,
        WIZ_CLIP_B,
        WIZ_CLIP_STOP,
    }
}

struct Shared {
    connection: RustConnection,
    window: Window,
    atoms: Atoms,
    offered: Mutex<Option<Content>>,
}

/// Listens until the last of these is gone.
#[derive(Clone)]
pub struct Listener(Arc<Stop>);

struct Stop(Arc<Shared>);

impl Drop for Stop {
    fn drop(&mut self) {
        let shared = &self.0;
        let stop = ClientMessageEvent::new(32, shared.window, shared.atoms.WIZ_CLIP_STOP, [0; 5]);
        let sent = shared
            .connection
            .send_event(false, shared.window, EventMask::NO_EVENT, stop);
        if sent.is_err() || shared.connection.flush().is_err() {
            crate::log("The clipboard listener could not be stopped.");
        }
    }
}

impl Listener {
    pub fn start() -> Result<Self, String> {
        let shared = Arc::new(
            connect().map_err(|error| format!("The clipboard cannot be read here. {error}"))?,
        );
        let listening = shared.clone();
        thread::Builder::new()
            .name("shellwiz-clips".into())
            .spawn(move || Reader::new(&listening).listen())
            .map_err(|error| error.to_string())?;
        Ok(Self(Arc::new(Stop(shared))))
    }

    /// Puts this on the clipboard until something else is copied.
    pub fn offer(&self, content: &Content) -> Result<(), String> {
        let shared = &self.0.0;
        *shared
            .offered
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(content.clone());
        shared
            .connection
            .set_selection_owner(shared.window, shared.atoms.CLIPBOARD, CURRENT_TIME)
            .map_err(|error| error.to_string())?;
        shared.connection.flush().map_err(|error| error.to_string())
    }
}

fn connect() -> Result<Shared, Box<dyn std::error::Error>> {
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots[screen].root;
    let atoms = Atoms::new(&connection)?.reply()?;
    let window = connection.generate_id()?;
    let heard = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    connection
        .create_window(
            0,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &heard,
        )?
        .check()?;
    connection.xfixes_query_version(5, 0)?.reply()?;
    connection
        .xfixes_select_selection_input(
            window,
            atoms.CLIPBOARD,
            SelectionEventMask::SET_SELECTION_OWNER
                | SelectionEventMask::SELECTION_WINDOW_DESTROY
                | SelectionEventMask::SELECTION_CLIENT_CLOSE,
        )?
        .check()?;
    Ok(Shared {
        connection,
        window,
        atoms,
        offered: Mutex::default(),
    })
}

struct Reader<'a> {
    shared: &'a Shared,
    /// What arrived while an answer was waited for.
    later: VecDeque<Event>,
    reads: u32,
    /// When the program that had the clipboard went away.
    lost: Option<Instant>,
}

impl<'a> Reader<'a> {
    fn new(shared: &'a Shared) -> Self {
        Self {
            shared,
            later: VecDeque::new(),
            reads: 0,
            lost: None,
        }
    }

    fn listen(mut self) {
        let shared = self.shared;
        loop {
            let event = match self.later.pop_front() {
                Some(event) => event,
                None => match shared.connection.wait_for_event() {
                    Ok(event) => event,
                    Err(error) => return crate::log(&format!("Clipboard: {error}")),
                },
            };
            match event {
                Event::XfixesSelectionNotify(news)
                    if news.subtype != SelectionEvent::SET_SELECTION_OWNER =>
                {
                    self.lost = Some(Instant::now());
                }
                Event::XfixesSelectionNotify(news) => {
                    // A window manager keeps what a closed program had, but not
                    // the mark of a password, and what was removed stays so.
                    let lost = self.lost.take().map(|at| at.elapsed());
                    if !taken_over(lost)
                        && news.owner != shared.window
                        && news.owner != NONE
                        && !locked()
                        && let Some(copied) = self.read(news.selection_timestamp)
                    {
                        super::copied(copied);
                    }
                }
                Event::SelectionRequest(asked) => {
                    if let Err(error) = shared.answer(&asked) {
                        crate::log(&format!("Clipboard: {error}"));
                    }
                }
                Event::SelectionClear(_) => {
                    *shared
                        .offered
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner) = None;
                }
                Event::ClientMessage(message) if message.type_ == shared.atoms.WIZ_CLIP_STOP => {
                    return;
                }
                _ => {}
            }
        }
    }

    fn read(&mut self, time: u32) -> Option<Copied> {
        let atoms = self.shared.atoms;
        let targets = self.convert(atoms.TARGETS, time, 1 << 16)?;
        let offered: Vec<(Atom, String)> = targets
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| u32::from_ne_bytes(*bytes))
            .filter_map(|atom| {
                let name = self.shared.connection.get_atom_name(atom).ok()?;
                let name = String::from_utf8_lossy(&name.reply().ok()?.name).into_owned();
                Some((atom, name))
            })
            .collect();
        let names: Vec<String> = offered.iter().map(|(_, name)| name.clone()).collect();
        let atom = |wanted: &str| {
            let found = offered.iter().find(|(_, name)| name == wanted);
            found.map(|(atom, _)| *atom)
        };
        let hint = atom(skip::HINT).and_then(|hint| self.convert(hint, time, 64));
        if skip::by_types(&names, hint.as_deref()) {
            return None;
        }
        // Text first: office programs offer a picture of their text as well.
        if let Some((name, target)) = TEXTS.into_iter().find_map(|name| Some((name, atom(name)?))) {
            let bytes = self.convert(target, time, TEXT_MOST)?;
            let text = if name == "STRING" {
                // Latin-1: each byte is the number of its character.
                bytes.into_iter().map(char::from).collect()
            } else {
                String::from_utf8(bytes).ok()?
            };
            return Some(Copied::Text(text));
        }
        let picture = atom(IMAGE)?;
        self.convert(picture, time, PICTURE_MOST).map(Copied::Png)
    }

    /// Asks the owner for one type. Nothing when it is too large or too slow.
    fn convert(&mut self, target: Atom, time: u32, most: usize) -> Option<Vec<u8>> {
        let shared = self.shared;
        let (connection, window) = (&shared.connection, shared.window);
        // A late answer to an earlier question must not land in this one.
        self.reads = self.reads.wrapping_add(1);
        let place = if self.reads.is_multiple_of(2) {
            shared.atoms.WIZ_CLIP_A
        } else {
            shared.atoms.WIZ_CLIP_B
        };
        connection.delete_property(window, place).ok()?;
        connection
            .convert_selection(window, shared.atoms.CLIPBOARD, target, place, time)
            .ok()?;
        connection.flush().ok()?;
        let until = Instant::now() + PATIENCE;
        loop {
            match self.next(until)? {
                Event::SelectionNotify(told) if told.target == target && told.time == time => {
                    if told.property != place {
                        return None;
                    }
                    break;
                }
                Event::PropertyNotify(_) | Event::SelectionNotify(_) => {}
                other => self.later.push_back(other),
            }
        }
        let (kind, mut data) = self.take(place, most)?;
        if kind != shared.atoms.INCR {
            return Some(data);
        }
        // It comes in parts. An empty one is the end.
        data.clear();
        loop {
            match self.next(until)? {
                Event::PropertyNotify(told)
                    if told.atom == place && told.state == Property::NEW_VALUE =>
                {
                    let (_, part) = self.take(place, most - data.len())?;
                    if part.is_empty() {
                        return Some(data);
                    }
                    data.extend(part);
                }
                Event::PropertyNotify(_) => {}
                other => self.later.push_back(other),
            }
        }
    }

    /// Reads a property and deletes it, which asks for the next part.
    fn take(&self, place: Atom, most: usize) -> Option<(Atom, Vec<u8>)> {
        let words = u32::try_from(most / 4 + 1).ok()?;
        let reply = self
            .shared
            .connection
            .get_property(true, self.shared.window, place, AtomEnum::ANY, 0, words)
            .ok()?
            .reply()
            .ok()?;
        (reply.bytes_after == 0 && reply.value.len() <= most).then_some((reply.type_, reply.value))
    }

    fn next(&self, until: Instant) -> Option<Event> {
        let connection = &self.shared.connection;
        loop {
            if let Some(event) = connection.poll_for_event().ok()? {
                return Some(event);
            }
            let left = until.checked_duration_since(Instant::now())?;
            let mut wait = libc::pollfd {
                fd: connection.stream().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: one valid entry, and the connection keeps the file open.
            if unsafe { libc::poll(&mut wait, 1, left.as_millis() as i32 + 1) } == 0 {
                return None;
            }
        }
    }
}

impl Shared {
    fn atom(&self, name: &str) -> Result<Atom, Box<dyn std::error::Error>> {
        let reply = self.connection.intern_atom(false, name.as_bytes())?;
        Ok(reply.reply()?.atom)
    }

    /// Another program asks for the entry that was chosen.
    fn answer(&self, asked: &SelectionRequestEvent) -> Result<(), Box<dyn std::error::Error>> {
        let offered = self.offered.lock().unwrap_or_else(PoisonError::into_inner);
        let (names, data): (&[&str], &[u8]) = match offered.as_ref() {
            Some(Content::Text(text)) => (&TEXTS[..3], text.as_bytes()),
            Some(Content::Picture(picture)) => (&[IMAGE], &picture.png),
            None => (&[], &[]),
        };
        let kinds = names
            .iter()
            .map(|name| self.atom(name))
            .collect::<Result<Vec<_>, _>>()?;
        // Old programs name no place.
        let place = if asked.property == NONE {
            asked.target
        } else {
            asked.property
        };
        let (mode, to) = (PropMode::REPLACE, asked.requestor);
        let fits = data.len() + 64 < self.connection.maximum_request_bytes();
        let done = if asked.target == self.atoms.TARGETS && !kinds.is_empty() {
            let mut all = vec![self.atoms.TARGETS];
            all.extend(&kinds);
            self.connection
                .change_property32(mode, to, place, AtomEnum::ATOM, &all)?;
            place
        } else if kinds.contains(&asked.target) && fits {
            self.connection
                .change_property8(mode, to, place, asked.target, data)?;
            place
        } else {
            NONE
        };
        let notify = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: asked.time,
            requestor: to,
            selection: asked.selection,
            target: asked.target,
            property: done,
        };
        self.connection
            .send_event(false, to, EventMask::NO_EVENT, notify)?;
        Ok(self.connection.flush()?)
    }
}

fn taken_over(lost: Option<Duration>) -> bool {
    lost.is_some_and(|since| since < TAKE_OVER)
}

fn locked() -> bool {
    if let Some(ours) = ours::get() {
        return ours.desk().locked;
    }
    // Other desktops say so on the session bus.
    let Ok(bus) = Bus::session() else {
        return false;
    };
    ["org.cinnamon", "org.gnome", "org.freedesktop"]
        .into_iter()
        .any(|owner| screen_saver_on(&bus, owner))
}

fn screen_saver_on(bus: &Bus, owner: &str) -> bool {
    let name = format!("{owner}.ScreenSaver");
    let path = format!("/{}/ScreenSaver", owner.replace('.', "/"));
    let daemon = Proxy::new(
        bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    );
    // Asking a name that nobody has would start a screen saver.
    let running =
        daemon.and_then(|daemon| daemon.call::<_, _, bool>("NameHasOwner", &name.as_str()));
    running.unwrap_or(false)
        && Proxy::new(bus, name.as_str(), path, name.as_str())
            .and_then(|saver| saver.call::<_, _, bool>("GetActive", &()))
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_closed_program_had_is_not_read_again() {
        assert!(taken_over(Some(Duration::ZERO)));
        assert!(!taken_over(Some(TAKE_OVER)));
        assert!(!taken_over(None));
    }
}
