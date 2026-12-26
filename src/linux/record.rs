//! The recorder, and how the other processes of ours see it.
//!
//! The taskbar starts the recorder as its child, and the recorder starts the
//! program that records as its own. The kernel tells each of the two when its
//! parent is gone, so nothing keeps recording after a crash. Who records is
//! seen by a lock, which the kernel lets go however the recorder ends.

use super::Choice;
use std::{
    fs::{self, DirBuilder, File},
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{ffi::OsStrExt, fs::DirBuilderExt, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, MutexGuard, Once, PoisonError},
    thread,
    time::{Duration, Instant},
};

#[path = "record/feed.rs"]
mod feed;
#[path = "record/frame.rs"]
mod frame;
#[path = "record/news.rs"]
mod news;
#[path = "record/recorder.rs"]
mod recorder;
#[path = "record/repair.rs"]
mod repair;

pub use recorder::{run, unable};

const FAILED: &str = "Recording could not start.";

fn folder() -> Result<PathBuf, String> {
    let runtime = shellwiz::native::absolute("XDG_RUNTIME_DIR").ok_or(FAILED)?;
    let folder = runtime.join("wiz-recording");
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)
        .map_err(|_| FAILED)?;
    Ok(folder)
}

fn flock(file: &File, how: libc::c_int) -> bool {
    // SAFETY: the descriptor is open for as long as the file is borrowed.
    unsafe { libc::flock(file.as_raw_fd(), how | libc::LOCK_NB) == 0 }
}

/// Holds a lock that only one process can have, until it is dropped.
fn hold(file: &Path) -> Option<File> {
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(file)
        .ok()?;
    // One that only looks holds it for an instant.
    (0..5)
        .any(|_| {
            flock(&file, libc::LOCK_EX) || {
                thread::sleep(Duration::from_millis(50));
                false
            }
        })
        .then_some(file)
}

/// Whether somebody holds it. Looking does not get in anybody's way.
fn held(file: &Path) -> bool {
    File::open(file).is_ok_and(|file| !flock(&file, libc::LOCK_SH))
}

/// Milliseconds since the computer started, the same in every process.
fn clock() -> u64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the pointer is valid for the call.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut now) };
    now.tv_sec as u64 * 1000 + now.tv_nsec as u64 / 1_000_000
}

/// The process that records and when it began.
fn read(folder: &Path) -> Option<(i32, u64)> {
    if !held(&folder.join("lock")) {
        return None;
    }
    let text = fs::read_to_string(folder.join("now")).ok()?;
    let (pid, since) = text.trim().split_once(' ')?;
    Some((
        pid.parse().ok().filter(|pid| *pid > 1)?,
        since.parse().ok()?,
    ))
}

/// Ends the recording that runs, if one does. Says whether one did.
pub fn stop() -> bool {
    let Some((pid, _)) = folder().ok().and_then(|folder| read(&folder)) else {
        return false;
    };
    // SAFETY: the lock was held just now, so the number is the recorder's.
    unsafe { libc::kill(pid, libc::SIGINT) == 0 }
}

/// The one countdown that can run, for as long as this is kept.
pub fn counting() -> Option<File> {
    hold(&folder().ok()?.join("count"))
}

/// Asks the taskbar to start a recorder, and waits until it has.
pub fn ask_start(choice: &Choice) -> Result<(), String> {
    let folder = folder()?;
    let (draft, ask) = (folder.join("draft"), folder.join("ask"));
    let text = serde_json::to_vec(choice).map_err(|_| FAILED)?;
    fs::write(&draft, text).map_err(|_| FAILED)?;
    fs::rename(&draft, &ask).map_err(|_| FAILED)?;
    let asked = Instant::now();
    while asked.elapsed() < Duration::from_secs(5) {
        if !ask.exists() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = fs::remove_file(ask);
    Err("Recording needs the taskbar, which did not answer.".into())
}

fn since() -> MutexGuard<'static, Option<u64>> {
    static SINCE: Mutex<Option<u64>> = Mutex::new(None);
    SINCE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long the recording has run, as the watching thread last saw it.
pub fn recording() -> Option<Duration> {
    since().map(|since| Duration::from_millis(clock().saturating_sub(since)))
}

/// Follows the recorder for this taskbar. Its thread sleeps while nothing is
/// recorded and nothing is asked for.
pub fn watch(wake: impl Fn() + Send + 'static) {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let watching = thread::Builder::new().name("shellwiz-recording".into());
        let _ = watching.spawn(move || {
            if let Err(error) = follow(&wake) {
                crate::log(&format!("Recording cannot be followed: {error}"));
            }
        });
    });
}

