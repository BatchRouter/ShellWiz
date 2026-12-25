//! A risky change to a display, the network or the input comes back by itself
//! unless it is kept. The clock runs on its own thread, so it does not matter
//! whether the settings window is still open.
use eframe::egui::{self, Id, Ui};
use std::{
    sync::{
        Mutex, MutexGuard, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use wiz_ui::{Button, Icon, fonts};

/// How long there is to answer.
const TIME: Duration = Duration::from_secs(15);

type Action = Box<dyn FnOnce() -> Result<(), String> + Send>;

/// How to take back one change.
pub struct Undo {
    /// Changes with the same name are changes of the same thing.
    what: &'static str,
    /// Said when it cannot be taken back.
    failed: &'static str,
    back: Action,
    kept: Option<Action>,
}

impl Undo {
    /// `back` puts back exactly what was there before.
    pub fn new(
        what: &'static str,
        failed: &'static str,
        back: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Self {
        Self {
            what,
            failed,
            back: Box::new(back),
            kept: None,
        }
    }

    /// For a system that also wants to hear that the change stays.
    pub fn and_keep(mut self, keep: impl FnOnce() -> Result<(), String> + Send + 'static) -> Self {
        self.kept = Some(Box::new(keep));
        self
    }
}

/// The changes that wait for one answer.
#[derive(Default)]
struct Waiting {
    undos: Vec<Undo>,
    until: Option<Instant>,
    failed: Option<&'static str>,
}

impl Waiting {
    /// A second change of the same thing keeps the first way back, which has
    /// the oldest value. The time starts again.
    fn add(&mut self, undo: Undo, now: Instant) {
        if !self.undos.iter().any(|other| other.what == undo.what) {
            self.undos.push(undo);
        }
        self.until = Some(now + TIME);
        self.failed = None;
    }

    /// Everything, the newest first.
    fn take(&mut self) -> Vec<Undo> {
        self.until = None;
        let mut all = std::mem::take(&mut self.undos);
        all.reverse();
        all
    }

    /// What has to be taken back because nobody answered.
    fn due(&mut self, now: Instant) -> Vec<Undo> {
        if self.until.is_some_and(|until| until <= now) {
            self.take()
        } else {
            Vec::new()
        }
    }

    /// Whole seconds until the old values come back.
    fn left(&self, now: Instant) -> Option<u64> {
        let left = self.until?.saturating_duration_since(now);
        Some(left.as_secs_f32().ceil().max(1.) as u64)
    }
}

/// Takes everything back, also after one fails. Returns the first failure.
fn go_back(undos: Vec<Undo>) -> Option<&'static str> {
    let mut failed = None;
    for undo in undos {
        if (undo.back)().is_err() {
            failed = failed.or(Some(undo.failed));
        }
    }
    failed
}

static WAITING: Mutex<Waiting> = Mutex::new(Waiting {
    undos: Vec::new(),
    until: None,
    failed: None,
});
static UNDONE: AtomicU64 = AtomicU64::new(0);

fn waiting() -> MutexGuard<'static, Waiting> {
    WAITING.lock().unwrap_or_else(|held| held.into_inner())
}

/// Whether the person uses this computer from another one. A change of the
/// network can then cut them off, and nobody is here to take it back.
pub fn remote() -> bool {
    static REMOTE: OnceLock<bool> = OnceLock::new();
    *REMOTE.get_or_init(|| {
        std::env::var_os("SSH_CONNECTION").is_some()
            || crate::control::system_bus()
                .and_then(|bus| {
                    zbus::blocking::Proxy::new(
                        &bus,
                        "org.freedesktop.login1",
                        "/org/freedesktop/login1/session/auto",
                        "org.freedesktop.login1.Session",
                    )?
                    .get_property("Remote")
                })
                .unwrap_or(false)
    })
}

/// Call after a risky change that worked.
pub fn start(undo: Undo) {
    waiting().add(undo, Instant::now());
    crate::native::wake();
    thread::spawn(|| {
        thread::sleep(TIME);
        // A later change has its own thread, so nothing is due yet then.
        let due = waiting().due(Instant::now());
        finish(due);
    });
}

fn finish(undos: Vec<Undo>) {
    if undos.is_empty() {
        return;
    }
    let failed = go_back(undos);
    waiting().failed = failed;
    UNDONE.fetch_add(1, Ordering::Relaxed);
    crate::native::wake();
}

/// Counts how often old values came back, so that a page reads again.
pub fn undone() -> u64 {
    UNDONE.load(Ordering::Relaxed)
}

/// The question over the settings, or why the old value did not come back.
pub fn show(ui: &Ui) {
    let (left, failed) = {
        let waiting = waiting();
        (waiting.left(Instant::now()), waiting.failed)
    };
    if left.is_none() && failed.is_none() {
        return;
    }
    let frame = egui::Frame::popup(ui.style()).inner_margin(20);
    let modal = egui::Modal::new(Id::new("keep change")).frame(frame);
    modal.show(ui.ctx(), |ui| {
        ui.set_width(340.);
        match (left, failed) {
            (Some(left), _) => ask(ui, left),
            (None, Some(failed)) => {
                crate::center::warning(ui, failed);
                ui.add_space(12.);
                if ui.add(Button::secondary(Icon::Check, "OK")).clicked() {
                    waiting().failed = None;
                }
            }
            (None, None) => {}
        }
    });
    ui.ctx().request_repaint_after(Duration::from_millis(250));
}

fn ask(ui: &mut Ui, left: u64) {
    ui.label(fonts::heading(ui.ctx(), "Keep this change?").size(18.));
    ui.add_space(6.);
    let unit = if left == 1 { "second" } else { "seconds" };
    ui.label(format!("The old value comes back in {left} {unit}."));
    ui.add_space(12.);
    ui.horizontal(|ui| {
        if ui.add(Button::primary(Icon::Check, "Keep")).clicked() {
            let kept = waiting().take();
            thread::spawn(|| {
                for keep in kept.into_iter().filter_map(|undo| undo.kept) {
                    // The change is already there; nothing is lost if this fails.
                    let _ = keep();
                }
            });
        }
        if ui
            .add(Button::secondary(Icon::Refresh, "Go back"))
            .clicked()
        {
            let undos = waiting().take();
            thread::spawn(|| finish(undos));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, mpsc};

    fn undo(what: &'static str, old: &'static str, to: &mpsc::Sender<&'static str>) -> Undo {
        let to = to.clone();
        Undo::new(what, "It failed.", move || {
            to.send(old).map_err(|error| error.to_string())
        })
    }

    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn the_old_value_comes_back_when_nobody_answers() {
        let (sent, got) = mpsc::channel();
        let (mut waiting, start) = (Waiting::default(), Instant::now());
        assert_eq!(waiting.left(start), None);
        waiting.add(undo("wifi", "on", &sent), start);
        assert_eq!(waiting.left(start), Some(15));
        assert_eq!(waiting.left(after(start, 14)), Some(1));
        assert!(waiting.due(after(start, 14)).is_empty());
        assert_eq!(go_back(waiting.due(after(start, 15))), None);
        assert_eq!(got.try_iter().collect::<Vec<_>>(), ["on"]);
        assert_eq!(waiting.left(after(start, 15)), None);
    }

    #[test]
    fn the_oldest_value_comes_back_after_two_changes() {
        let (sent, got) = mpsc::channel();
        let (mut waiting, start) = (Waiting::default(), Instant::now());
        waiting.add(undo("scale", "100", &sent), start);
        waiting.add(undo("button", "left", &sent), after(start, 5));
        waiting.add(undo("scale", "200", &sent), after(start, 10));
        // The time starts again with each change.
        assert!(waiting.due(after(start, 20)).is_empty());
        go_back(waiting.due(after(start, 25)));
        assert_eq!(got.try_iter().collect::<Vec<_>>(), ["left", "100"]);
    }

    #[test]
    fn keeping_takes_nothing_back_and_tells_who_wants_to_know() {
        let (sent, got) = mpsc::channel();
        let (mut waiting, start) = (Waiting::default(), Instant::now());
        let kept = Arc::new(AtomicU64::new(0));
        let count = kept.clone();
        let undo = undo("display", "old", &sent).and_keep(move || {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(())
        });
        waiting.add(undo, start);
        for keep in waiting.take().into_iter().filter_map(|undo| undo.kept) {
            assert!(keep().is_ok());
        }
        assert_eq!(kept.load(Ordering::Relaxed), 1);
        assert!(waiting.due(after(start, 60)).is_empty());
        assert!(got.try_recv().is_err());
    }

    #[test]
    fn a_failure_is_said_and_the_rest_still_comes_back() {
        let (sent, got) = mpsc::channel();
        let broken = Undo::new("a", "The old value could not be put back.", || {
            Err("no".into())
        });
        let failed = go_back(vec![broken, undo("b", "old", &sent)]);
        assert_eq!(failed, Some("The old value could not be put back."));
        assert_eq!(got.try_recv(), Ok("old"));
    }

    #[test]
    fn closing_the_window_answers_nothing() {
        // Only the clock and the two buttons take the changes away.
        let (sent, got) = mpsc::channel();
        let (mut waiting, start) = (Waiting::default(), Instant::now());
        waiting.add(undo("wifi", "on", &sent), start);
        let views = crate::settings::Views::default();
        drop(views);
        go_back(waiting.due(after(start, 15)));
        assert_eq!(got.try_recv(), Ok("on"));
    }
}
