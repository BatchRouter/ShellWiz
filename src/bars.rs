//! One eframe event loop per monitor. The primary owns the only keyboard
//! listener and Snap Assist guard. Secondaries have no global registrations.
use crate::{
    displays::{self, Display},
    native, snap_pref,
};
use std::process::{Child, Command};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, IsWindowVisible, PostMessageW, WM_CLOSE,
};
use windows_sys::core::w;

const REFRESH: Duration = Duration::from_secs(1);
const RETRY: Duration = Duration::from_secs(8);
pub const EXIT: usize = 7;
pub const SHOW_DESKTOP: usize = 8;
pub const STANDALONE_FLAG: &str = "--standalone-bar";
pub const OVERLAY_FLAG: &str = "--overlay";

struct Parent {
    pid: u32,
    hwnd: isize,
    process: snap_pref::Handle,
    device: String,
}

impl Parent {
    fn alive(&self) -> bool {
        snap_pref::running(&self.process).unwrap_or(false) && native::alive(self.hwnd, self.pid)
    }
}

struct Bar {
    device: String,
    process: Child,
    stopping: bool,
}

impl Bar {
    fn window(&self) -> Option<HWND> {
        // The child's retained process handle keeps its identity stable while
        // FindWindowExW searches this desktop for the taskbar window.
        let mut hwnd = null_mut();
        loop {
            hwnd = unsafe { FindWindowExW(null_mut(), hwnd, null(), w!("ShellWiz Taskbar")) };
            if hwnd.is_null() {
                return None;
            }
            if native::alive(hwnd as isize, self.process.id()) {
                return Some(hwnd);
            }
        }
    }

    fn close(&mut self) {
        if self.stopping || !matches!(self.process.try_wait(), Ok(None)) {
            return;
        }
        if let Some(hwnd) = self.window() {
            self.stopping = unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0 };
        }
    }
}

pub struct Bars {
    standalone: bool,
    overlay: bool,
    spawn_secondaries: bool,
    probe_token: Option<String>,
    parent: Option<Parent>,
    children: Vec<Bar>,
    next: Instant,
    retry: Vec<(String, Instant)>,
}

fn secondary(displays: &[Display], device: &str) -> Option<Display> {
    displays
        .iter()
        .find(|d| !d.primary && d.device == device)
        .cloned()
}

fn parent_args(
    mut args: impl Iterator<Item = String>,
    standalone: bool,
    probe_token: Option<&str>,
) -> Result<(isize, u32, String), String> {
    let hwnd = args
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or("Missing taskbar window")?;
    let pid = args
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or("Missing taskbar PID")?;
    let device = args.next().ok_or("Missing display name")?;
    let flag = args.next();
    let valid_mode = matches!(
        (standalone, flag.as_deref()),
        (true, Some(STANDALONE_FLAG)) | (false, None | Some(OVERLAY_FLAG))
    );
    let valid_probe = probe_token.is_none_or(|token| {
        standalone
            && args.next().as_deref() == Some("--verify-shell")
            && args.next().as_deref() == Some("--session-token")
            && args.next().as_deref() == Some(token)
    });
    if !valid_mode || !valid_probe || args.next().is_some() {
        return Err("Invalid taskbar parent arguments.".into());
    }
    Ok((hwnd, pid, device))
}

impl Bars {
    pub fn new(
        helper: bool,
        standalone: bool,
        verify: bool,
    ) -> Result<(Self, Option<Display>), String> {
        let probe_token = (standalone && verify)
            .then(crate::session::shell_token)
            .transpose()?;
        let mut bars = Self {
            standalone,
            overlay: !standalone && std::env::args().any(|arg| arg == OVERLAY_FLAG),
            spawn_secondaries: !verify || standalone,
            probe_token,
            parent: None,
            children: Vec::new(),
            next: Instant::now(),
            retry: Vec::new(),
        };
        if !helper {
            let display = displays::snapshot(standalone)
                .ok()
                .and_then(|list| list.into_iter().find(|d| d.primary));
            return Ok((bars, display));
        }
        let (hwnd, pid, device) = parent_args(
            std::env::args().skip(2),
            standalone,
            bars.probe_token.as_deref(),
        )?;
        if pid == std::process::id() || !native::alive(hwnd, pid) {
            return Err("Invalid taskbar parent.".into());
        }
        let parent = Parent {
            hwnd,
            pid,
            process: snap_pref::open_parent(pid)?,
            device,
        };
        let display = secondary(&displays::snapshot(standalone)?, &parent.device)
            .ok_or("Secondary display no longer enabled.")?;
        bars.parent = Some(parent);
        Ok((bars, Some(display)))
    }

