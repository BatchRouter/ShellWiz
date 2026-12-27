//! The process that only waits. It costs no processor time while it does.
use super::{KEPT, LATER, Next, PAGE, SAFE, note};
use std::{
    process::{Command, ExitStatus},
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    time::Duration,
};

/// The process that is kept, or 0.
static CHILD: AtomicU32 = AtomicU32::new(0);
/// The person asked to try again with everything.
static AGAIN: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
static ENDING: AtomicBool = AtomicBool::new(false);
/// A sign-out also ends this process, just after the one that is kept.
const PAUSE: Duration = Duration::from_millis(300);

/// Starts this program again and waits. Returns when it ended as asked, or
/// kept crashing.
pub fn keep() -> Result<(), String> {
    #[cfg(windows)]
    if crate::renew::hand_over() {
        return Ok(());
    }
    #[cfg(windows)]
    crate::renew::look();
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    system::listen();
    let mut holds = system::Holds::default();
    let (mut safe, mut restarted) = (false, false);
    loop {
        let mut command = Command::new(&program);
        command.args(std::env::args_os().skip(1)).env(KEPT, "1");
        if safe {
            command.env(SAFE, "1");
        }
        if restarted {
            command.env(LATER, "1");
        }
        if restarted && let Some(page) = super::watch::saved() {
            command.env(PAGE, page);
        }
        let status = holds
            .run(&mut command)
            .map_err(|error| format!("Could not start the taskbar. {error}"))?;
        CHILD.store(0, Ordering::Release);
        restarted = true;
        if AGAIN.swap(false, Ordering::AcqRel) {
            super::forget("taskbar");
            safe = false;
            continue;
        }
        if status.success() {
            return Ok(());
        }
        std::thread::sleep(PAUSE);
        if system::ending() {
            return Ok(());
        }
        let next = note("taskbar");
        crate::log(&format!("The taskbar ended by itself ({status}). {next:?}"));
        match next {
            Next::Restart => safe = false,
            // The version before is better than less of this one.
            #[cfg(windows)]
            Next::Safe if crate::renew::trying() => return system::give_up(),
            Next::Safe => {
                safe = true;
                super::notice::tell(try_again);
            }
            Next::GiveUp => {
                if let Some(message) = super::notice::open() {
                    system::stop(message);
                }
                return system::give_up();
            }
        }
    }
}

/// Ends the safe copy, so that the next one starts with everything.
fn try_again() {
    AGAIN.store(true, Ordering::Release);
    let child = CHILD.load(Ordering::Acquire);
    if child != 0 {
        system::stop(child);
    }
}

fn wait(child: &mut std::process::Child) -> std::io::Result<ExitStatus> {
    CHILD.store(child.id(), Ordering::Release);
    child.wait()
}

#[cfg(unix)]
mod system {
    use super::*;
    use std::{
        io::{ErrorKind, Read},
        os::{fd::AsRawFd, unix::process::CommandExt},
    };

    extern "C" fn told_to_end(_: libc::c_int) {
        ENDING.store(true, Ordering::Release);
        let child = CHILD.load(Ordering::Acquire);
        if child != 0 {
            // SAFETY: kill may be called from a signal handler.
            unsafe { libc::kill(child as i32, libc::SIGTERM) };
        }
    }

    /// Whoever ends this process means the taskbar.
    pub fn listen() {
        let handler = told_to_end as extern "C" fn(libc::c_int) as libc::sighandler_t;
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            // SAFETY: the handler only uses atomics and kill.
            unsafe { libc::signal(signal, handler) };
        }
    }

    /// What outlasts a crash: the desktop's own panel stays hidden.
    #[derive(Default)]
    pub struct Holds {
        #[cfg(target_os = "linux")]
        panel: Option<crate::panel_guard::Guard>,
    }

    impl Holds {
        #[cfg(target_os = "linux")]
        pub fn run(&mut self, command: &mut Command) -> std::io::Result<ExitStatus> {
            let (mut asks, told) = std::io::pipe()?;
            let end = told.as_raw_fd();
            let parent = std::process::id();
            let own = crate::session::own();
            // SAFETY: only async-signal-safe calls between fork and exec.
            unsafe {
                command.pre_exec(move || {
                    if libc::fcntl(end, libc::F_SETFD, 0) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    // In a session of our own there would be no taskbar left.
                    if !own && libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    if !own && libc::getppid() as u32 != parent {
                        return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
                    }
                    Ok(())
                });
            }
            command.env(crate::panel_guard::PIPE, end.to_string());
            let mut child = command.spawn()?;
            CHILD.store(child.id(), Ordering::Release);
            drop(told);
            let mut ask = [0];
            loop {
                match asks.read(&mut ask) {
                    Ok(0) => break,
                    Ok(_) => self.borrow_panel(),
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            wait(&mut child)
        }

        #[cfg(target_os = "linux")]
        fn borrow_panel(&mut self) {
            if self.panel.as_mut().is_none_or(|guard| guard.gone()) {
                self.panel = crate::panel_guard::Guard::start()
                    .inspect_err(|error| {
                        crate::log(&format!("Keeping the desktop's own panel: {error}"))
                    })
                    .ok();
            }
        }

        #[cfg(not(target_os = "linux"))]
        pub fn run(&mut self, command: &mut Command) -> std::io::Result<ExitStatus> {
            wait(&mut command.spawn()?)
        }
    }

    pub fn stop(child: u32) {
        // SAFETY: nobody has finished waiting for it.
        unsafe { libc::kill(child as i32, libc::SIGTERM) };
    }

    /// Somebody wants this to end, or there is no screen left to show it on.
    pub fn ending() -> bool {
        ENDING.load(Ordering::Acquire) || !screen_there()
    }

    #[cfg(target_os = "linux")]
    fn screen_there() -> bool {
        use shellwiz::native::absolute;
        match std::env::var_os("WAYLAND_DISPLAY") {
            Some(name) => absolute("XDG_RUNTIME_DIR").is_none_or(|folder| {
                std::os::unix::net::UnixStream::connect(folder.join(name)).is_ok()
            }),
            None => x11rb::connect(None).is_ok(),
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn screen_there() -> bool {
        true
    }

    pub fn give_up() -> Result<(), String> {
        #[cfg(target_os = "linux")]
        if crate::session::own() {
            super::super::last::way_out();
            return Ok(());
        }
        Err("The taskbar kept stopping, so it was not started again.".into())
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess},
        UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN},
    };

    pub fn listen() {}

    #[derive(Default)]
    pub struct Holds {}

    impl Holds {
        pub fn run(&mut self, command: &mut Command) -> std::io::Result<ExitStatus> {
            wait(&mut command.spawn()?)
        }
    }

    pub fn stop(child: u32) {
        // SAFETY: the handle is checked and closed here.
        unsafe {
            let process = OpenProcess(PROCESS_TERMINATE, 0, child);
            if !process.is_null() {
                TerminateProcess(process, 1);
                CloseHandle(process);
            }
        }
    }

    pub fn ending() -> bool {
        // SAFETY: the call only reads a value.
        unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
    }

    /// Explorer's taskbar stays below ours, so it is there again by itself.
    pub fn give_up() -> Result<(), String> {
        Err("The taskbar kept stopping, so it was not started again.".into())
    }
}