fn inotify(folder: &Path) -> io::Result<OwnedFd> {
    // SAFETY: a new descriptor has no other owner.
    let notify = unsafe {
        let new = libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK);
        if new < 0 {
            return Err(io::Error::last_os_error());
        }
        OwnedFd::from_raw_fd(new)
    };
    let mut path = folder.as_os_str().as_bytes().to_vec();
    path.push(0);
    let changes = libc::IN_MOVED_TO | libc::IN_CLOSE_WRITE;
    // SAFETY: the path ends with a zero and lives for the call.
    let added =
        unsafe { libc::inotify_add_watch(notify.as_raw_fd(), path.as_ptr().cast(), changes) };
    if added < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(notify)
}

/// Waits for a change, at most this many milliseconds, or for ever with -1.
fn wait(notify: &OwnedFd, longest: i32) {
    let mut ready = libc::pollfd {
        fd: notify.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let mut events = [0_u8; 4096];
    // SAFETY: one record, and a buffer of the length that is given.
    unsafe {
        libc::poll(&mut ready, 1, longest);
        while libc::read(ready.fd, events.as_mut_ptr().cast(), events.len()) > 0 {}
    }
}

fn follow(wake: &impl Fn()) -> Result<(), String> {
    let folder = folder()?;
    // Only the first taskbar starts a recorder; the others just show the sign.
    let first = std::env::args().nth(1).as_deref() != Some("--display-bar");
    let ask = folder.join("ask");
    if first {
        // Left from before. Nothing starts to record that nobody just asked for.
        let _ = fs::remove_file(&ask);
    }
    let notify = inotify(&folder).map_err(|error| error.to_string())?;
    loop {
        if first {
            let taken = folder.join("taken");
            if fs::rename(&ask, &taken).is_ok()
                && let Err(error) = start(&taken)
            {
                crate::log(&format!("The recorder did not start: {error}"));
            }
        }
        let now = read(&folder).map(|(_, since)| since);
        if std::mem::replace(&mut *since(), now) != now {
            wake();
        }
        // A lock is let go just after the file is closed, so it is looked at
        // again while something records.
        wait(&notify, if now.is_some() { 500 } else { -1 });
    }
}

/// Starts the recorder, which gets a signal when this taskbar ends. The signal
/// follows the thread that starts it, which lives as long as the taskbar.
fn start(choice: &Path) -> io::Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg(crate::shots::OPTION)
        .arg("record-run")
        .arg(choice)
        .stdin(Stdio::null());
    die_with_parent(&mut command, libc::SIGTERM);
    let mut recorder = command.spawn()?;
    thread::spawn(move || recorder.wait());
    Ok(())
}

/// Makes the new process get this signal when we are gone.
fn die_with_parent(command: &mut Command, signal: libc::c_int) {
    let parent = std::process::id();
    // SAFETY: only calls that may be made between fork and exec.
    unsafe {
        command.pre_exec(move || {
            // We block signals to wait for them; the new program must not.
            let mut none: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
            if libc::prctl(libc::PR_SET_PDEATHSIG, signal) != 0 || libc::getppid() as u32 != parent
            {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_holds_the_lock() {
        let folder = std::env::temp_dir().join(format!("record-test-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("lock");
        assert!(!held(&file));
        let first = hold(&file).unwrap();
        assert!(held(&file) && hold(&file).is_none());
        fs::write(folder.join("now"), "4321 99\n").unwrap();
        assert_eq!(read(&folder), Some((4321, 99)));
        drop(first);
        // What was said before the end counts no longer.
        assert!(!held(&file));
        assert_eq!(read(&folder), None);
        assert!(hold(&file).is_some());
        fs::remove_dir_all(folder).unwrap();
    }
}
