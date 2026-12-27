//! Trying the desktop out for a while without installing it.
//!
//! One process looks after the trial. What the desktop keeps goes into a folder
//! in memory instead of the settings folder. When the time is up, or somebody
//! ends it, the desktop closes, the panel from before comes back, and that
//! folder is removed. The shared colors of the Wiz apps are put back as well.
//! What somebody changes in the system itself stays, such as the volume.
use crate::{app_theme, current, qt_theme};
use std::{
    fs::{self, DirBuilder},
    io,
    os::unix::{fs::DirBuilderExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Duration,
};

#[path = "trial/window.rs"]
pub mod window;

pub const OPTION: &str = "--try";
const MINUTE: u64 = 60_000;
const LENGTH: u64 = 15 * MINUTE;
/// How long the desktop gets to close by itself.
const CLOSING: Duration = Duration::from_secs(10);

/// The folder of the trial that this process belongs to.
pub fn folder() -> Option<PathBuf> {
    shellwiz::native::trial()
}

pub fn ends_file(folder: &Path) -> PathBuf {
    folder.join("ends")
}

/// Milliseconds since the computer started, also while it slept, and the same
/// in every process.
fn clock() -> u64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the pointer is valid for the call.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut now) };
    now.tv_sec as u64 * 1000 + now.tv_nsec as u64 / 1_000_000
}

fn left_in(folder: &Path) -> Option<Duration> {
    let ends: u64 = fs::read_to_string(ends_file(folder))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some(Duration::from_millis(ends.saturating_sub(clock())))
}

/// How long the trial still runs.
pub fn left() -> Option<Duration> {
    left_in(&folder()?)
}

/// Lets it end this long from now.
fn run_for(folder: &Path, length: u64) -> io::Result<()> {
    crate::looks::save(
        &ends_file(folder),
        (clock() + length).to_string().as_bytes(),
    )
}

pub fn longer() -> io::Result<()> {
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    let left = left_in(&folder).unwrap_or_default().as_millis() as u64;
    run_for(&folder, left + LENGTH)
}

pub fn end_now() -> io::Result<()> {
    run_for(&folder().ok_or(io::ErrorKind::NotFound)?, 0)
}

fn length() -> u64 {
    // The test box does not wait for 15 minutes.
    let short = std::env::var("SHELLWIZ_TRY_SECONDS").ok();
    let short = short.filter(|_| cfg!(debug_assertions));
    short
        .and_then(|seconds| seconds.parse::<u64>().ok())
        .map_or(LENGTH, |seconds| seconds * 1000)
}

/// Files that other apps read as well, as they were before the trial.
struct Kept {
    folder: PathBuf,
    /// `None` when there was no such folder.
    files: Option<Vec<(PathBuf, Vec<u8>)>>,
}

fn files_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            files.push(entry.path());
        }
    }
    Ok(files)
}

impl Kept {
    fn of(folder: PathBuf) -> io::Result<Self> {
        let files = match files_in(&folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            found => {
                let read = |file: PathBuf| fs::read(&file).map(|bytes| (file, bytes));
                Some(found?.into_iter().map(read).collect::<io::Result<_>>()?)
            }
        };
        Ok(Self { folder, files })
    }

    /// Puts everything back. Only files that came during the trial are removed.
    fn give_back(self) -> io::Result<()> {
        let before = self.files.as_deref().unwrap_or_default();
        for (file, bytes) in before {
            if fs::read(file).ok().as_ref() != Some(bytes) {
                crate::looks::save(file, bytes)?;
            }
        }
        for file in files_in(&self.folder).unwrap_or_default() {
            if !before.iter().any(|(known, _)| *known == file) {
                fs::remove_file(file)?;
            }
        }
        if self.files.is_none() {
            // Stays when something else is in it.
            let _ = fs::remove_dir(&self.folder);
        }
        Ok(())
    }
}

/// `--try`: runs the desktop until the time is up. What goes wrong is said here
/// and not in the log, which would be a file that stays.
pub fn run() -> ! {
    let failed = match rounds() {
        Ok(()) => false,
        Err(error) => {
            eprintln!("{error}");
            true
        }
    };
    std::process::exit(failed.into());
}

