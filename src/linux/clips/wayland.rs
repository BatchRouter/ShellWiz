//! The way in our own window manager: it shows the clipboard to the shell
//! alone, on a connection of its own.

use super::{IMAGE, PATIENCE, TEXTS, locked, ready, skip, text, wait, x11::Direct};
use crate::clips::{
    Copied,
    list::{Content, PICTURE_MOST, TEXT_MOST},
};
use std::{
    fs::File,
    io::{self, ErrorKind, PipeReader, Read, Write},
    os::{
        fd::{AsFd, AsRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Instant,
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy as _, QueueHandle,
    backend::WaylandError,
    event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry::WlRegistry, wl_seat::WlSeat},
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self as device_v1, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self as offer_v1, ExtDataControlOfferV1},
    ext_data_control_source_v1::{self as source_v1, ExtDataControlSourceV1},
};

/// Marks what the shell offers itself, which is not news.
const OWN: &str = "application/x-shellwiz-own";

/// The types an offer names, filled before it becomes the clipboard.
type Types = Mutex<Vec<String>>;

#[derive(Default)]
struct Heard {
    /// What became the clipboard and was not looked at yet.
    new: Option<ExtDataControlOfferV1>,
}

/// Listens until the last of these is gone.
#[derive(Clone)]
pub struct Listener(Arc<Own>);

struct Own {
    connection: Connection,
    manager: ExtDataControlManagerV1,
    device: ExtDataControlDeviceV1,
    queue: QueueHandle<Heard>,
    /// Closing this end stops the thread.
    _stop: UnixStream,
}

impl Listener {
    pub fn start() -> Result<Self, String> {
        let failed =
            |error: &dyn std::fmt::Display| format!("The clipboard cannot be read here. {error}");
        let (own, queue, heard, stopped) = connect().map_err(|error| failed(&error))?;
        let connection = own.connection.clone();
        let direct = Direct::connect();
        thread::Builder::new()
            .name("shellwiz-clips".into())
            .spawn(move || {
                if let Err(error) = listen(&connection, queue, heard, &stopped, direct.as_ref()) {
                    crate::log(&format!("Clipboard: {error}"));
                }
            })
            .map_err(|error| failed(&error))?;
        Ok(Self(Arc::new(own)))
    }

    /// Puts this on the clipboard until something else is copied.
    pub fn offer(&self, content: &Content) -> Result<(), String> {
        let own = &self.0;
        let source = own.manager.create_data_source(&own.queue, content.clone());
        for kind in offered_as(content) {
            source.offer((*kind).into());
        }
        source.offer(OWN.into());
        own.device.set_selection(Some(&source));
        own.connection.flush().map_err(|error| error.to_string())
    }
}

type Started = (Own, EventQueue<Heard>, Heard, UnixStream);

fn connect() -> Result<Started, Box<dyn std::error::Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Heard>(&connection)?;
    let handle = queue.handle();
    let seat: WlSeat = globals.bind(&handle, 1..=1, ())?;
    let manager: ExtDataControlManagerV1 = globals.bind(&handle, 1..=1, ())?;
    let device = manager.get_data_device(&seat, &handle, ());
    let mut heard = Heard::default();
    // What was copied before now is left alone, as on an X session.
    queue.roundtrip(&mut heard)?;
    if let Some(old) = heard.new.take() {
        old.destroy();
    }
    let (stop, stopped) = UnixStream::pair()?;
    let own = Own {
        connection,
        manager,
        device,
        queue: handle,
        _stop: stop,
    };
    Ok((own, queue, heard, stopped))
}

