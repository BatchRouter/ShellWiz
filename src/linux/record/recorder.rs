//! The process that records: it starts the program, watches what would end the
//! recording, ends it so that the file is whole, and says what happened.

use super::{FAILED, clock, die_with_parent, feed, folder, frame, hold, news, repair};
use crate::{
    control,
    record::{
        Area, Choice, Facts, LEAST_FREE, Picture, Request, Target, Why, arguments, ends, missing,
        name, worth_keeping,
    },
    wm::{self, WindowManager, ours},
};
use std::{
    fs,
    io::Read,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::Duration,
};

/// How often the room and the sizes are looked at.
const EVERY: Duration = Duration::from_secs(3);
/// What the program gets to finish the file.
const FINISHING: Duration = Duration::from_secs(30);
const NO_ROOM: &str = "Less than 1 GB is free, so nothing was recorded.";

pub enum Event {
    Stop(Why),
    /// The program that records has ended, and whether it says all went well.
    Gone(bool),
}

fn installed(part: &str) -> bool {
    Command::new("gst-inspect-1.0")
        .args(["--exists", part])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn codec() -> &'static str {
    if installed("opusenc") {
        "opusenc"
    } else {
        "vorbisenc"
    }
}

/// Where recordings go.
fn recordings() -> PathBuf {
    let videos = shellwiz::catalog::places()
        .into_iter()
        .find(|place| place.label == "Videos")
        .map(|place| place.path);
    let home = std::env::home_dir().unwrap_or_default();
    videos
        .unwrap_or_else(|| home.join("Videos"))
        .join("Recordings")
}

/// The room left for this person where the folder is, or would be made.
fn free(folder: &Path) -> Option<u64> {
    let there = folder.ancestors().find(|place| place.exists())?;
    let mut path = there.as_os_str().as_bytes().to_vec();
    path.push(0);
    // SAFETY: the path ends with a zero and the record is filled by the call.
    unsafe {
        let mut room: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr().cast(), &mut room) == 0)
            .then(|| room.f_bavail.saturating_mul(room.f_frsize))
    }
}

/// Why nothing would be recorded, asked before the countdown.
pub fn unable(choice: &Choice) -> Option<String> {
    let picture = match ours::get() {
        Some(_) => Picture::Fed([2, 2]),
        None => Picture::Part(choice.target.area()),
    };
    if !installed("fakesink") {
        return Some("Recording cannot start. The recorder is not installed.".into());
    }
    let gone = missing(picture, choice.sound, choice.microphone, installed);
    if !gone.is_empty() {
        let gone = gone.join(", ");
        return Some(format!(
            "Recording cannot start. These are missing: {gone}."
        ));
    }
    free(&recordings())
        .is_some_and(|free| free < LEAST_FREE)
        .then(|| NO_ROOM.to_owned())
}

fn facts(target: Target, windows: &dyn WindowManager, folder: &Path) -> Facts {
    let screens = windows.displays().unwrap_or_default();
    let window = match target {
        Target::Window { id, .. } => windows
            .windows()
            .iter()
            .any(|window| window.id == id)
            .then(|| windows.place_of(id))
            .flatten()
            .map(|place| size(place.area)),
        _ => None,
    };
    Facts {
        free: free(folder),
        screens: screens
            .iter()
            .map(|display| {
                let all = display.bounds;
                [all.left, all.top, all.right, all.bottom]
            })
            .collect(),
        window,
        locked: crate::shots::locked(),
    }
}

fn size([left, top, right, bottom]: Area) -> [i32; 2] {
    [right - left, bottom - top]
}

/// The part of the area that is on a screen.
fn on_screen([left, top, right, bottom]: Area, screens: &[Area]) -> Area {
    let most = screens.iter().fold([0, 0], |most, screen| {
        [most[0].max(screen[2]), most[1].max(screen[3])]
    });
    [
        left.max(0),
        top.max(0),
        right.min(most[0]),
        bottom.min(most[1]),
    ]
}

