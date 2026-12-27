//! Register just the selected chords, leaving OS shortcuts and ordinary input alone.
use shellwiz::keywiz::{Action, Settings, Shortcut};
use std::{
    path::PathBuf,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
#[cfg_attr(target_os = "linux", path = "linux/hotkeys.rs")]
mod hotkeys;
use hotkeys::Hotkeys;
const BASE: usize = 0x2a20;
static PENDING: AtomicUsize = AtomicUsize::new(0);
/// When the last shortcut came.
static CAME: Mutex<Option<Instant>> = Mutex::new(None);
/// Ctrl+Shift+Esc. Windows keeps it for its own task manager.
#[cfg(target_os = "linux")]
const TASKS: Shortcut = Shortcut {
    ctrl: true,
    alt: false,
    shift: true,
    key: 0x1b,
};

pub fn accept(id: usize) -> bool {
    if !(BASE..BASE + Action::ALL.len()).contains(&id) {
        return false;
    }
    *CAME.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    PENDING.store(id, Ordering::Release);
    true
}
fn action(id: usize) -> Option<Action> {
    Action::ALL.get(id.checked_sub(BASE)?).copied()
}
/// Runs an action as if its shortcut was pressed.
#[cfg(not(windows))]
pub fn request(action: Action) {
    if let Some(index) = Action::ALL.iter().position(|&other| other == action) {
        accept(BASE + index);
    }
}
pub fn pending() -> Option<Action> {
    action(PENDING.swap(0, Ordering::AcqRel))
}
/// When the shortcut came that was handled last.
pub fn came() -> Option<Instant> {
    *CAME.lock().unwrap_or_else(PoisonError::into_inner)
}
pub struct Runtime {
    hotkeys: Hotkeys,
    settings: Option<Settings>,
    next: Instant,
    report: Option<PathBuf>,
    report_value: String,
    failed: bool,
    pub start: String,
}
impl Runtime {
    pub fn new(hwnd: isize, shared: bool) -> Self {
        Self {
            hotkeys: Hotkeys::new(hwnd),
            settings: None,
            next: Instant::now(),
            report: shellwiz::native::settings_base()
                .filter(|_| shared)
                .map(|dir| dir.join("KeyWiz/runtime.txt")),
            report_value: String::new(),
            start: String::new(),
            failed: false,
        }
    }
    /// The keys people know from elsewhere, unless they belong to something.
    #[cfg(target_os = "linux")]
    fn register_usual(&mut self, chosen: &Settings) {
        let place = Action::ALL.iter().position(|a| *a == Action::TaskManager);
        if let Some(place) = place
            && chosen.bindings().all(|(_, other)| other != TASKS)
        {
            // Another program may have them, which is as good.
            let _ = self.hotkeys.register((BASE + place) as i32, TASKS);
        }
    }
    fn clear(&mut self) {
        self.hotkeys.clear();
        self.start.clear();
    }
    pub fn background_enabled(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| s.apply_when_closed)
    }
    pub fn poll(&mut self) -> Option<String> {
        let now = Instant::now();
        if self.next > now {
            return None;
        }
        self.next = now + Duration::from_secs(1);
        let s = match Settings::read() {
            Ok(s) => {
                self.failed = false;
                s
            }
            Err(e) => {
                let first = !self.failed;
                self.failed = true;
                return first.then(|| format!("KeyWiz could not reload shortcuts. {e}"));
            }
        };
        if self.settings.as_ref() == Some(&s) && !self.hotkeys.outdated() {
            return None;
        }
        self.clear();
        let mut lines = Vec::new();
        let mut busy = 0;
        for (i, a) in Action::ALL.into_iter().enumerate() {
            let Some(chord) = s.binding(a) else { continue };
            let id = (BASE + i) as i32;
            let mut used = chord;
            let ok = self.hotkeys.register(id, chord)
                || (a == Action::Start
                    && chord == a.default_shortcut()
                    && b"WJ".iter().copied().any(|key| {
                        let alt = Shortcut {
                            key: key as u16,
                            ..chord
                        };
                        if s.bindings().any(|(_, other)| other == alt) {
                            return false;
                        }
                        used = alt;
                        self.hotkeys.register(id, alt)
                    }));
            if ok && a == Action::Start {
                self.start = used.label();
            }
            let (label, status) = if ok {
                (
                    used.label(),
                    if used == chord { "active" } else { "fallback" },
                )
            } else {
                busy += 1;
                (chord.label(), "unavailable")
            };
            lines.push(format!("{}    {label}    {status}", a.label()));
        }
        #[cfg(target_os = "linux")]
        self.register_usual(&s);
        self.settings = Some(s);
        if let Some(path) = &self.report {
            self.report_value = lines.join("\n");
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, &self.report_value);
        }
        (busy > 0).then(|| {
            format!("KeyWiz found {busy} unavailable shortcut(s). Open KeyWiz for details.")
        })
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        self.clear();
        if let Some(path) = &self.report
            && std::fs::read_to_string(path).is_ok_and(|s| s == self.report_value)
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dispatch_uses_editor_order_and_ignores_other_hotkeys() {
        for (i, a) in Action::ALL.into_iter().enumerate() {
            assert_eq!(action(BASE + i), Some(a));
        }
        for i in [0, BASE - 1, BASE + Action::ALL.len(), usize::MAX] {
            assert_eq!(action(i), None);
        }
    }
}