    pub fn forward(&self, action: usize) -> bool {
        if let Some(parent) = &self.parent {
            if parent.alive() {
                native::notify(parent.hwnd, action);
            }
            return true;
        }
        false
    }

    /// Keep a working bar on transient monitor enumeration failures.
    /// A valid snapshot disabling this specific display ends its loop.
    pub fn poll(&mut self, host: &mut native::Host) -> bool {
        if self.parent.as_ref().is_some_and(|p| !p.alive()) {
            return false;
        }
        let now = Instant::now();
        if self.next > now {
            return true;
        }
        self.next = now + REFRESH;
        let Ok(displays) = displays::snapshot(self.standalone) else {
            return true;
        };
        if let Some(parent) = &self.parent {
            let Some(target) = secondary(&displays, &parent.device) else {
                return false;
            };
            host.set_display(target);
            return true;
        }
        if let Some(primary) = displays.iter().find(|d| d.primary) {
            host.set_display(primary.clone());
        }
        if !self.spawn_secondaries {
            return true;
        }
        self.retry.retain(|(_, until)| *until > now);
        self.children.retain_mut(|bar| {
            if matches!(bar.process.try_wait(), Ok(Some(_))) {
                if !bar.stopping {
                    self.retry.push((bar.device.clone(), now + RETRY));
                }
                return false;
            }
            if secondary(&displays, &bar.device).is_none() {
                bar.close();
            }
            true
        });
        for display in displays.iter().filter(|d| !d.primary) {
            if self.children.iter().any(|b| b.device == display.device)
                || self
                    .retry
                    .iter()
                    .any(|(device, _)| device == &display.device)
            {
                continue;
            }
            match std::env::current_exe().and_then(|exe| {
                let mut command = Command::new(exe);
                command
                    .arg("--display-bar")
                    .arg(host.handle.to_string())
                    .arg(std::process::id().to_string())
                    .arg(&display.device);
                if self.standalone {
                    command.arg(STANDALONE_FLAG);
                    if let Some(token) = self.probe_token.as_deref() {
                        command.args(["--verify-shell", "--session-token", token]);
                    }
                } else if self.overlay {
                    command.arg(OVERLAY_FLAG);
                }
                command.spawn()
            }) {
                Ok(process) => self.children.push(Bar {
                    device: display.device.clone(),
                    process,
                    stopping: false,
                }),
                Err(error) => {
                    self.retry.push((display.device.clone(), now + RETRY));
                    crate::log(&format!("Starting a secondary taskbar: {error}"));
                }
            }
        }
        true
    }