/// What the program reads, and for our own window manager the first picture.
fn pictures(choice: &Choice, screens: &[Area]) -> Result<(Picture, Option<Vec<u8>>), String> {
    if let Some(ours) = ours::get() {
        let (size, first) = ours.picture(choice.target.area(), choice.pointer)?;
        return Ok((Picture::Fed(size), Some(first)));
    }
    let picture = match choice.target {
        Target::Window { id, area } => {
            let window = wm::x11::server().and_then(|server| server.geometry(id));
            let size = size(window.unwrap_or(area));
            Picture::Window { id, size }
        }
        target => Picture::Part(on_screen(target.area(), screens)),
    };
    Ok((picture, None))
}

/// The name of what plays the sound, which also gives it back.
fn monitor() -> String {
    let sink = control::run("pactl", &["get-default-sink"], Duration::from_secs(2));
    match sink.as_deref().map(str::trim) {
        Ok(sink) if !sink.is_empty() => format!("{sink}.monitor"),
        _ => "@DEFAULT_MONITOR@".into(),
    }
}

/// Signals that ask for the end are waited for instead of ending us. Called
/// before any thread, so that all of them block the same ones.
fn signals(say: Sender<Event>, parent: libc::pid_t) {
    // SAFETY: a set that is filled before it is used.
    let set = unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            libc::sigaddset(&mut set, signal);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    };
    thread::spawn(move || {
        let mut signal = 0;
        // SAFETY: both pointers are valid for the call.
        while unsafe { libc::sigwait(&set, &mut signal) } == 0 {
            // The parent changes when the taskbar is gone.
            // SAFETY: the call takes nothing.
            let alone = unsafe { libc::getppid() } != parent;
            let why = if alone { Why::Desktop } else { Why::Asked };
            let _ = say.send(Event::Stop(why));
        }
    });
}

/// Records as the file says, until something ends it.
pub fn run(choice: &Path) -> Result<(), String> {
    // SAFETY: the call takes nothing.
    let parent = unsafe { libc::getppid() };
    let (say, hear) = mpsc::channel();
    signals(say.clone(), parent);
    let text = fs::read(choice).map_err(|_| FAILED);
    let _ = fs::remove_file(choice);
    let choice: Choice = serde_json::from_slice(&text?).map_err(|_| FAILED)?;
    let runtime = folder()?;
    // Somebody records already.
    let Some(lock) = hold(&runtime.join("lock")) else {
        return Ok(());
    };
    let _ = fs::remove_file(runtime.join("now"));
    let ended = record(&choice, &runtime, say, &hear);
    let _ = fs::remove_file(runtime.join("now"));
    drop(lock);
    match ended {
        Ok((file, why)) => crate::shots::recorded(Some(&file), why.sentence()),
        Err(sentence) => crate::shots::recorded(None, &sentence),
    }
}

fn record(
    choice: &Choice,
    runtime: &Path,
    say: Sender<Event>,
    hear: &Receiver<Event>,
) -> Result<(PathBuf, Why), String> {
    if crate::shots::locked() {
        return Err(Why::Locked.sentence().into());
    }
    let windows = wm::get();
    let videos = recordings();
    let start = facts(choice.target, windows, &videos);
    if start.free.is_some_and(|free| free < LEAST_FREE) {
        return Err(NO_ROOM.into());
    }
    let (picture, first) = pictures(choice, &start.screens)?;
    // The file is made empty first, so that it is nobody else's.
    let wanted = videos.join(name(shellwiz::native::local_time()));
    let file = crate::shots::save::write_new(&wanted, &[])
        .map_err(|_| "The recording cannot be saved in the videos folder.")?;
    // Held so that the computer waits for the file before it sleeps.
    let _waits = news::follow(say.clone(), ours::get().is_none());
    let done = spawn(choice, picture, first, &file, say, hear, &start, runtime);
    if !worth_keeping(&file) {
        let _ = fs::remove_file(&file);
        return Err(FAILED.into());
    }
    done.map(|why| (file, why))
}

