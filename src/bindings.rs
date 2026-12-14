//! Register just the selected chords, leaving OS shortcuts and ordinary input alone.
use shellwiz::keywiz::{Action, Settings, Shortcut};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};
const BASE: usize = 0x2a20;
static PENDING: AtomicUsize = AtomicUsize::new(0);

pub fn accept(id: usize) -> bool {
    if !(BASE..BASE + Action::ALL.len()).contains(&id) {
        return false;
    }
    PENDING.store(id, Ordering::Release);
    true
}
fn action(id: usize) -> Option<Action> {
    Action::ALL.get(id.checked_sub(BASE)?).copied()
}
pub fn pending() -> Option<Action> {
    action(PENDING.swap(0, Ordering::AcqRel))
}
pub struct Runtime {
    hwnd: isize,
    settings: Option<Settings>,
    registered: Vec<i32>,
    next: Instant,
    report: Option<PathBuf>,
    report_value: String,
    failed: bool,
    pub start: String,
}
impl Runtime {
    pub fn new(hwnd: isize, shared: bool) -> Self {
        Self {
            hwnd,
            settings: None,
            registered: vec![],
            next: Instant::now(),
            report: if shared {
                std::env::var_os("LOCALAPPDATA")
                    .map(|dir| PathBuf::from(dir).join("KeyWiz/runtime.txt"))
            } else {
                None
            },
            report_value: String::new(),
            start: String::new(),
            failed: false,
        }
    }
    fn clear(&mut self) {
        for id in self.registered.drain(..) {
            unsafe {
                UnregisterHotKey(self.hwnd as HWND, id);
            }
        }
        self.start.clear();
    }
    fn try_chord(&mut self, id: i32, c: Shortcut) -> bool {
        if unsafe {
            RegisterHotKey(
                self.hwnd as HWND,
                id,
                c.windows_modifiers() | MOD_NOREPEAT,
                c.key as u32,
            )
        } == 0
        {
            return false;
        }
        self.registered.push(id);
        true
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
        if self.settings.as_ref() == Some(&s) {
            return None;
        }
        self.clear();
        let mut lines = Vec::new();
        let mut busy = 0;
        for (i, a) in Action::ALL.into_iter().enumerate() {
            let Some(chord) = s.binding(a) else { continue };
            let id = (BASE + i) as i32;
            let mut used = chord;
            let ok = self.try_chord(id, chord)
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
                        self.try_chord(id, alt)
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