    pub fn verify_secondaries(&mut self) -> Result<usize, String> {
        if self.probe_token.is_none() || self.parent.is_some() {
            return Err(
                "Secondary taskbar verification requires the isolated standalone parent.".into(),
            );
        }
        let displays = displays::snapshot(true)?;
        let expected = displays.iter().filter(|display| !display.primary);
        let count = expected.clone().count();
        if self.children.len() != count {
            return Err(format!(
                "Expected {count} secondary taskbar processes, found {}.",
                self.children.len()
            ));
        }
        for display in expected {
            let device = &display.device;
            let child = self
                .children
                .iter_mut()
                .find(|bar| &bar.device == device && !bar.stopping)
                .ok_or_else(|| format!("No secondary taskbar process for {device}."))?;
            if let Some(status) = child
                .process
                .try_wait()
                .map_err(|error| format!("Checking the secondary taskbar for {device}: {error}"))?
            {
                return Err(format!(
                    "The secondary taskbar for {device} exited with {status}."
                ));
            }
            let hwnd = child.window().ok_or_else(|| {
                format!("No secondary taskbar window for {device} on the probe desktop.")
            })?;
            let window = native::positioned(hwnd as isize);
            let screen = display.bounds;
            if unsafe { IsWindowVisible(hwnd) } == 0
                || window.left != screen.left
                || window.right != screen.right
                || window.bottom != screen.bottom
                || window.top < screen.top
                || window.top >= window.bottom
            {
                return Err(format!(
                    "The secondary taskbar for {device} is outside its display bounds."
                ));
            }
            let width = window.right - window.left;
            let height = window.bottom - window.top;
            let strip = (crate::bar_h() * display.dpi as f32 / 96.0).round() as i32;
            let y = height - (strip.clamp(1, height) + 1) / 2;
            if !native::hit(hwnd as isize, width / 2, y) {
                return Err(format!(
                    "The secondary taskbar for {device} has no hit region at its bottom strip."
                ));
            }
        }
        Ok(count)
    }
}

impl Drop for Bars {
    fn drop(&mut self) {
        for bar in &mut self.children {
            bar.close();
        }
        let deadline = Instant::now() + Duration::from_millis(800);
        while Instant::now() < deadline
            && self
                .children
                .iter_mut()
                .any(|b| matches!(b.process.try_wait(), Ok(None)))
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        // Slow helpers also exit on loss of this HWND or process. Never kill
        // a process tree that could contain apps opened by the user.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_arguments_preserve_display_identity_and_require_the_matching_mode() {
        let base = ["125", "4242", r"\\.\DISPLAY2"];
        let args = || base.into_iter().map(str::to_owned);
        let standalone_args = || args().chain([STANDALONE_FLAG.to_owned()]);
        let overlay_args = || args().chain([OVERLAY_FLAG.to_owned()]);
        let expected = (125, 4242, base[2].to_owned());

        assert_eq!(parent_args(args(), false, None).unwrap(), expected);
        assert_eq!(
            parent_args(standalone_args(), true, None).unwrap(),
            expected
        );
        assert_eq!(parent_args(overlay_args(), false, None).unwrap(), expected);
        assert!(parent_args(args(), true, None).is_err());
        assert!(parent_args(standalone_args(), false, None).is_err());
        assert!(parent_args(overlay_args(), true, None).is_err());
        assert!(parent_args(standalone_args().chain(["extra".to_owned()]), true, None).is_err());
    }

    #[test]
    fn isolated_secondary_requires_the_exact_verification_tail() {
        let standalone_args = || {
            ["125", "4242", r"\\.\DISPLAY2", STANDALONE_FLAG]
                .into_iter()
                .map(str::to_owned)
        };
        let supplied = ["--verify-shell", "--session-token", "abcd-1234"];
        let with_tail = |tail: [&str; 3]| standalone_args().chain(tail.map(str::to_owned));

        assert!(parent_args(with_tail(supplied), true, Some("abcd-1234")).is_ok());
        assert!(parent_args(with_tail(supplied), true, None).is_err());
        assert!(parent_args(with_tail(supplied), true, Some("abcd-4321")).is_err());
        assert!(parent_args(standalone_args(), true, Some("abcd-1234")).is_err());
        assert!(
            parent_args(
                with_tail(["--session-token", "--verify-shell", "abcd-1234"]),
                true,
                Some("abcd-1234")
            )
            .is_err()
        );
    }

    #[test]
    fn display_identity_survives_reordering_but_never_falls_back_to_primary() {
        let mut screens: Vec<_> = ["B", "A", "C"]
            .into_iter()
            .map(|name| Display {
                device: name.into(),
                bounds: Default::default(),
                primary: name == "A",
                tray: 0,
                dpi: 96,
            })
            .collect();
        screens.reverse();
        assert_eq!(secondary(&screens, "B").unwrap().device, "B");
        assert!(secondary(&screens, "A").is_none());
        assert!(secondary(&screens, "D").is_none());
        screens[2].primary = true;
        assert!(secondary(&screens, "B").is_none());
    }
}