#[allow(clippy::too_many_arguments)]
fn spawn(
    choice: &Choice,
    picture: Picture,
    first: Option<Vec<u8>>,
    file: &Path,
    say: Sender<Event>,
    hear: &Receiver<Event>,
    start: &Facts,
    runtime: &Path,
) -> Result<Why, String> {
    let device = choice.sound.then(monitor);
    let request = Request {
        picture,
        pointer: choice.pointer,
        sound: device.as_deref(),
        microphone: choice.microphone,
        codec: codec(),
        file,
    };
    let mut command = Command::new("gst-launch-1.0");
    command
        .args(arguments(&request))
        .stdin(if first.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    die_with_parent(&mut command, libc::SIGINT);
    let mut child = command.spawn().map_err(|_| FAILED)?;
    // SAFETY: getpid takes nothing.
    let us = unsafe { libc::getpid() };
    fs::write(runtime.join("now"), format!("{us} {}", clock())).map_err(|_| FAILED)?;
    let id = child.id() as libc::pid_t;
    let frame = frame::show(choice.target);
    let over = Arc::new(AtomicBool::new(false));
    let mut feeding = None;
    if let (Some(first), Some(input), Picture::Fed(size)) = (first, child.stdin.take(), picture) {
        let feed = feed::Feed {
            target: choice.target,
            pointer: choice.pointer,
            size,
            first,
            over: Arc::clone(&over),
            say: say.clone(),
            frame,
        };
        feeding = Some(thread::spawn(move || feed.run(input)));
    }
    let errors = child.stderr.take();
    let said = thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut errors) = errors {
            let _ = (&mut errors).take(2000).read_to_string(&mut text);
            let _ = std::io::copy(&mut errors, &mut std::io::sink());
        }
        text
    });
    thread::spawn(move || {
        let well = child.wait().is_ok_and(|status| status.success());
        let _ = say.send(Event::Gone(well));
    });
    let (why, gone) = until_the_end(choice.target, hear, start, file);
    over.store(true, Ordering::Release);
    let whole = gone.unwrap_or_else(|| finish(id, hear, patience(why)));
    // With the program gone it cannot be held up, and it says how it went.
    if let Some(feeding) = feeding {
        let _ = feeding.join();
    }
    match said.join() {
        Ok(errors) if !errors.trim().is_empty() => crate::log(errors.trim()),
        _ => {}
    }
    if !whole && worth_keeping(file) {
        repair::repair(file, choice.sound || choice.microphone);
    }
    Ok(why)
}

/// A program that lost its screen or window hangs instead of finishing.
fn patience(why: Why) -> Duration {
    match why {
        Why::Screen | Why::Window => Duration::from_secs(3),
        _ => FINISHING,
    }
}

/// Why it ends, and how it went when the program already has.
fn until_the_end(
    target: Target,
    hear: &Receiver<Event>,
    start: &Facts,
    file: &Path,
) -> (Why, Option<bool>) {
    let windows = wm::get();
    let folder = file.parent().unwrap_or(file);
    loop {
        match hear.recv_timeout(EVERY) {
            Ok(Event::Stop(why)) => return (why, None),
            gone @ (Ok(Event::Gone(_)) | Err(RecvTimeoutError::Disconnected)) => {
                // A closed window can end the program before we look.
                let now = facts(target, windows, folder);
                let why = ends(target, start, &now).unwrap_or(Why::Failed);
                return (why, Some(matches!(gone, Ok(Event::Gone(true)))));
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Some(why) = ends(target, start, &facts(target, windows, folder)) {
                    return (why, None);
                }
            }
        }
    }
}

/// An interrupt finishes the file. One that takes too long is ended. Says
/// whether the file is whole.
fn finish(id: libc::pid_t, hear: &Receiver<Event>, patience: Duration) -> bool {
    let gone = |longest| {
        let asked = std::time::Instant::now();
        while let Some(left) = Duration::checked_sub(longest, asked.elapsed()) {
            match hear.recv_timeout(left) {
                Ok(Event::Stop(_)) => {}
                Ok(Event::Gone(well)) => return Some(well),
                Err(_) => break,
            }
        }
        None
    };
    // SAFETY: the program is waited for in another thread, which has not yet
    // said that it ended.
    unsafe { libc::kill(id, libc::SIGINT) };
    if let Some(well) = gone(patience) {
        return well;
    }
    // SAFETY: as above.
    unsafe { libc::kill(id, libc::SIGKILL) };
    gone(Duration::from_secs(5));
    false
}