fn listen(
    connection: &Connection,
    mut queue: EventQueue<Heard>,
    mut heard: Heard,
    stopped: &UnixStream,
    direct: Option<&Direct>,
) -> Result<(), Box<dyn std::error::Error>> {
    loop {
        queue.dispatch_pending(&mut heard)?;
        if let Some(offer) = heard.new.take() {
            if let Some(copied) = copied(connection, &offer, direct) {
                crate::clips::copied(copied);
            }
            offer.destroy();
            continue;
        }
        connection.flush()?;
        let Some(events) = queue.prepare_read() else {
            continue;
        };
        let socket = events.connection_fd().as_raw_fd();
        let mut waits = [
            wait(stopped.as_raw_fd(), libc::POLLIN),
            wait(socket, libc::POLLIN),
        ];
        ready(&mut waits, None);
        if waits[0].revents != 0 {
            return Ok(());
        }
        if waits[1].revents != 0 {
            match events.read() {
                Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
                read => drop(read?),
            }
        }
    }
}

/// What this offer holds, when it is to be kept.
fn copied(
    connection: &Connection,
    offer: &ExtDataControlOfferV1,
    direct: Option<&Direct>,
) -> Option<Copied> {
    let names = offer.data::<Types>()?;
    let names = names.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let has = |wanted: &str| names.iter().any(|name| name == wanted);
    if has(OWN) || locked() {
        return None;
    }
    let copied = match direct.and_then(Direct::copied) {
        Some(answer) => answer,
        None => read(connection, offer, &names),
    };
    // Asked again, so that a copy made meanwhile does not hide the mark of
    // this one.
    copied.filter(|_| !direct.is_some_and(Direct::says_leave_it))
}

fn read(
    connection: &Connection,
    offer: &ExtDataControlOfferV1,
    names: &[String],
) -> Option<Copied> {
    let has = |wanted: &str| names.iter().any(|name| name == wanted);
    let ask = |kind: &str, most: usize| -> Option<Vec<u8>> {
        let (from, to) = io::pipe().ok()?;
        offer.receive(kind.into(), to.as_fd());
        connection.flush().ok()?;
        // Only the other program may hold it open, or it never ends.
        drop(to);
        read_all(from, most, Instant::now() + PATIENCE)
    };
    let hint = has(skip::HINT).then(|| ask(skip::HINT, 64)).flatten();
    if skip::by_types(names, hint.as_deref()) {
        return None;
    }
    // Text first: office programs offer a picture of their text as well.
    if let Some(kind) = TEXTS.into_iter().find(|kind| has(kind)) {
        let bytes = ask(kind, TEXT_MOST).filter(|bytes| !bytes.is_empty())?;
        return text(kind, bytes).map(Copied::Text);
    }
    if !has(IMAGE) {
        return None;
    }
    ask(IMAGE, PICTURE_MOST)
        .filter(|bytes| !bytes.is_empty())
        .map(Copied::Png)
}

