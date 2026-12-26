//! The pictures of the video, decoded by a program of its own. They are read
//! at the pace of the video, so that the program waits when nothing is read
//! and costs nothing then.
use crate::video::{self, Info};
use eframe::egui::{ColorImage, Context};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Condvar, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

const PROGRAM: &str = "gst-launch-1.0";
/// A file that has not given a picture by now will not.
const PATIENCE: &str = "20";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The file is not there, or is not a file.
    Gone,
    /// The program that plays is not installed.
    NoPlayer,
    /// The part that reads this kind of video is not installed.
    NoDecoder,
    Broken,
}

impl Trouble {
    pub fn sentence(self) -> &'static str {
        match self {
            Self::Gone => "The video is gone, so the picture from before is shown.",
            Self::NoPlayer => "Playing videos needs a part that is not installed.",
            Self::NoDecoder => "This kind of video needs a part that is not installed.",
            Self::Broken => "The video cannot be played, so the picture from before is shown.",
        }
    }
}

/// Only ordinary files: a pipe or device would never finish.
fn open(path: &Path) -> Result<File, Trouble> {
    std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .and_then(|_| File::open(path).ok())
        .ok_or(Trouble::Gone)
}

/// The start of every pipeline: the video alone, never its sound, the right
/// way up. The file comes in as input, so its name never matters.
const HEAD: [&str; 9] = [
    "fdsrc",
    "fd=0",
    "!",
    "decodebin",
    "caps=video/x-raw",
    "expose-all-streams=false",
    "!",
    "videoflip",
    "video-direction=auto",
];

pub fn probe(path: &Path) -> Result<Info, Trouble> {
    let file = open(path)?;
    let done = Command::new("timeout")
        .args([PATIENCE, PROGRAM, "-v"])
        .args(HEAD)
        .args(["!", "fakesink", "num-buffers=1", "silent=true"])
        .env("LC_ALL", "C")
        .stdin(file)
        .output()
        .map_err(|_| Trouble::NoPlayer)?;
    let said = String::from_utf8_lossy(&done.stdout);
    match video::info(&said) {
        Some(info) if done.status.success() => Ok(info),
        _ => Err(trouble(
            done.status.code(),
            &String::from_utf8_lossy(&done.stderr),
        )),
    }
}

fn trouble(code: Option<i32>, errors: &str) -> Trouble {
    if code == Some(127) || errors.contains("no element") {
        Trouble::NoPlayer
    } else if errors.contains("missing a plug-in") || errors.contains("missing decoder") {
        Trouble::NoDecoder
    } else {
        Trouble::Broken
    }
}

/// One run through the video.
struct Run(Child);

impl Run {
    fn start(path: &Path, [width, height]: [u32; 2], rate: f32) -> Result<Self, Trouble> {
        let file = open(path)?;
        let most = format!("max-rate={}", rate.ceil() as u32);
        let shape =
            format!("video/x-raw,format=RGBA,width={width},height={height},pixel-aspect-ratio=1/1");
        Command::new(PROGRAM)
            .arg("-q")
            .args(HEAD)
            .args(["!", "videorate", "drop-only=true", &most])
            .args(["!", "videoscale", "!", "videoconvert", "!", &shape])
            .args(["!", "fdsink", "fd=1", "sync=false"])
            .stdin(file)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map(Self)
            .map_err(|_| Trouble::NoPlayer)
    }

    /// False at the end.
    fn read(&mut self, picture: &mut [u8]) -> bool {
        let output = self.0.stdout.as_mut();
        output.is_some_and(|output| output.read_exact(picture).is_ok())
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Default)]
struct State {
    playing: bool,
    over: bool,
    /// The newest picture, until it is taken.
    picture: Option<ColorImage>,
    trouble: Option<Trouble>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits while it stands still. False when it is over.
    fn go(&self) -> bool {
        let mut state = self.state();
        while !state.playing && !state.over {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        !state.over
    }
}

/// Plays one file in a loop until it is dropped. The first picture comes also
/// while it stands still, as the still picture.
pub struct Player(Arc<Shared>);

impl Player {
    pub fn new(path: PathBuf, most: f32, ctx: Context) -> Self {
        let shared = Arc::new(Shared::default());
        let own = shared.clone();
        thread::spawn(move || {
            if let Err(trouble) = run(&path, most, &own, &ctx) {
                crate::log(&format!("Video {}: {trouble:?}", path.display()));
                own.state().trouble = Some(trouble);
                ctx.request_repaint();
            }
        });
        Self(shared)
    }

    pub fn set_playing(&self, playing: bool) {
        self.0.state().playing = playing;
        self.0.changed.notify_all();
    }

    pub fn picture(&self) -> Option<ColorImage> {
        self.0.state().picture.take()
    }

    pub fn trouble(&self) -> Option<Trouble> {
        self.0.state().trouble
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.0.state().over = true;
        self.0.changed.notify_all();
    }
}

fn run(path: &Path, most: f32, shared: &Shared, ctx: &Context) -> Result<(), Trouble> {
    let info = probe(path)?;
    let size = info.drawn();
    let rate = info.pace(most);
    crate::log(&format!(
        "Video: {}x{} shown as {}x{} at {rate:.0} pictures a second.",
        info.size[0], info.size[1], size[0], size[1]
    ));
    let period = Duration::from_secs_f32(1.0 / rate);
    let shape = size.map(|side| side as usize);
    let mut bytes = vec![0; shape[0] * shape[1] * 4];
    let mut current = Run::start(path, size, rate)?;
    // The next round is made ready before the end, so that the loop has no gap.
    let mut next: Option<Run> = None;
    let (mut read, mut length) = (0_u64, None);
    let mut due = Instant::now();
    loop {
        if !current.read(&mut bytes) {
            // A round without a single picture would go on for ever.
            if read == 0 {
                return Err(Trouble::Broken);
            }
            length = Some(read);
            read = 0;
            current = match next.take() {
                Some(next) => next,
                None => Run::start(path, size, rate)?,
            };
            continue;
        }
        read += 1;
        if next.is_none() && length.is_some_and(|length| read + rate as u64 == length) {
            next = Run::start(path, size, rate).ok();
        }
        {
            let mut state = shared.state();
            if state.over {
                return Ok(());
            }
            state.picture = Some(ColorImage::from_rgba_premultiplied(shape, &bytes));
        }
        ctx.request_repaint();
        thread::sleep(due.saturating_duration_since(Instant::now()));
        if !shared.go() {
            return Ok(());
        }
        // A late picture is not caught up with.
        due = (due + period).max(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_went_wrong_is_told_apart() {
        let missing = "ERROR: Your GStreamer installation is missing a plug-in.";
        assert_eq!(trouble(Some(1), missing), Trouble::NoDecoder);
        assert_eq!(trouble(Some(127), ""), Trouble::NoPlayer);
        assert_eq!(
            trouble(
                Some(1),
                "WARNING: erroneous pipeline: no element \"videoflip\""
            ),
            Trouble::NoPlayer
        );
        assert_eq!(
            trouble(Some(1), "Could not determine type"),
            Trouble::Broken
        );
        assert_eq!(trouble(Some(124), ""), Trouble::Broken);
    }

    #[test]
    fn only_an_ordinary_file_is_opened() {
        assert_eq!(probe(Path::new("/nonexistent/a.webm")), Err(Trouble::Gone));
        assert_eq!(probe(Path::new("/")), Err(Trouble::Gone));
    }
}
