//! Sleeps until a time on the clock of the system, or until woken. The time
//! keeps counting while the computer sleeps, so what passed then is seen at
//! once. It does not wake the computer.
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

pub struct AlarmClock {
    timer: OwnedFd,
    woken: std::sync::Arc<OwnedFd>,
}

pub struct Waker(std::sync::Arc<OwnedFd>);

impl Waker {
    pub fn wake(&self) {
        let one = 1u64;
        // SAFETY: eight bytes from a number that lives during the call.
        unsafe { libc::write(self.0.as_raw_fd(), (&raw const one).cast(), 8) };
    }
}

fn owned(number: i32) -> std::io::Result<OwnedFd> {
    if number < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a descriptor that was just made and that nobody else has.
    Ok(unsafe { OwnedFd::from_raw_fd(number) })
}

pub fn new() -> std::io::Result<(AlarmClock, Waker)> {
    // SAFETY: both only make a descriptor.
    let timer = owned(unsafe { libc::timerfd_create(libc::CLOCK_REALTIME, libc::TFD_CLOEXEC) })?;
    let woken = owned(unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) })?;
    let woken = std::sync::Arc::new(woken);
    let waker = Waker(woken.clone());
    Ok((AlarmClock { timer, woken }, waker))
}

impl AlarmClock {
    /// Waits for `until`, in seconds since 1970, or for a wake. `busy` also
    /// comes back after a short moment.
    pub fn wait(&self, until: Option<i64>, busy: bool) {
        // SAFETY: a plain struct of numbers, where zero means not set.
        let mut at: libc::itimerspec = unsafe { std::mem::zeroed() };
        at.it_value.tv_sec = until.map_or(0, |until| until.max(1) as libc::time_t);
        // A change of the clock ends the wait too.
        let how = libc::TFD_TIMER_ABSTIME | libc::TFD_TIMER_CANCEL_ON_SET;
        // SAFETY: a descriptor of ours and a time that lives during the call.
        unsafe {
            libc::timerfd_settime(self.timer.as_raw_fd(), how, &at, std::ptr::null_mut());
        }
        let mut ready = [self.timer.as_raw_fd(), self.woken.as_raw_fd()].map(|fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        });
        // SAFETY: two entries, as said.
        unsafe { libc::poll(ready.as_mut_ptr(), 2, if busy { 200 } else { -1 }) };
        let mut count = 0u64;
        // SAFETY: eight bytes into a number. The eventfd does not block.
        unsafe { libc::read(self.woken.as_raw_fd(), (&raw mut count).cast(), 8) };
        // Setting it again next time clears what it has to say.
    }
}
