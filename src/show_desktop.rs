//! Show Desktop tracks only the Window Manager changes ShellWiz requested.

use std::collections::HashMap;
use std::mem::size_of;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, IsZoomed, SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE,
    SetForegroundWindow, ShowWindowAsync,
};

use crate::tasks::Task;

const SETTLE: Duration = Duration::from_secs(2);
const PARTIAL: &str =
    "Windows did not finish changing every window. Some may already have changed.";

#[derive(Clone, Copy, PartialEq, Eq)]
struct WindowId {
    handle: isize,
    pid: u32,
}

impl WindowId {
    fn hwnd(self) -> HWND {
        self.handle as HWND
    }

    fn current(self) -> Option<HWND> {
        let hwnd = self.hwnd();
        (self.pid != 0 && pid(hwnd) == self.pid && unsafe { IsWindowVisible(hwnd) } != 0)
            .then_some(hwnd)
    }

    fn available(self) -> Option<HWND> {
        let hwnd = self.current()?;
        let mut cloak = 0u32;
        let success = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&mut cloak as *mut u32).cast(),
                size_of::<u32>() as u32,
            )
        } >= 0;
        (!success || cloak == 0).then_some(hwnd)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Minimizing(Instant),
    Minimized,
    Restoring(Instant),
    RestoreFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Wait,
    Minimized,
    Minimize,
    Restore,
    Remove,
    MinimizeTimedOut,
    RestoreTimedOut,
}

fn next_step(phase: Phase, wants_desktop: bool, iconic: bool, now: Instant) -> Step {
    match (phase, wants_desktop, iconic) {
        (Phase::Minimizing(_), true, true) => Step::Minimized,
        (Phase::Minimizing(_), false, true) => Step::Restore,
        (Phase::Minimizing(started), _, false) if now.duration_since(started) >= SETTLE => {
            Step::MinimizeTimedOut
        }
        (Phase::Minimized | Phase::RestoreFailed, _, false) => Step::Remove,
        (Phase::Minimized, false, true) => Step::Restore,
        (Phase::RestoreFailed, true, true) => Step::Minimized,
        (Phase::Restoring(_), true, false) => Step::Minimize,
        (Phase::Restoring(_), false, false) => Step::Remove,
        (Phase::Restoring(started), _, true) if now.duration_since(started) >= SETTLE => {
            Step::RestoreTimedOut
        }
        _ => Step::Wait,
    }
}

struct Window {
    id: WindowId,
    maximized: bool,
    phase: Phase,
}

impl Window {
    fn minimize(&self) -> bool {
        self.show(SW_SHOWMINNOACTIVE)
    }

    fn restore(&self) -> bool {
        // For ordinary windows this keeps their position without activation.
        // Windows exposes the maximized state through a separate show command.
        self.show(if self.maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOWNOACTIVATE
        })
    }

    fn show(&self, command: i32) -> bool {
        self.id
            .available()
            .is_some_and(|hwnd| unsafe { ShowWindowAsync(hwnd, command) } != 0)
    }
}

struct Batch {
    // Enumerate once and restore in reverse of the original front-to-back order.
    windows: Vec<Window>,
    wants_desktop: bool,
    previous_active: Option<WindowId>,
    focus_after_restore: bool,
}

#[derive(Default)]
pub struct ShowDesktop {
    batch: Option<Batch>,
}

impl ShowDesktop {
    pub fn toggle(&mut self, tasks: &[Task], active: isize) -> Result<(), String> {
        if let Some(batch) = &mut self.batch {
            if !batch.wants_desktop
                && batch
                    .windows
                    .iter()
                    .all(|window| window.phase == Phase::RestoreFailed)
            {
                for window in &mut batch.windows {
                    window.phase = Phase::Minimized;
                }
            } else {
                batch.wants_desktop = !batch.wants_desktop;
            }
            batch.focus_after_restore = !batch.wants_desktop && desktop_has_focus();
            return self.poll();
        }

        let (windows, partial) = queue_minimizes(tasks);
        if !windows.is_empty() {
            let previous_active = windows
                .iter()
                .find(|window| window.id.handle == active)
                .map(|window| window.id);
            self.batch = Some(Batch {
                windows,
                wants_desktop: true,
                previous_active,
                focus_after_restore: false,
            });
        }
        if partial { Err(PARTIAL.into()) } else { Ok(()) }
    }

