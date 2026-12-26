//! One taskbar process per screen, as on Windows. The primary one starts the
//! others and owns the shortcuts and the command socket.
use crate::{
    current,
    displays::{self, Display},
    keeper::{self, Next},
    native, session,
};
use std::{
    os::unix::process::CommandExt,
    process::{Child, Command},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[path = "bar_windows.rs"]
mod windows;
pub use windows::{follow as follow_windows, shows};

const REFRESH: Duration = Duration::from_secs(1);
const RETRY: Duration = Duration::from_secs(8);
pub const EXIT: usize = 7;
pub const SHOW_DESKTOP: usize = 8;
pub const STANDALONE_FLAG: &str = "--standalone-bar";
pub const OVERLAY_FLAG: &str = "--overlay";
const BACKDROP: &str = "--backdrop";
/// Somebody asked to try again with everything.
static AGAIN: AtomicBool = AtomicBool::new(false);
/// A part ended, so the next look must not wait for its turn.
static ENDED: AtomicBool = AtomicBool::new(false);

/// A taskbar on another screen, or the wallpaper.
struct Helper {
    arguments: Vec<String>,
    process: Child,
}

pub struct Bars {
    /// The screen of a secondary taskbar. None on the primary one.
    device: Option<String>,
    children: Vec<Helper>,
    retry: Vec<(Vec<String>, Instant)>,
    next: Instant,
    /// Parts that crashed again and again: these start with less, and these
    /// not at all.
    safe: Vec<Vec<String>>,
    off: Vec<Vec<String>>,
    /// Draw the desktop as well, on systems that have one of their own.
    pub desktop: bool,
}

impl Helper {
    fn stop(mut self) {
        if self.arguments == [BACKDROP] {
            // The desktop may still copy files. It leaves by itself when that
            // is done, also after this process is gone.
            // SAFETY: the process was not waited for, so the ID is still its own.
            unsafe { libc::kill(self.process.id() as i32, libc::SIGTERM) };
            std::thread::spawn(move || self.process.wait());
        } else {
            // The other taskbars have nothing to save.
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }
}

impl Bars {
    pub fn new(
        helper: bool,
        _standalone: bool,
        _verify: bool,
    ) -> Result<(Self, Option<Display>), String> {
        let device = helper
            .then(|| std::env::args().nth(2).ok_or("Missing display name"))
            .transpose()?;
        windows::bar_is_on(device.clone());
        let bars = Self {
            device,
            children: Vec::new(),
            retry: Vec::new(),
            next: Instant::now(),
            safe: Vec::new(),
            off: Vec::new(),
            desktop: false,
        };
        let display = displays::all()
            .ok()
            .and_then(|displays| bars.own(&displays));
        if helper && display.is_none() {
            return Err("The display is no longer connected.".into());
        }
        Ok((bars, display))
    }

    fn own(&self, displays: &[Display]) -> Option<Display> {
        displays
            .iter()
            .find(|display| match &self.device {
                Some(device) => !display.primary && display.device == *device,
                None => display.primary,
            })
            .cloned()
    }

    /// The desktop can be turned off in the settings, and a taskbar whose
    /// display is gone must not stay, also when it does not leave by itself.
    fn stop_unwanted(&mut self, wanted: &[Vec<String>]) {
        self.children
            .extract_if(.., |helper| !wanted.contains(&helper.arguments))
            .for_each(Helper::stop);
    }

    /// Sends an action to the primary taskbar. False when this is that one.
    pub fn forward(&self, action: usize) -> bool {
        if self.device.is_none() {
            return false;
        }
        current::forward(action);
        true
    }

    /// Follows display changes. False ends this taskbar.
    pub fn poll(&mut self, host: &mut native::Host) -> bool {
        let now = Instant::now();
        if now < self.next && !ENDED.swap(false, Ordering::AcqRel) {
            return true;
        }
        self.next = now + REFRESH;
        // Displays can disappear for a moment after sleep. Keep the bar.
        let Some(displays) = displays::all().ok().filter(|displays| !displays.is_empty()) else {
            return true;
        };
        let Some(own) = self.own(&displays) else {
            return false;
        };
        host.set_display(own);
        if self.device.is_some() {
            return true;
        }
        self.retry.retain(|(_, until)| *until > now);
        let mut broken = Vec::new();
        self.children.retain_mut(|helper| {
            let Ok(Some(status)) = helper.process.try_wait() else {
                return true;
            };
            // A bar leaves by itself when its screen is unplugged.
            if !status.success() {
                broken.push(helper.arguments.clone());
            }
            false
        });
        for arguments in broken {
            self.broke(arguments);
        }
        if AGAIN.swap(false, Ordering::AcqRel) {
            for arguments in self.safe.drain(..).chain(self.off.drain(..)) {
                keeper::forget(&arguments.join(" "));
                self.children
                    .extract_if(.., |helper| helper.arguments == arguments)
                    .for_each(Helper::stop);
            }
        }
        // On a desktop of its own, leaving ours out brings that one back.
        let desktop = session::own() || (self.desktop && !keeper::safe());
        let mut wanted = helpers(&displays, desktop);
        wanted.retain(|arguments| {
            let less = arguments[0] == BACKDROP && self.safe.contains(arguments);
            !self.off.contains(arguments) && (session::own() || !less)
        });
        self.stop_unwanted(&wanted);
        for arguments in wanted {
            if self
                .children
                .iter()
                .any(|child| child.arguments == arguments)
                || self.retry.iter().any(|(failed, _)| *failed == arguments)
            {
                continue;
            }
            match start(&arguments, keeper::safe() || self.safe.contains(&arguments)) {
                Ok(process) => self.children.push(Helper { arguments, process }),
                Err(error) => {
                    crate::log(&format!("Starting {}: {error}", arguments.join(" ")));
                    self.retry.push((arguments, now + RETRY));
                }
            }
        }
        true
    }
}

impl Bars {
    /// A part ended by itself. It comes back with the next look, unless it
    /// does so again and again.
    fn broke(&mut self, arguments: Vec<String>) {
        let part = arguments.join(" ");
        let next = keeper::note(&part);
        crate::log(&format!("{part} ended by itself. {next:?}"));
        match next {
            Next::Restart => {}
            Next::Safe => {
                self.safe.push(arguments);
                keeper::notice::tell(|| {
                    AGAIN.store(true, Ordering::Release);
                    ENDED.store(true, Ordering::Release);
                    native::wake();
                });
            }
            Next::GiveUp => self.off.push(arguments),
        }
    }
}

/// What the primary taskbar has to keep running.
fn helpers(displays: &[Display], desktop: bool) -> Vec<Vec<String>> {
    displays
        .iter()
        .filter(|display| !display.primary)
        .map(|display| vec!["--display-bar".into(), display.device.clone()])
        .chain(desktop.then(|| vec![BACKDROP.into()]))
        .collect()
}

fn start(arguments: &[String], safe: bool) -> std::io::Result<Child> {
    let mut command = Command::new(std::env::current_exe()?);
    command.args(arguments);
    if safe {
        keeper::make_safe(&mut command);
    }
    let parent = std::process::id();
    // The kernel closes the extra bars if this process crashes.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::getppid() as u32 != parent {
                return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    let child = command.spawn()?;
    wake_at_the_end(child.id());
    Ok(child)
}

/// Nothing is drawn while nothing changes, so the end of a part has to say so.
/// It is left for `try_wait`, which reads how it ended.
fn wake_at_the_end(process: u32) {
    std::thread::spawn(move || {
        // SAFETY: an empty record that the call fills in.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let flags = libc::WEXITED | libc::WNOWAIT;
        // SAFETY: the pointer is valid for the call.
        while unsafe { libc::waitid(libc::P_PID, process, &mut info, flags) } != 0
            && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
        {}
        ENDED.store(true, Ordering::Release);
        native::wake();
    });
}

impl Drop for Bars {
    fn drop(&mut self) {
        self.children.drain(..).for_each(Helper::stop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_desktop_gets_time_to_finish() {
        let folder = std::env::temp_dir().join(format!("shellwiz-bars-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let helper = |arguments: &str, name: &str| {
            let (ready, done) = (folder.join(name), folder.join(format!("{name}-done")));
            let script =
                r#"trap 'sleep 0.3; : > "$1"; exit' TERM; : > "$0"; while :; do sleep 0.05; done"#;
            let process = Command::new("sh")
                .args(["-c", script])
                .args([&ready, &done])
                .spawn()
                .unwrap();
            while !ready.exists() {
                std::thread::sleep(Duration::from_millis(10));
            }
            Helper {
                arguments: vec![arguments.into()],
                process,
            }
        };
        let bars = Bars {
            device: None,
            children: vec![helper(BACKDROP, "desktop"), helper("--display-bar", "bar")],
            retry: Vec::new(),
            next: Instant::now(),
            safe: Vec::new(),
            off: Vec::new(),
            desktop: true,
        };
        drop(bars);
        let start = Instant::now();
        while !folder.join("desktop-done").exists() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(folder.join("desktop-done").exists());
        assert!(!folder.join("bar-done").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_display_that_goes_leaves_no_process() {
        let helper = |name: &str| Helper {
            arguments: vec!["--display-bar".into(), name.into()],
            process: Command::new("sleep").arg("60").spawn().unwrap(),
        };
        let mut bars = Bars {
            device: None,
            children: vec![helper("HDMI-1"), helper("DP-1")],
            retry: Vec::new(),
            next: Instant::now(),
            safe: Vec::new(),
            off: Vec::new(),
            desktop: false,
        };
        let gone = bars.children[1].process.id() as i32;
        bars.stop_unwanted(&[vec!["--display-bar".into(), "HDMI-1".into()]]);
        assert_eq!(bars.children.len(), 1);
        assert_eq!(bars.children[0].arguments[1], "HDMI-1");
        // SAFETY: signal 0 only asks whether the process is there.
        assert_eq!(unsafe { libc::kill(gone, 0) }, -1);
    }

    #[test]
    fn a_bar_follows_its_display_and_never_moves_to_another() {
        let display = |device: &str, primary| Display {
            device: device.into(),
            bounds: Default::default(),
            primary,
            tray: 0,
            dpi: 96,
        };
        let bars = |device: Option<&str>| Bars {
            device: device.map(str::to_owned),
            children: Vec::new(),
            retry: Vec::new(),
            next: Instant::now(),
            safe: Vec::new(),
            off: Vec::new(),
            desktop: false,
        };
        let screens = [display("HDMI-1", false), display("eDP-1", true)];
        assert_eq!(bars(None).own(&screens).unwrap().device, "eDP-1");
        assert_eq!(bars(Some("HDMI-1")).own(&screens).unwrap().device, "HDMI-1");
        // It became the primary display, which already has a bar.
        assert!(bars(Some("eDP-1")).own(&screens).is_none());
        assert!(bars(Some("DP-3")).own(&screens).is_none());
        assert_eq!(helpers(&screens, false), [["--display-bar", "HDMI-1"]]);
        assert_eq!(helpers(&screens, true).last().unwrap(), &["--backdrop"]);
    }
}