/// Everything up to the end. Nothing when it is too large or too slow.
fn read_all(mut from: PipeReader, most: usize, until: Instant) -> Option<Vec<u8>> {
    let mut all = Vec::new();
    let mut part = [0; 1 << 14];
    loop {
        let mut waits = [wait(from.as_raw_fd(), libc::POLLIN)];
        if !ready(&mut waits, Some(until)) {
            return None;
        }
        match from.read(&mut part) {
            Ok(0) => return Some(all),
            Ok(length) if all.len() + length <= most => all.extend_from_slice(&part[..length]),
            Ok(_) => return None,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

fn offered_as(content: &Content) -> &'static [&'static str] {
    match content {
        Content::Text(_) => &TEXTS[..3],
        Content::Picture(_) => &[IMAGE],
    }
}

/// Hands an entry to a program that asks, and gives up when it stops reading.
fn write_all(to: OwnedFd, bytes: &[u8]) -> io::Result<()> {
    // SAFETY: the file is ours and stays open for both calls.
    let set = unsafe {
        let flags = libc::fcntl(to.as_raw_fd(), libc::F_GETFL);
        flags != -1 && libc::fcntl(to.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) != -1
    };
    if !set {
        return Err(io::Error::last_os_error());
    }
    let mut to = File::from(to);
    let mut left = bytes;
    let mut until = Instant::now() + PATIENCE;
    while !left.is_empty() {
        let mut waits = [wait(to.as_raw_fd(), libc::POLLOUT)];
        if !ready(&mut waits, Some(until)) {
            return Err(ErrorKind::TimedOut.into());
        }
        match to.write(left) {
            Ok(length) => {
                left = &left[length..];
                until = Instant::now() + PATIENCE;
            }
            Err(error)
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

impl Dispatch<ExtDataControlSourceV1, Content> for Heard {
    fn event(
        _: &mut Self,
        source: &ExtDataControlSourceV1,
        event: source_v1::Event,
        content: &Content,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            source_v1::Event::Send { mime_type, fd } => {
                if !offered_as(content).contains(&mime_type.as_str()) {
                    return;
                }
                let content = content.clone();
                // A slow reader must not stop the listening.
                let sent = thread::Builder::new()
                    .name("shellwiz-paste".into())
                    .spawn(move || {
                        let bytes: &[u8] = match &content {
                            Content::Text(text) => text.as_bytes(),
                            Content::Picture(picture) => &picture.png,
                        };
                        if let Err(error) = write_all(fd, bytes) {
                            crate::log(&format!("Clipboard: not all was pasted: {error}"));
                        }
                    });
                if let Err(error) = sent {
                    crate::log(&format!("Clipboard: {error}"));
                }
            }
            source_v1::Event::Cancelled => source.destroy(),
            _ => {}
        }
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: device_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            device_v1::Event::Selection { id } => {
                if let Some(old) = std::mem::replace(&mut heard.new, id) {
                    old.destroy();
                }
            }
            // What is only marked with the mouse is not a copy.
            device_v1::Event::PrimarySelection { id: Some(offer) } => offer.destroy(),
            _ => {}
        }
    }

    event_created_child!(Heard, ExtDataControlDeviceV1, [
        device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, Types::default()),
    ]);
}

impl Dispatch<ExtDataControlOfferV1, Types> for Heard {
    fn event(
        _: &mut Self,
        _: &ExtDataControlOfferV1,
        event: offer_v1::Event,
        types: &Types,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let offer_v1::Event::Offer { mime_type } = event {
            let mut types = types.lock().unwrap_or_else(PoisonError::into_inner);
            types.push(mime_type);
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Heard {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

wayland_client::delegate_noop!(Heard: ignore WlSeat);
wayland_client::delegate_noop!(Heard: ignore ExtDataControlManagerV1);

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn soon() -> Instant {
        Instant::now() + Duration::from_millis(200)
    }

    #[test]
    fn what_is_too_large_or_never_ends_is_not_read() {
        let (from, mut to) = io::pipe().unwrap();
        to.write_all(b"copied").unwrap();
        drop(to);
        assert_eq!(read_all(from, 6, soon()).as_deref(), Some(&b"copied"[..]));
        let (from, mut to) = io::pipe().unwrap();
        to.write_all(b"copied").unwrap();
        assert_eq!(read_all(from, 5, soon()), None);
        let (from, _open) = io::pipe().unwrap();
        assert_eq!(read_all(from, 5, soon()), None);
    }

    #[test]
    fn a_reader_that_stops_or_leaves_is_given_up() {
        let large = vec![7; 1 << 20];
        let (_stuck, to) = io::pipe().unwrap();
        let error = write_all(to.into(), &large).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::TimedOut);
        let (gone, to) = io::pipe().unwrap();
        drop(gone);
        assert!(write_all(to.into(), &large).is_err());
    }

    #[test]
    fn all_of_an_entry_reaches_a_reader() {
        let large = vec![7; 1 << 20];
        let (from, to) = io::pipe().unwrap();
        let reading = thread::spawn(move || read_all(from, 1 << 20, soon() + PATIENCE));
        write_all(to.into(), &large).unwrap();
        assert_eq!(reading.join().unwrap(), Some(large));
    }
}
