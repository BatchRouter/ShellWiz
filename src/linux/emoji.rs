//! Puts a chosen sign into the app that was in use.

#[path = "emoji/font.rs"]
mod font;
#[path = "emoji/keys.rs"]
pub(crate) mod keys;

pub use font::{Pictures, Reply};

use crate::wm::ours::{self, Ask};
use std::{
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

/// What happened to a sign.
pub enum Sent {
    Typed,
    Copied,
}

/// How long the app gets to have the keyboard again.
const PATIENCE: Duration = Duration::from_secs(1);

/// Signs that are still on their way.
static BUSY: AtomicUsize = AtomicUsize::new(0);

/// The panel does not close when the app gets the keyboard for a moment.
pub fn busy() -> bool {
    BUSY.load(Ordering::Acquire) > 0
}

struct Job {
    sign: &'static str,
    origin: isize,
    panel: isize,
    keep: bool,
}

/// One after the other, in the order they were chosen.
static TYPING: LazyLock<Sender<Job>> = LazyLock::new(|| {
    let (jobs, coming) = mpsc::channel::<Job>();
    thread::spawn(move || {
        for job in coming {
            if let Err(error) = type_into(&job) {
                crate::log(&format!("A sign was not typed: {error}"));
                let sentence = if crate::clips::put(job.sign).is_ok() {
                    "Copied. Paste it with Ctrl+V."
                } else {
                    "The sign could not be typed."
                };
                crate::app::glance::show(crate::app::glance::Glance::keys(sentence.into()));
            }
            if job.keep {
                crate::native::focus(job.panel);
                // The panel has to hear that it has the keyboard again.
                thread::sleep(Duration::from_millis(150));
            }
            BUSY.fetch_sub(1, Ordering::Release);
            crate::native::wake();
        }
    });
    jobs
});

fn type_into(job: &Job) -> Result<(), String> {
    crate::tasks::activate(job.origin)?;
    let until = Instant::now() + PATIENCE;
    let mut keyboard = keys::X11::connect()?;
    while crate::tasks::foreground() != job.origin || keyboard.has_focus(job.panel) {
        if Instant::now() > until {
            return Err("the app did not get the keyboard".into());
        }
        thread::sleep(Duration::from_millis(10));
    }
    // The app has to hear that it has it.
    thread::sleep(Duration::from_millis(60));
    if crate::clips::locked() {
        return Err("the screen is locked".into());
    }
    keys::type_text(&mut keyboard, job.sign)
}

/// Takes back `times` characters with Backspace, types the text and goes
/// `after` characters to the left. The two keys are Backspace and Left.
pub fn type_over(back: u8, times: usize, text: &str, left: u8, after: usize) -> Result<(), String> {
    let mut keyboard = keys::X11::connect()?;
    keys::type_over(&mut keyboard, (back, times), text, (left, after))
}

/// A window of this program, which may have a password field.
fn ours_itself(pid: u32) -> bool {
    let exe = |pid: &str| std::fs::read_link(format!("/proc/{pid}/exe")).ok();
    pid == std::process::id() || (pid != 0 && exe(&pid.to_string()) == exe("self"))
}

fn copy(sign: &str) -> Result<Sent, &'static str> {
    crate::clips::put(sign)
        .map(|()| Sent::Copied)
        .map_err(|error| {
            crate::log(&error);
            "That could not be copied."
        })
}

/// `origin` is the window that was in use and its process, `panel` the window
/// of the panel.
pub fn insert(
    sign: &'static str,
    origin: Option<(isize, u32)>,
    panel: isize,
    keep: bool,
) -> Result<Sent, &'static str> {
    if crate::clips::locked() {
        return Err("Nothing is typed while the screen is locked.");
    }
    let Some((origin, _)) = origin.filter(|(_, pid)| !ours_itself(*pid)) else {
        return copy(sign);
    };
    if let Some(ours) = ours::get() {
        let id = origin as u64;
        let takes = ours
            .desk()
            .windows
            .iter()
            .any(|w| w.id == id && w.takes_text);
        let ask = Ask::Type {
            id,
            text: sign.into(),
        };
        if !takes || ours.ask(&ask).is_err() {
            return copy(sign);
        }
        if keep {
            BUSY.fetch_add(1, Ordering::Release);
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(250));
                crate::native::focus(panel);
                thread::sleep(Duration::from_millis(150));
                BUSY.fetch_sub(1, Ordering::Release);
                crate::native::wake();
            });
        }
        return Ok(Sent::Typed);
    }
    // Other Wayland desktops let no program type into another.
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return copy(sign);
    }
    BUSY.fetch_add(1, Ordering::Release);
    let job = Job {
        sign,
        origin,
        panel,
        keep,
    };
    TYPING.send(job).map(|()| Sent::Typed).map_err(|_| {
        BUSY.fetch_sub(1, Ordering::Release);
        "The sign could not be typed."
    })
}
