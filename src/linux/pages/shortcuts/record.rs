//! Listening for a new key combination.

use super::*;

/// What came of listening for a new combination.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    Keys(String),
    Cancelled,
    /// A key that is needed for typing, without a modifier that frees it.
    Typing,
    Failed(&'static str),
}

/// The name the desktop uses for a key symbol.
fn key_name(symbol: u32) -> Option<String> {
    // The library knows several names for these; this is the one in use.
    let fixed = match symbol {
        0xff55 => "Page_Up",
        0xff56 => "Page_Down",
        0xff9a => "KP_Page_Up",
        0xff9b => "KP_Page_Down",
        _ => "",
    };
    if !fixed.is_empty() {
        return Some(fixed.into());
    }
    let name = Keysym::new(symbol).name()?;
    Some(match name.strip_prefix("XF86XK_") {
        Some(rest) => format!("XF86{rest}"),
        None => name.strip_prefix("XK_").unwrap_or(name).to_owned(),
    })
}

pub(super) fn accelerator(state: u16, symbol: u32) -> Option<String> {
    let mut text: String = MODIFIERS
        .iter()
        .filter(|(bit, ..)| state & bit != 0)
        .map(|(_, written, _)| *written)
        .collect();
    text.push_str(&key_name(symbol)?);
    Some(text)
}

/// Keys a person types or edits with must not be taken away on their own.
fn needed_for_typing(state: u16, symbol: u32) -> bool {
    if state & (CTRL | ALT | SUPER) != 0 {
        return false;
    }
    let printable =
        (0x20..0xfe00).contains(&symbol) || (0x0100_0000..0x0200_0000).contains(&symbol);
    let editing = [0xff08, 0xff09, 0xff0d, 0xffff, 0xff63].contains(&symbol);
    // Home, arrows and pages, and the whole number pad.
    let moving = (0xff50..=0xff57).contains(&symbol) || (0xff80..=0xffb9).contains(&symbol);
    printable || editing || moving
}

/// Follows key presses until they make a combination.
#[derive(Default)]
pub(super) struct Chord {
    /// Super pressed with nothing else.
    lone: Option<(u8, u32)>,
    main: Option<(u8, u16, u32)>,
}

impl Chord {
    pub(super) fn press(&mut self, key: u8, state: u16, symbol: u32) {
        // Caps Lock and Num Lock change nothing.
        if [0xff7f, 0xffe5, 0xffe6].contains(&symbol) {
            return;
        }
        let state = state & (SHIFT | CTRL | ALT | SUPER);
        let modifier = (0xffe1..=0xffee).contains(&symbol) || (0xfe01..=0xfe13).contains(&symbol);
        if modifier {
            if self.lone.is_some_and(|(held, _)| held == key) {
                return;
            }
            let is_super = symbol == 0xffeb || symbol == 0xffec;
            let alone = is_super && state == 0 && self.lone.is_none() && self.main.is_none();
            self.lone = alone.then_some((key, symbol));
        } else if symbol != 0 {
            self.lone = None;
            self.main = Some((key, state, symbol));
        }
    }

    /// The answer, once the key that completes it comes up again.
    pub(super) fn release(&mut self, key: u8) -> Option<Heard> {
        let (state, symbol) = match (self.main, self.lone) {
            (Some((held, state, symbol)), _) if held == key => (state, symbol),
            (None, Some((held, symbol))) if held == key => (0, symbol),
            _ => return None,
        };
        *self = Self::default();
        Some(match accelerator(state, symbol) {
            _ if state == 0 && symbol == 0xff1b => Heard::Cancelled,
            _ if needed_for_typing(state, symbol) => Heard::Typing,
            Some(keys) => Heard::Keys(keys),
            None => Heard::Failed("That key has no name the desktop can use."),
        })
    }
}

const LONGEST: Duration = Duration::from_secs(10);

/// The page is gone when it has not been drawn for this long.
const SILENCE: Duration = Duration::from_secs(1);

/// The keyboard is held while this lives, at most for ten seconds.
pub struct Recorder {
    heard: Receiver<Heard>,
    drawn: Arc<Mutex<Instant>>,
    stop: Arc<AtomicBool>,
}

