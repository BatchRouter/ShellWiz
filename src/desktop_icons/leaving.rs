//! Ends the desktop's process without cutting off work on files.
//!
//! The taskbar asks with a signal when it closes, when it is updated and when
//! the desktop is turned off. While files are being copied, the desktop stays
//! with the window that shows the copy, and leaves afterwards.

use super::*;
use std::{
    io::{PipeReader, Read},
    os::fd::IntoRawFd,
    sync::{
        Mutex,
        atomic::{AtomicI32, Ordering},
    },
};

/// How long a message about failed work stays on the desktop.
pub(super) const READING: Duration = Duration::from_secs(7);
const SIGNALS: [libc::c_int; 3] = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP];

/// Running work, and until when the last failure is shown.
static WORK: Mutex<(usize, Option<Instant>)> = Mutex::new((0, None));

/// Counts as running until it is dropped, also when the work panics.
struct Running;

impl Drop for Running {
    fn drop(&mut self) {
        WORK.lock().unwrap().0 -= 1;
    }
}

/// Marks `work` as something to wait for. Call this before its thread starts.
pub(super) fn keep<T>(
    work: impl FnOnce() -> Result<T, String>,
) -> impl FnOnce() -> Result<T, String> {
    WORK.lock().unwrap().0 += 1;
    let running = Running;
    move || {
        let result = work();
        if result.is_err() {
            WORK.lock().unwrap().1 = Some(Instant::now() + READING);
        }
        drop(running);
        result
    }
}

fn busy() -> bool {
    let (running, reading) = *WORK.lock().unwrap();
    running > 0 || reading.is_some_and(|until| Instant::now() < until)
}

/// The handler writes to `ASK`, and `when_asked` reads from `ASKED`.
static ASK: AtomicI32 = AtomicI32::new(-1);
static ASKED: Mutex<Option<PipeReader>> = Mutex::new(None);

/// Only does what is allowed inside a signal handler.
extern "C" fn ask(_: libc::c_int) {
    // SAFETY: errno belongs to this thread, and the byte outlives the call.
    unsafe {
        let error = *libc::__errno_location();
        libc::write(ASK.load(Ordering::Relaxed), [1_u8].as_ptr().cast(), 1);
        *libc::__errno_location() = error;
    }
}

/// Keeps a signal for `when_asked`, also one that comes before it.
///
/// The signals are caught and not blocked: programs started from the desktop
/// would inherit a block and could then not be stopped.
pub fn catch_signals() -> std::io::Result<()> {
    let (asked, ask_end) = std::io::pipe()?;
    let writer = ask_end.into_raw_fd();
    // SAFETY: the pipe stays open for as long as the handler can run, and the
    // action is complete before it is used. Writing must never wait.
    unsafe {
        if libc::fcntl(writer, libc::F_SETFL, libc::O_NONBLOCK) == -1 {
            return Err(std::io::Error::last_os_error());
        }
        ASK.store(writer, Ordering::Relaxed);
        *ASKED.lock().unwrap() = Some(asked);
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = ask as extern "C" fn(libc::c_int) as libc::sighandler_t;
        action.sa_flags = libc::SA_RESTART;
        for signal in SIGNALS {
            if libc::sigaction(signal, &action, std::ptr::null_mut()) != 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
    }
    Ok(())
}

/// Waits for a signal, then for the work, and ends this process.
pub fn when_asked(ctx: &egui::Context) {
    let Some(mut asked) = ASKED.lock().unwrap().take() else {
        return;
    };
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        if asked.read_exact(&mut [0]).is_err() {
            return;
        }
        while busy() {
            // Shows a failure even when nothing else moves on the desktop.
            ctx.request_repaint();
            std::thread::sleep(Duration::from_millis(100));
        }
        // SAFETY: ends the process at once, as the signal did before.
        unsafe { libc::_exit(0) }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::process::CommandExt, process::Command};

    #[test]
    fn a_signal_is_kept_and_started_programs_can_still_be_stopped() {
        catch_signals().unwrap();
        let mut plain = Command::new("cat");
        let mut prepared = Command::new("cat");
        // Programs are started in both ways, and the standard library does
        // not use the same system calls for them.
        unsafe { prepared.pre_exec(|| Ok(())) };
        for command in [&mut plain, &mut prepared] {
            let status = command.arg("/proc/self/status").output().unwrap().stdout;
            let status = String::from_utf8(status).unwrap();
            for field in ["SigBlk:", "SigIgn:"] {
                let line = status.lines().find_map(|line| line.strip_prefix(field));
                let set = u64::from_str_radix(line.unwrap().trim(), 16).unwrap();
                for signal in SIGNALS {
                    assert_eq!(set & (1 << (signal - 1)), 0, "{field} {signal}");
                }
            }
        }
        // Nobody reads yet, as before the window is there.
        unsafe { libc::raise(libc::SIGTERM) };
        for signal in SIGNALS {
            unsafe { libc::signal(signal, libc::SIG_DFL) };
        }
        let mut asked = ASKED.lock().unwrap().take().unwrap();
        asked.read_exact(&mut [0]).unwrap();
    }

    #[test]
    fn the_desktop_waits_for_work_and_for_reading_a_failure() {
        assert!(!busy());
        let good = keep(|| Ok(()));
        assert!(busy());
        good().unwrap();
        assert!(!busy());
        // A panic must not keep the desktop forever.
        let broken = keep(|| -> Result<(), String> { panic!("expected in this test") });
        assert!(std::thread::spawn(broken).join().is_err());
        assert!(!busy());
        assert!(keep(|| Err::<(), _>("full".to_owned()))().is_err());
        assert!(busy());
    }
}
