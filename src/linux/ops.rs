//! Window menu actions.
use super::Task;
use crate::wm;

pub use crate::window::Op;

pub fn apply(op: Op, task: &Task) -> Result<(), String> {
    wm::get().apply(op, task.id)
}

pub fn maximized(task: &Task) -> bool {
    wm::get()
        .windows()
        .iter()
        .any(|window| window.id == task.id && window.maximized)
}

/// Keeps the chosen process across the confirmation dialog.
pub struct PendingEnd {
    pid: i32,
    started: String,
}

pub fn prepare_end(task: &Task) -> Result<PendingEnd, String> {
    let pid = i32::try_from(task.pid)
        .ok()
        .filter(|&pid| pid > 1)
        .ok_or("This window does not say which app it belongs to.")?;
    if task.pid == std::process::id() {
        return Err(
            "Use Close window for ShellWiz Settings. Ending it would stop the taskbar.".into(),
        );
    }
    let started = start_time(pid).ok_or("The app has already closed.")?;
    Ok(PendingEnd { pid, started })
}

impl PendingEnd {
    pub fn finish(self) -> Result<(), String> {
        // A reused process ID has a different start time.
        if start_time(self.pid).as_ref() != Some(&self.started) {
            return Err("The app has already closed.".into());
        }
        if unsafe { libc::kill(self.pid, libc::SIGKILL) } == 0 {
            Ok(())
        } else {
            Err(format!(
                "Linux could not end the app: {}",
                std::io::Error::last_os_error()
            ))
        }
    }
}

fn start_time(pid: i32) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name can contain spaces and brackets. Start time is field 22.
    let (_, fields) = stat.rsplit_once(')')?;
    fields.split_whitespace().nth(19).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(pid: u32) -> Task {
        Task {
            id: 1,
            pid,
            title: String::new(),
            app: String::new(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        }
    }

    #[test]
    fn ending_checks_the_process_identity() {
        assert!(prepare_end(&task(0)).is_err());
        assert!(prepare_end(&task(1)).is_err());
        assert!(prepare_end(&task(std::process::id())).is_err());
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let mut pending = prepare_end(&task(child.id())).unwrap();
        let started = std::mem::replace(&mut pending.started, "other".into());
        assert!(pending.finish().is_err());
        assert!(child.try_wait().unwrap().is_none());
        let pid = child.id() as i32;
        assert!(PendingEnd { pid, started }.finish().is_ok());
        assert!(!child.wait().unwrap().success());
    }
}
