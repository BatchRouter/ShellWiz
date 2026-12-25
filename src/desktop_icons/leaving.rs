//! Ends the desktop's process without cutting off work on files.
//!
//! The taskbar asks with a signal when it closes, when it is updated and when
//! the desktop is turned off. While files are being copied, the desktop stays
//! with the window that shows the copy, and leaves afterwards.

use super::*;
use std::sync::Mutex;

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

fn signals() -> libc::sigset_t {
    // SAFETY: sigemptyset fills the set before anything reads it.
    unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for signal in SIGNALS {
            libc::sigaddset(&mut set, signal);
        }
        set
    }
}

/// Holds the signals back for `when_asked`. Later threads inherit this, so it
/// has to come before any of them.
pub fn hold_signals() {
    // SAFETY: the set is valid, and the old one is not asked for.
    unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &signals(), std::ptr::null_mut()) };
}

/// Waits for a signal, then for the work, and ends this process.
pub fn when_asked(ctx: &egui::Context) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let mut signal = 0;
        // SAFETY: both pointers are valid for the whole call.
        while unsafe { libc::sigwait(&signals(), &mut signal) } != 0 {}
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