impl Recorder {
    pub fn start(ctx: &egui::Context) -> Self {
        let (sender, heard) = mpsc::channel();
        let drawn = Arc::new(Mutex::new(Instant::now()));
        let stop = Arc::new(AtomicBool::new(false));
        let (ctx, viewport) = (ctx.clone(), ctx.viewport_id());
        let (seen, stopped) = (drawn.clone(), stop.clone());
        thread::spawn(move || {
            let waiting = || {
                !stopped.load(Ordering::Relaxed)
                    && seen.lock().is_ok_and(|at| at.elapsed() < SILENCE)
            };
            let answer = listen(&waiting, &sender).err();
            if let Some(error) = answer {
                let _ = sender.send(Heard::Failed(error));
            }
            ctx.request_repaint_of(viewport);
        });
        Self { heard, drawn, stop }
    }

    /// Call this on every frame that shows the recording.
    pub fn poll(&self) -> Option<Heard> {
        if let Ok(mut drawn) = self.drawn.lock() {
            *drawn = Instant::now();
        }
        match self.heard.try_recv() {
            Ok(heard) => Some(heard),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Heard::Cancelled),
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

const NO_KEYBOARD: &str = "The keyboard could not be read.";

/// Holds the keyboard on a connection of its own until there is an answer.
/// Closing the connection releases everything, however this returns.
fn listen(waiting: &dyn Fn() -> bool, answer: &mpsc::Sender<Heard>) -> Result<(), &'static str> {
    let broken = |_| NO_KEYBOARD;
    let (connection, screen) = x11rb::connect(None).map_err(|_| NO_KEYBOARD)?;
    let setup = connection.setup();
    let root = setup.roots[screen].root;
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let map = connection
        .get_keyboard_mapping(first, last - first + 1)
        .map_err(broken)?
        .reply()
        .map_err(|_| NO_KEYBOARD)?;
    let width = usize::from(map.keysyms_per_keycode).max(1);
    let symbol = |key: u8| {
        let row = usize::from(key.saturating_sub(first));
        map.keysyms.get(row * width).copied().unwrap_or_default()
    };
    // A click anywhere ends the recording.
    let clicks = xinput::EventMask {
        deviceid: xinput::Device::ALL_MASTER.into(),
        mask: vec![XIEventMask::RAW_BUTTON_PRESS],
    };
    if let Ok(cookie) = connection.xinput_xi_query_version(2, 2)
        && cookie.reply().is_ok()
    {
        let _ = connection.xinput_xi_select_events(root, &[clicks]);
    }
    let started = Instant::now();
    loop {
        let status = connection
            .grab_keyboard(
                false,
                root,
                x11rb::CURRENT_TIME,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
            .map_err(broken)?
            .reply()
            .map_err(|_| NO_KEYBOARD)?
            .status;
        if status == GrabStatus::SUCCESS {
            break;
        }
        if started.elapsed() > SILENCE || !waiting() {
            return Err("Another program is holding the keyboard. Close its menu and try again.");
        }
        thread::sleep(Duration::from_millis(30));
    }
    // The taskbar opens Start on a lone Super press unless someone holds that
    // key, so hold it too. The desktop may hold it already.
    for row in first..=last {
        if matches!(symbol(row), 0xffeb | 0xffec)
            && let Ok(cookie) = connection.grab_key(
                false,
                root,
                ModMask::ANY,
                row,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
        {
            let _ = cookie.check();
        }
    }
    let mut chord = Chord::default();
    let heard = 'listen: loop {
        while let Some(event) = connection.poll_for_event().map_err(|_| NO_KEYBOARD)? {
            match event {
                Event::KeyPress(event) => {
                    chord.press(event.detail, event.state.into(), symbol(event.detail));
                }
                Event::KeyRelease(event) => {
                    if let Some(heard) = chord.release(event.detail) {
                        break 'listen heard;
                    }
                }
                Event::XinputRawButtonPress(event) if event.detail <= 3 => {
                    break 'listen Heard::Cancelled;
                }
                _ => {}
            }
        }
        if started.elapsed() >= LONGEST || !waiting() {
            break Heard::Cancelled;
        }
        thread::sleep(Duration::from_millis(10));
    };
    let _ = connection.ungrab_keyboard(x11rb::CURRENT_TIME);
    // Waits until the server has let go, then tells the page.
    let _ = connection.get_input_focus().map(|cookie| cookie.reply());
    let _ = answer.send(heard);
    // The taskbar looks at Super just after it comes up.
    thread::sleep(Duration::from_millis(200));
    Ok(())
}
