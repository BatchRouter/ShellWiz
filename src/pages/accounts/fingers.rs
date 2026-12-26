//! The fingerprints of the own account. The card is only there with a reader.
#[path = "../../linux/pages/accounts/fprint.rs"]
mod fprint;
#[path = "fingers/hands.rs"]
mod hands;

use super::{Secret, check_own, secret_box};
use crate::center::{self, Job};
use eframe::egui::Ui;
use fprint::{Bus, End, Info, Watch};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use wiz_ui::{Button, Icon, settings::settings_card};

/// The reader, if any, and the sentence about where it counts.
type Found = (Option<Result<Info, String>>, &'static str);

/// What waits for the own password.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Want {
    Add(usize),
    Remove(usize),
}

enum Task {
    Add(&'static str),
    Test,
    Remove(&'static str),
}

struct Running {
    job: Job<Result<End, String>>,
    watch: Arc<Watch>,
    adding: bool,
}

/// Leaving the window ends the task, which gives the reader back.
impl Drop for Running {
    fn drop(&mut self) {
        self.watch.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Fingers {
    read: Job<Found>,
    found: Option<Found>,
    chosen: Option<usize>,
    want: Option<Want>,
    typed: Secret,
    check: Job<Result<(), &'static str>>,
    wrong: Option<&'static str>,
    running: Option<Running>,
    /// How the last task ended.
    said: Option<Result<String, String>>,
    drawn: u64,
}

fn words(end: &End) -> Option<String> {
    let text = match end {
        End::Added => "The finger was added.".into(),
        End::Removed => "The finger was removed.".into(),
        End::Matched(Some(finger)) => {
            format!("That was your {}.", hands::words(finger).to_lowercase())
        }
        End::Matched(None) => "The reader knows this finger. It does not say which one.".into(),
        End::NoMatch => "The reader does not know this finger.".into(),
        End::Stopped => return None,
    };
    Some(text)
}

impl Fingers {
    /// Coming back to the page finds nothing half done.
    fn came_back(&mut self, ui: &Ui) {
        let pass = ui.ctx().cumulative_pass_nr();
        if pass != self.drawn && pass != self.drawn + 1 {
            self.want = None;
            self.typed = Secret::default();
            self.said = None;
            self.found = None;
        }
        self.drawn = pass;
    }

    fn update(&mut self, ui: &Ui) {
        self.came_back(ui);
        if let Some(found) = self.read.finished() {
            self.found = Some(found);
        }
        if let Some(running) = &mut self.running {
            running.watch.seen();
            if let Some(end) = running.job.finished() {
                self.said = match end {
                    Ok(end) => words(&end).map(Ok),
                    Err(why) => Some(Err(why)),
                };
                self.running = None;
                self.read.start(ui, fprint::look);
            } else if !running.job.busy() {
                self.running = None;
            }
        }
        if self.found.is_none() && !self.read.busy() {
            self.read.start(ui, fprint::look);
        }
        if let Some(checked) = self.check.finished()
            && let Some((Some(Ok(info)), _)) = &self.found
        {
            let info = info.clone();
            self.typed = Secret::default();
            match (checked, self.want.take()) {
                (Ok(()), Some(Want::Add(finger))) => {
                    self.start(ui, &info, Task::Add(hands::FINGERS[finger].0));
                }
                (Ok(()), Some(Want::Remove(finger))) => {
                    self.start(ui, &info, Task::Remove(hands::FINGERS[finger].0));
                }
                (Err(why), want) => {
                    self.want = want;
                    self.wrong = Some(why);
                }
                (Ok(()), None) => {}
            }
        }
    }

    fn start(&mut self, ui: &Ui, info: &Info, task: Task) {
        let (device, saved) = (info.device.clone(), info.saved.clone());
        let watch = Arc::new(Watch::default());
        let theirs = watch.clone();
        let adding = matches!(task, Task::Add(_));
        let mut job = Job::default();
        job.start(ui, move || {
            let mut reader = Bus::open(&device)?;
            match task {
                Task::Add(finger) => fprint::enroll(&mut reader, &theirs, finger),
                Task::Test => fprint::verify(&mut reader, &theirs, &saved),
                Task::Remove(finger) => fprint::remove(&mut reader, finger),
            }
        });
        self.said = None;
        self.chosen = None;
        self.running = Some(Running { job, watch, adding });
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let (info, hint) = match self.found.take() {
            Some((Some(info), hint)) => (info, hint),
            found => {
                self.found = found;
                return;
            }
        };
        settings_card(ui, "Fingerprints", Some(hint), |ui| match &info {
            Err(why) => center::warning(ui, why),
            Ok(info) if self.running.is_some() => self.waiting(ui, info),
            Ok(info) => self.idle(ui, info),
        });
        self.found = Some((Some(info), hint));
    }

    fn waiting(&mut self, ui: &mut Ui, info: &Info) {
        let Some(running) = &self.running else {
            return;
        };
        let wanted = running.watch.wanted();
        let touch = if info.swipe {
            "Swipe"
        } else {
            "Touch the reader with"
        };
        let prompt = match (&wanted, info.swipe) {
            (Some(finger), _) => {
                format!("{touch} your {}", hands::words(finger).to_lowercase())
            }
            (None, true) => "Swipe your finger across the reader".into(),
            (None, false) => "Touch the reader".into(),
        };
        center::waiting(ui, &prompt);
        if running.adding && info.stages > 0 {
            let done = running
                .watch
                .passed
                .load(Ordering::Relaxed)
                .min(info.stages);
            center::muted(ui, &format!("{done} of {} steps done", info.stages));
            let part = done as f32 / info.stages as f32;
            wiz_ui::progress(ui, "Adding the finger", part);
        }
        if let Some(note) = running.watch.note() {
            center::warning(ui, note);
        }
        if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
            running.watch.stop.store(true, Ordering::Relaxed);
        }
        // The task has to hear that the page is still here.
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }

    fn idle(&mut self, ui: &mut Ui, info: &Info) {
        match &self.said {
            Some(Ok(text)) => center::muted(ui, text),
            Some(Err(why)) => center::warning(ui, why),
            None => {}
        }
        let mut want = None;
        if info.saved.is_empty() {
            center::muted(ui, "No finger is saved.");
        }
        for (index, (name, words)) in hands::FINGERS.iter().enumerate() {
            if !info.saved.iter().any(|finger| finger == name) {
                continue;
            }
            center::row(ui, words, "", |ui| {
                let button = Button::secondary(Icon::Trash, "Remove");
                if ui.add(button).clicked() {
                    want = Some(Want::Remove(index));
                }
            });
        }
        center::muted(ui, "To add a finger, choose it here.");
        if let Some(finger) = hands::show(ui, &info.saved, self.chosen) {
            self.chosen = Some(finger);
            self.want = None;
            self.said = None;
        }
        let new = self.chosen.filter(|&finger| {
            let name = hands::FINGERS[finger].0;
            !info.saved.iter().any(|saved| saved == name)
        });
        let mut test = false;
        ui.horizontal(|ui| {
            if let Some(finger) = new {
                let label = format!("Add {}", hands::FINGERS[finger].1.to_lowercase());
                if ui.add(Button::primary(Icon::Plus, &label)).clicked() {
                    want = Some(Want::Add(finger));
                }
            }
            if !info.saved.is_empty() {
                test = ui
                    .add(Button::secondary(Icon::Fingerprint, "Test a finger"))
                    .clicked();
            }
        });
        if let Some(want) = want {
            self.want = Some(want);
            self.wrong = None;
            self.said = None;
            self.typed = Secret::default();
        }
        if test {
            self.want = None;
            self.start(ui, info, Task::Test);
        }
        // It is below the hands, so the page has to go there.
        let asked = self.want.is_some();
        center::question(ui, "finger", asked, |ui| self.ask(ui));
    }

    fn ask(&mut self, ui: &mut Ui) {
        let Some(want) = self.want else {
            return;
        };
        let (question, go) = match want {
            Want::Add(finger) => (
                format!("Type your password to add the {}.", lower(finger)),
                Button::primary(Icon::Lock, "Continue"),
            ),
            Want::Remove(finger) => (
                format!("Remove the {}? Type your password.", lower(finger)),
                Button::primary(Icon::Trash, "Remove it"),
            ),
        };
        center::muted(ui, &question);
        let busy = self.check.busy();
        let entered = ui
            .add_enabled_ui(!busy, |ui| {
                secret_box(ui, "finger password", "Your password", &mut self.typed)
            })
            .inner;
        if busy {
            center::waiting(ui, "Checking");
        } else if let Some(wrong) = self.wrong {
            center::warning(ui, wrong);
        }
        let ready = !busy && !self.typed.is_empty();
        let (pressed, cancel) = ui
            .horizontal(|ui| {
                let pressed = ui.add_enabled(ready, go).clicked();
                let cancel = ui.add(Button::secondary(Icon::Close, "Cancel")).clicked();
                (pressed, cancel)
            })
            .inner;
        if cancel {
            self.want = None;
            self.typed = Secret::default();
        } else if ready && (pressed || entered) {
            self.wrong = None;
            let typed = std::mem::take(&mut self.typed);
            self.check.start(ui, move || check_own(&typed));
        }
    }
}

fn lower(finger: usize) -> String {
    hands::FINGERS[finger].1.to_lowercase()
}
