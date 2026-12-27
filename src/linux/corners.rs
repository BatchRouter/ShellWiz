//! Watches the pointer for the corners of the screen. Our own window manager
//! does it by itself. Elsewhere the X server says when the mouse moves, and
//! nothing runs while it lies still.
use super::watch::{Next, Watch, corner};
use crate::{
    displays,
    layouts::Bounds,
    wm::ours::{self, messages::Ask},
};
use std::{
    error::Error,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection as _,
    protocol::{
        Event,
        randr::{self, ConnectionExt as _},
        xinput::{self, ConnectionExt as _, XIEventMask},
        xproto::{ConnectionExt as _, KeyButMask},
    },
    rust_connection::RustConnection,
};

/// A mouse can report a thousand movements a second.
const STEP: Duration = Duration::from_millis(30);

type Wanted = ([bool; 4], Duration);
static WANTED: Mutex<Wanted> = Mutex::new(([false; 4], Duration::ZERO));
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn listen(on: [bool; 4], rest: Duration) {
    let any = on.contains(&true);
    let mut wanted = WANTED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(ours) = ours::get() {
        let ask = Ask::Corners {
            on,
            rest: rest.as_millis() as u64,
        };
        if *wanted != (on, rest) && ours.ask(&ask).is_ok() {
            *wanted = (on, rest);
        }
        return;
    }
    *wanted = (on, rest);
    drop(wanted);
    if any && !RUNNING.swap(true, Ordering::AcqRel) {
        let _ = thread::Builder::new()
            .name("corners".into())
            .spawn(|| match watch() {
                Ok(()) => RUNNING.store(false, Ordering::Release),
                // Another try would fail in the same way.
                Err(error) => crate::log(&format!("The screen corners cannot be watched: {error}")),
            });
    }
}

fn areas() -> Vec<Bounds> {
    let displays = displays::all().unwrap_or_default();
    let areas = displays.into_iter().map(|display| display.bounds);
    areas
        .map(|area| [area.left, area.top, area.right, area.bottom])
        .collect()
}

/// Runs until no corner does anything any more.
fn watch() -> Result<(), Box<dyn Error>> {
    let (connection, screen) = RustConnection::connect(None)?;
    let root = connection.setup().roots[screen].root;
    connection.xinput_xi_query_version(2, 2)?.reply()?;
    let mask = xinput::EventMask {
        deviceid: xinput::Device::ALL_MASTER.into(),
        mask: vec![XIEventMask::RAW_MOTION],
    };
    connection.xinput_xi_select_events(root, &[mask])?.check()?;
    connection
        .randr_select_input(root, randr::NotifyMask::SCREEN_CHANGE)?
        .check()?;
    let (mut watch, mut displays) = (Watch::default(), areas());
    let mut event = Some(connection.wait_for_event()?);
    loop {
        while let Some(heard) = event {
            if matches!(heard, Event::RandrScreenChangeNotify(_)) {
                displays = areas();
            }
            event = connection.poll_for_event()?;
        }
        let (on, rest) = *WANTED.lock().unwrap_or_else(PoisonError::into_inner);
        if !on.contains(&true) {
            return Ok(());
        }
        let pointer = connection.query_pointer(root)?.reply()?;
        let here = corner(&displays, pointer.root_x.into(), pointer.root_y.into());
        let here = here.filter(|corner| on[*corner]);
        let held = u16::from(pointer.mask) & buttons() != 0;
        let next = watch.look(here, held, rest, Instant::now());
        if let Next::Start(corner) = next {
            super::entered(corner, crate::notices::filled());
        }
        thread::sleep(STEP);
        event = match next {
            Next::Wait(_) => connection.poll_for_event()?,
            _ => Some(connection.wait_for_event()?),
        };
    }
}

fn buttons() -> u16 {
    [
        KeyButMask::BUTTON1,
        KeyButMask::BUTTON2,
        KeyButMask::BUTTON3,
    ]
    .into_iter()
    .fold(0, |all, button| all | u16::from(button))
}
