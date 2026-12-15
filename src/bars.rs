//! One eframe event loop per monitor. The primary owns the only keyboard
//! listener and Snap Assist guard. Secondaries have no global registrations.
use crate::{
    displays::{self, Display},
    native, snap_pref,
};
use std::process::{Child, Command};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, PostMessageW, WM_CLOSE};
use windows_sys::core::w;

const REFRESH: Duration = Duration::from_secs(1);
const RETRY: Duration = Duration::from_secs(8);
pub const EXIT: usize = 7;
pub const SHOW_DESKTOP: usize = 8;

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
    fn close(&mut self) {
        if self.stopping || !matches!(self.process.try_wait(), Ok(None)) {
            return;
        }
        // Never post to a window based solely on a title or a recycled PID.
        let mut hwnd = null_mut();
        loop {
            hwnd = unsafe { FindWindowExW(null_mut(), hwnd, null(), w!("ShellWiz Taskbar")) };
            if hwnd.is_null() {
                break;
            }
            if native::alive(hwnd as isize, self.process.id()) {
                self.stopping = unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0 };
                break;
            }
        }
    }
}

pub struct Bars {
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

impl Bars {
    pub fn new(helper: bool) -> Result<(Self, Option<Display>), String> {
        let mut bars = Self {
            parent: None,
            children: Vec::new(),
            next: Instant::now(),
            retry: Vec::new(),
        };
        if !helper {
            let display = displays::snapshot()
                .ok()
                .and_then(|list| list.into_iter().find(|d| d.primary));
            return Ok((bars, display));
        }
        let mut args = std::env::args().skip(2);
        let hwnd = args
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("Missing taskbar window")?;
        let pid = args
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("Missing taskbar PID")?;
        let device = args.next().ok_or("Missing display name")?;
        if args.next().is_some() || pid == std::process::id() || !native::alive(hwnd, pid) {
            return Err("Invalid taskbar parent.".into());
        }
        let parent = Parent {
            hwnd,
            pid,
            process: snap_pref::open_parent(pid)?,
            device,
        };
        let display = secondary(&displays::snapshot()?, &parent.device)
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
        let Ok(displays) = displays::snapshot() else {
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
                Command::new(exe)
                    .arg("--display-bar")
                    .arg(host.handle.to_string())
                    .arg(std::process::id().to_string())
                    .arg(&display.device)
                    .spawn()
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