    pub fn poll(&mut self) -> Result<(), String> {
        let Some(batch) = &mut self.batch else {
            return Ok(());
        };
        let now = Instant::now();
        let mut partial = false;
        batch.windows.retain_mut(|window| {
            let Some(hwnd) = window.id.current() else {
                return false;
            };
            let iconic = unsafe { IsIconic(hwnd) } != 0;
            match next_step(window.phase, batch.wants_desktop, iconic, now) {
                Step::Wait => {}
                Step::Minimized => window.phase = Phase::Minimized,
                Step::Minimize => {
                    if !window.minimize() {
                        partial = true;
                        return false;
                    }
                    window.phase = Phase::Minimizing(now);
                }
                Step::Restore => {
                    if window.restore() {
                        window.phase = Phase::Restoring(now);
                    } else {
                        partial = true;
                        window.phase = Phase::RestoreFailed;
                    }
                }
                Step::Remove => return false,
                Step::MinimizeTimedOut => {
                    partial = true;
                    // Pair a delayed minimize with a restore on the same
                    // window queue when the user has canceled Show Desktop.
                    if !batch.wants_desktop && (unsafe { IsZoomed(hwnd) } != 0) == window.maximized
                    {
                        window.restore();
                    }
                    return false;
                }
                Step::RestoreTimedOut => {
                    partial = true;
                    if batch.wants_desktop {
                        // The pending restore may still arrive after its timeout.
                        window.minimize();
                        window.phase = Phase::Minimized;
                    } else {
                        window.phase = Phase::RestoreFailed;
                    }
                }
            }
            true
        });
        if batch.windows.is_empty() {
            if batch.focus_after_restore
                && desktop_has_focus()
                && let Some(hwnd) = batch.previous_active.and_then(WindowId::available)
                && unsafe { IsIconic(hwnd) } == 0
            {
                // This is the only explicit focus request in a batch.
                unsafe { SetForegroundWindow(hwnd) };
            }
            self.batch = None;
        }
        if partial { Err(PARTIAL.into()) } else { Ok(()) }
    }

    pub fn is_pending(&self) -> bool {
        self.batch.as_ref().is_some_and(|batch| {
            batch
                .windows
                .iter()
                .any(|window| matches!(window.phase, Phase::Minimizing(_) | Phase::Restoring(_)))
        })
    }
}

fn queue_minimizes(tasks: &[Task]) -> (Vec<Window>, bool) {
    let candidates: HashMap<_, _> = tasks.iter().map(|task| (task.id, task.pid)).collect();
    let mut order: Vec<isize> = Vec::new();
    // EnumWindows calls back synchronously without waiting on the target apps.
    unsafe { EnumWindows(Some(collect), (&mut order as *mut Vec<isize>) as LPARAM) };
    let mut windows = Vec::new();
    let mut partial = false;
    for handle in order.into_iter().rev() {
        let Some(&pid) = candidates.get(&handle) else {
            continue;
        };
        let id = WindowId { handle, pid };
        let Some(hwnd) = id.available() else {
            continue;
        };
        if unsafe { IsIconic(hwnd) } != 0 {
            continue;
        }
        let window = Window {
            id,
            maximized: unsafe { IsZoomed(hwnd) } != 0,
            phase: Phase::Minimizing(Instant::now()),
        };
        if window.minimize() {
            windows.push(window);
        } else {
            partial = true;
        }
    }
    (windows, partial)
}

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> i32 {
    unsafe { &mut *(data as *mut Vec<isize>) }.push(hwnd as isize);
    1
}

fn pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

fn desktop_has_focus() -> bool {
    let foreground = unsafe { GetForegroundWindow() };
    !foreground.is_null()
        && (foreground == unsafe { GetDesktopWindow() }
            || foreground == unsafe { GetShellWindow() }
            || pid(foreground) == unsafe { GetCurrentProcessId() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_toggle_waits_for_the_minimize_before_restoring() {
        let start = Instant::now();
        let phase = Phase::Minimizing(start);
        assert_eq!(next_step(phase, false, false, start), Step::Wait);
        assert_eq!(next_step(phase, false, true, start), Step::Restore);
        assert_eq!(next_step(phase, true, true, start), Step::Minimized);
    }

    #[test]
    fn third_toggle_during_restore_uses_the_latest_intent() {
        let start = Instant::now();
        let phase = Phase::Restoring(start);
        assert_eq!(next_step(phase, true, true, start), Step::Wait);
        assert_eq!(next_step(phase, true, false, start), Step::Minimize);
        assert_eq!(next_step(phase, false, false, start), Step::Remove);
    }

    #[test]
    fn manually_restored_windows_leave_the_show_desktop_batch() {
        let now = Instant::now();
        assert_eq!(next_step(Phase::Minimized, true, false, now), Step::Remove);
        assert_eq!(
            next_step(Phase::RestoreFailed, false, false, now),
            Step::Remove
        );
    }

    #[test]
    fn hanging_requests_time_out_and_failed_restores_do_not_spin() {
        let start = Instant::now();
        let expired = start + SETTLE;
        assert_eq!(
            next_step(Phase::Minimizing(start), false, false, expired),
            Step::MinimizeTimedOut,
        );
        assert_eq!(
            next_step(Phase::Restoring(start), false, true, expired),
            Step::RestoreTimedOut,
        );
        assert_eq!(
            next_step(Phase::RestoreFailed, false, true, expired),
            Step::Wait,
        );
    }
}