fn rounds() -> Result<(), String> {
    if crate::session::own() || current::running() {
        return Err("It is already running here, so there is nothing to try out.".into());
    }
    let place = current::runtime_path()
        .ok_or("Trying it out needs a private folder for this session, and this system has none.")?
        .with_extension("trial");
    listen(&place);
    loop {
        once(&place)?;
        if !window::again()? {
            return Ok(());
        }
    }
}

fn once(place: &Path) -> Result<(), String> {
    let fail = |error: io::Error| format!("The trial could not start: {error}");
    match fs::remove_dir_all(place) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(fail(error)),
        _ => {}
    }
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(place)
        .map_err(fail)?;
    let colors = shellwiz::native::settings_base()
        .ok_or("There is no settings folder.")?
        .join("shellwiz");
    let colors = Kept::of(colors).map_err(fail)?;
    let done = run_for(place, length())
        .map_err(fail)
        .and_then(|()| look_after(place));
    // All of it, also when one of them fails.
    let apps = app_theme::end_trial(&place.join("settings"));
    let qt = qt_theme::end_trial(&place.join("settings"));
    let pointer = crate::pointer::end_trial(&place.join("settings"));
    let sounds = crate::sounds::end_trial(&place.join("settings"));
    let colors = colors.give_back().map_err(|error| error.to_string());
    let folder = fs::remove_dir_all(place).map_err(|error| error.to_string());
    done?;
    [apps, qt, pointer, sounds, colors, folder]
        .into_iter()
        .collect::<Result<(), _>>()
        .map_err(|error| format!("Not everything could be put back: {error}"))
}

fn look_after(place: &Path) -> Result<(), String> {
    let fail = |error: io::Error| format!("The trial could not start: {error}");
    let mut command = Command::new(std::env::current_exe().map_err(fail)?);
    command.env(shellwiz::native::TRIAL, place);
    let parent = std::process::id();
    // SAFETY: only calls that may be made between fork and exec.
    unsafe {
        command.pre_exec(move || {
            // We block signals to wait for them; the desktop must not.
            let mut none: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0
                || libc::getppid() as u32 != parent
            {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    let mut desktop = command.spawn().map_err(fail)?;
    let id = desktop.id();
    let (told, ended) = mpsc::channel();
    thread::spawn(move || told.send(wait(&mut desktop)));
    // Looks again at least every second, because the end can be moved.
    while let Some(left) = left_in(place).filter(|left| !left.is_zero()) {
        match ended.recv_timeout(left.min(Duration::from_secs(1))) {
            Err(RecvTimeoutError::Timeout) => {}
            // Closed by hand, which ends the trial as well.
            Ok(result) => return result,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
    if let Err(error) = current::remote(&["--exit".into()]) {
        eprintln!("{error}");
    }
    for signal in [libc::SIGTERM, libc::SIGKILL] {
        match ended.recv_timeout(CLOSING) {
            Err(RecvTimeoutError::Timeout) => {
                // SAFETY: the thread still waits for it, so the number is its own.
                unsafe { libc::kill(id as i32, signal) };
            }
            Ok(result) => return result,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
    let _ = ended.recv_timeout(CLOSING);
    Ok(())
}

fn wait(desktop: &mut Child) -> Result<(), String> {
    match desktop.wait() {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err("The desktop stopped by itself, so the trial is over.".into()),
        Err(error) => Err(error.to_string()),
    }
}

/// Ctrl+C or a closed terminal ends the trial like its sign does, so that
/// everything is put back.
fn listen(place: &Path) {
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
    let place = place.to_owned();
    thread::spawn(move || {
        let mut signal = 0;
        // SAFETY: both pointers are valid for the call.
        while unsafe { libc::sigwait(&set, &mut signal) } == 0 {
            if !place.exists() || run_for(&place, 0).is_err() {
                std::process::exit(1);
            }
        }
    });
}
