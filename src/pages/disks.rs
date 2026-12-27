//! Drives and their parts: connect, take out, rename, unlock and health.
#[path = "disks/erase.rs"]
mod erase;
#[path = "../linux/pages/disks.rs"]
mod native;
#[path = "disks/protect.rs"]
mod protect;
#[path = "disks/types.rs"]
mod types;
#[path = "disks/view.rs"]
mod view;
#[path = "disks/words.rs"]
mod words;

/// What the tray's list of drives uses as well.
pub(crate) mod shared {
    pub use super::native::{open, read, run, watch};
    pub use super::protect::{Why, identity, protection};
    #[cfg(test)]
    pub use super::types::Drive;
    pub use super::types::{Block, Content, Disks, Kind, What};
    pub use super::words::size;
}

use crate::center::{self, Job};
use eframe::egui::Ui;
use erase::{Answer, Erase};
use shellwiz::catalog::Entry;
use types::{Disks, Password, What};
use wiz_ui::{Empty, Icon};

pub const PAGE: super::Page = super::Page {
    id: "disks",
    title: "Disks",
    words: "drive partition usb memory card mount unmount eject unlock encrypted health smart format",
    rows: &[],
    show: |ui, shown| shown.state::<Page>().show(ui),
};

/// A question that is open below a part.
enum Ask {
    Unlock(Password),
    Rename(String),
}

struct Form {
    drive: String,
    part: String,
    /// What the person saw when the question was opened.
    seen: protect::Identity,
    ask: Ask,
}

/// What a press on the page means.
enum Press {
    Do(What),
    Open(String),
    Ask(String, Ask),
    Send,
    Cancel,
    Erase(Option<String>),
    Partitions,
}

#[derive(Default)]
pub struct Page {
    found: Option<Result<Disks, String>>,
    read: Job<(Result<Disks, String>, Option<Entry>)>,
    /// The app for changing parts, when it is installed.
    partitions: Option<Entry>,
    /// The count of changes when the last reading began.
    counted: Option<u64>,
    change: Job<Result<(), String>>,
    /// The drive that is being changed, and what to say meanwhile.
    doing: (String, &'static str),
    /// The drive the last failure belongs to, and its sentence.
    failed: Option<(String, String)>,
    form: Option<Form>,
    erase: Option<Erase>,
}

impl Page {
    fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let disks = match &self.found {
            None => return center::waiting(ui, "Reading the drives"),
            Some(Err(error)) => return center::caution(ui, error),
            Some(Ok(disks)) => disks,
        };
        if let Some((drive, error)) = &self.failed
            && disks.drive(drive).is_none()
        {
            center::failed(ui, error);
        }
        if disks.drives.is_empty() {
            Empty::new(Icon::Drive, "No drive was found", "").show(ui);
        }
        let busy = self.change.busy();
        let mut pressed = None;
        for drive in &disks.drives {
            let note = if busy && self.doing.0 == drive.id {
                view::Note::Doing(self.doing.1)
            } else {
                match &self.failed {
                    Some((id, error)) if *id == drive.id => view::Note::Failed(error),
                    _ => view::Note::None,
                }
            };
            let form = self.form.as_mut().filter(|form| form.drive == drive.id);
            let view = view::Drive {
                disks,
                drive,
                busy,
                note,
                form,
                partitions: self.partitions.is_some(),
            };
            if let Some(press) = view.show(ui) {
                pressed = Some((drive.id.clone(), press));
            }
        }
        if let Some(erase) = &mut self.erase {
            match erase.show(ui, disks) {
                Answer::Stay => {}
                Answer::Close => self.erase = None,
                Answer::Erase(what) => {
                    if let Some(erase) = self.erase.take() {
                        self.start(ui, erase.drive, erase.seen, what);
                    }
                    return;
                }
            }
        }
        if let Some((drive, press)) = pressed {
            self.press(ui, drive, press);
        }
    }

    fn update(&mut self, ui: &Ui) {
        let ctx = ui.ctx().clone();
        let viewport = ctx.viewport_id();
        native::watch("page", move || ctx.request_repaint_of(viewport));
        if let Some(result) = self.change.finished() {
            self.failed = result.err().map(|error| (self.doing.0.clone(), error));
            // An answer from before the change would show the old state.
            self.read = Job::default();
            self.counted = None;
        }
        if let Some((found, partitions)) = self.read.finished() {
            self.found = Some(found);
            self.partitions = partitions;
            self.drop_old_form();
        }
        let changes = native::changes();
        if !self.read.busy() && self.counted != Some(changes) {
            self.counted = Some(changes);
            self.read.start(ui, move || {
                // Signals come in bursts.
                std::thread::sleep(std::time::Duration::from_millis(150));
                (native::read(), native::partition_app())
            });
        }
    }

    /// A question about a drive that is no longer the same is closed.
    fn drop_old_form(&mut self) {
        let Some(Ok(disks)) = &self.found else { return };
        self.form = self
            .form
            .take()
            .filter(|form| protect::identity(disks, &form.drive).as_ref() == Some(&form.seen));
    }

    fn press(&mut self, ui: &Ui, drive: String, press: Press) {
        let Some(Ok(disks)) = &self.found else { return };
        let Some(seen) = protect::identity(disks, &drive) else {
            return;
        };
        self.failed = None;
        match press {
            Press::Cancel => self.form = None,
            Press::Erase(part) => {
                let name = disks.drive(&drive).map(|drive| drive.name.clone());
                let name = name.unwrap_or_default();
                self.erase = Some(Erase::new(drive, part, seen, name));
            }
            Press::Partitions => {
                let Some(app) = self.partitions.clone() else {
                    return;
                };
                self.doing = (drive, "Opening");
                self.change.start(ui, move || native::launch(&app));
            }
            Press::Ask(part, ask) => {
                self.form = Some(Form {
                    drive,
                    part,
                    seen,
                    ask,
                });
            }
            Press::Send => {
                let Some(form) = self.form.take() else { return };
                let what = match form.ask {
                    Ask::Unlock(password) => What::Unlock(form.part, password),
                    Ask::Rename(name) => What::Rename(form.part, name.trim().to_owned()),
                };
                self.start(ui, form.drive, form.seen, what);
            }
            Press::Open(folder) => {
                self.doing = (drive, "Opening");
                self.change.start(ui, move || native::open(&folder));
            }
            Press::Do(what) => self.start(ui, drive, seen, what),
        }
    }

    fn start(&mut self, ui: &Ui, drive: String, seen: protect::Identity, what: What) {
        self.doing = (drive.clone(), words::doing(&what));
        self.change
            .start(ui, move || native::run(&seen, &drive, what));
    }
}
