//! The passwords that apps saved in the keyring of the system: find, look at
//! and remove them. The page asks for the person's own password first, so that
//! nobody reads them on a computer that was left alone.
#[path = "../linux/pages/passwords.rs"]
mod native;

use super::accounts::{Secret, check_own, secret_box};
use crate::center::{self, Job};
use eframe::egui::{Label, RichText, Ui};
use native::{Kept, Ring, Saved};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "passwords",
    title: "Saved passwords",
    words: "keyring keys secrets logins wallet credentials remove forget show",
    rows: &[],
    show: |ui, shown| shown.state::<Passwords>().show(ui),
};

/// Without a key or a click for this long, the page asks again.
const CLOSES: Duration = Duration::from_secs(5 * 60);
const VISIBLE: Duration = Duration::from_secs(30);
const MOST_ROWS: usize = 60;

/// What is open under one of the rows.
enum Below {
    /// The secret and since when it can be seen.
    Shown(Secret, Instant),
    Asking,
    /// Why nothing was shown or removed.
    Failed(String),
}

enum Done {
    Shown(Result<Secret, String>),
    Changed(Result<(), String>),
}

/// What is only there while the page is open for reading.
struct Open {
    kept: Option<Result<Kept, String>>,
    read: Job<Result<Kept, String>>,
    find: String,
    below: Option<(Saved, Below)>,
    /// What runs now, and for which entry.
    job: Job<Done>,
    of: Option<Saved>,
    /// Why a keyring stays locked.
    error: Option<String>,
    used: Instant,
}

#[derive(Default)]
pub struct Passwords {
    typed: Secret,
    check: Job<Result<(), &'static str>>,
    wrong: Option<&'static str>,
    open: Option<Open>,
}

impl Passwords {
    pub fn show(&mut self, ui: &mut Ui) {
        let now = Instant::now();
        if let Some(open) = &mut self.open {
            // First, because the event that comes after a long time must not
            // keep it open.
            if now - open.used >= CLOSES {
                self.open = None;
            } else {
                if ui.input(|input| !input.events.is_empty()) {
                    open.used = now;
                }
                ui.ctx().request_repaint_after(CLOSES - (now - open.used));
            }
        }
        match &mut self.open {
            Some(open) => open.show(ui),
            None => self.ask(ui),
        }
    }

    fn ask(&mut self, ui: &mut Ui) {
        if let Some(checked) = self.check.finished() {
            self.typed = Secret::default();
            match checked {
                Ok(()) => {
                    self.wrong = None;
                    self.open = Some(Open::new());
                    ui.ctx().request_repaint();
                    return;
                }
                Err(why) => self.wrong = Some(why),
            }
        }
        let hint = "Apps keep passwords and keys here. Type your password to see them.";
        settings_card(ui, "Saved passwords", Some(hint), |ui| {
            let busy = self.check.busy();
            let entered = ui
                .add_enabled_ui(!busy, |ui| {
                    secret_box(ui, "own password", "Your password", &mut self.typed)
                })
                .inner;
            if busy {
                center::waiting(ui, "Checking");
            } else if let Some(wrong) = self.wrong {
                center::warning(ui, wrong);
            }
            let ready = !busy && !self.typed.is_empty();
            let button = Button::primary(Icon::Unlock, "Show the list");
            let pressed = ui.add_enabled(ready, button).clicked();
            if ready && (pressed || entered) {
                self.wrong = None;
                let typed = std::mem::take(&mut self.typed);
                self.check.start(ui, move || check_own(&typed));
            }
        });
    }
}

/// Whether the entry has every word that was typed.
fn fits(saved: &Saved, find: &str) -> bool {
    let text = format!("{} {}", saved.name, saved.about).to_lowercase();
    find.to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

impl Open {
    fn new() -> Self {
        Self {
            kept: None,
            read: Job::default(),
            find: String::new(),
            below: None,
            job: Job::default(),
            of: None,
            error: None,
            used: Instant::now(),
        }
    }

    fn update(&mut self, ui: &Ui) {
        if let Some(kept) = self.read.finished() {
            self.kept = Some(kept);
        }
        if let Some(done) = self.job.finished() {
            let of = self.of.take();
            match done {
                Done::Shown(Ok(secret)) => {
                    self.below = of.map(|of| (of, Below::Shown(secret, Instant::now())));
                }
                Done::Changed(Ok(())) => self.read_again(ui),
                Done::Shown(Err(error)) | Done::Changed(Err(error)) => match of {
                    // Under its row, so that the others stay where they are.
                    Some(of) => self.below = Some((of, Below::Failed(error))),
                    None => self.error = Some(error),
                },
            }
        }
        if self.kept.is_none() && !self.read.busy() {
            self.read.start(ui, native::read);
        }
        if let Some((_, Below::Shown(_, since))) = &self.below {
            let seen = since.elapsed();
            if seen >= VISIBLE {
                self.below = None;
            } else {
                ui.ctx().request_repaint_after(VISIBLE - seen);
            }
        }
    }

    fn read_again(&mut self, ui: &Ui) {
        self.below = None;
        self.read.start(ui, native::read);
    }

    fn run(&mut self, ui: &Ui, of: Option<Saved>, work: impl FnOnce() -> Done + Send + 'static) {
        self.error = None;
        self.of = of;
        self.job.start(ui, work);
    }

    fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let kept = match self.kept.take() {
            None => return center::waiting(ui, "Reading what is saved"),
            Some(Err(error)) => {
                center::muted(ui, &error);
                self.kept = Some(Err(error));
                return;
            }
            Some(Ok(kept)) => kept,
        };
        if !kept.locked.is_empty() {
            self.locked(ui, &kept.locked);
        }
        let hint = "Removing one makes its app ask again. An app can also lose what it \
                    protected with a key from here.";
        settings_card(ui, "Saved passwords", Some(hint), |ui| {
            self.list(ui, &kept.saved);
        });
        self.kept = Some(Ok(kept));
    }

    fn locked(&mut self, ui: &mut Ui, rings: &[Ring]) {
        settings_card(ui, "Locked", None, |ui| {
            for ring in rings {
                let name = if ring.name.is_empty() {
                    "Without a name"
                } else {
                    &ring.name
                };
                let detail = "It has a password of its own.";
                let pressed = center::row(ui, name, detail, |ui| {
                    let button = Button::secondary(Icon::Unlock, "Unlock");
                    ui.add_enabled(!self.job.busy(), button).clicked()
                });
                if pressed {
                    let ring = ring.clone();
                    self.run(ui, None, move || Done::Changed(native::unlock(&ring)));
                }
            }
            if let Some(error) = &self.error {
                center::warning(ui, error);
            }
        });
    }

    fn list(&mut self, ui: &mut Ui, saved: &[Saved]) {
        if saved.is_empty() {
            return center::muted(ui, "Nothing is saved.");
        }
        wiz_ui::text_edit(ui, &mut self.find)
            .hint_text("Search")
            .desired_width(280.)
            .show(ui);
        let found: Vec<_> = saved
            .iter()
            .filter(|saved| fits(saved, &self.find))
            .collect();
        if found.is_empty() {
            center::muted(ui, "Nothing here has these words.");
        }
        for saved in found.iter().take(MOST_ROWS) {
            ui.push_id(saved.place.as_str(), |ui| self.row(ui, saved));
        }
        if let Some(more) = found.len().checked_sub(MOST_ROWS).filter(|more| *more > 0) {
            center::muted(ui, &format!("{more} more. Search to find them."));
        }
    }

    fn row(&mut self, ui: &mut Ui, saved: &Saved) {
        let below = self.below.as_ref().filter(|(of, _)| of == saved);
        let shown = matches!(below, Some((_, Below::Shown(..))));
        let idle = !self.job.busy();
        let mut look = false;
        let mut ask = false;
        center::row(ui, &saved.name, &saved.about, |ui| {
            let label = format!("Remove {}", saved.name);
            let button = Button::icon(Icon::Trash, &label);
            ask = ui.add_enabled(idle, button).clicked();
            let label = if shown { "Hide" } else { "Show" };
            let button = Button::secondary(Icon::View, label);
            look = ui.add_enabled(idle, button).clicked();
        });
        if look {
            self.below = None;
            if !shown {
                let place = saved.place.clone();
                self.run(ui, Some(saved.clone()), move || {
                    Done::Shown(native::show(&place))
                });
            }
        }
        if ask {
            self.error = None;
            self.below = Some((saved.clone(), Below::Asking));
        }
        let mut remove = false;
        let mut cancel = false;
        match self.below.as_ref().filter(|(of, _)| of == saved) {
            Some((_, Below::Shown(secret, _))) => {
                ui.indent("secret", |ui| {
                    let text = RichText::new(secret.text()).monospace();
                    ui.add(Label::new(text).wrap());
                });
            }
            Some((_, Below::Asking)) => {
                ui.indent("remove", |ui| {
                    center::muted(ui, "This cannot be undone.");
                    ui.horizontal(|ui| {
                        let button = Button::primary(Icon::Trash, "Remove it");
                        remove = ui.add_enabled(idle, button).clicked();
                        cancel = ui.add(Button::secondary(Icon::Close, "Cancel")).clicked();
                    });
                });
            }
            Some((_, Below::Failed(error))) => {
                ui.indent("failed", |ui| center::warning(ui, error));
            }
            None => {}
        }
        if cancel || remove {
            self.below = None;
        }
        if remove {
            let place = saved.place.clone();
            self.run(ui, Some(saved.clone()), move || {
                Done::Changed(native::remove(&place))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Context};

    fn saved(name: &str, about: &str) -> Saved {
        Saved {
            place: format!("/x/{}", name.len()).try_into().unwrap(),
            name: name.into(),
            about: about.into(),
        }
    }

    #[test]
    fn every_typed_word_has_to_be_there() {
        let mail = saved("Mail", "anna on mail.example");
        assert!(fits(&mail, ""));
        assert!(fits(&mail, "ANNA mail"));
        assert!(!fits(&mail, "anna chat"));
    }

    fn frame(ctx: &Context, page: &mut Passwords) {
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| page.show(ui));
    }

    #[test]
    fn the_list_closes_again_when_nobody_uses_it() {
        let ctx = Context::default();
        shellwiz::configure_ui(&ctx, true);
        let mut open = Open::new();
        open.kept = Some(Ok(Kept {
            saved: vec![saved("Mail", "anna")],
            locked: Vec::new(),
        }));
        let mut page = Passwords {
            open: Some(open),
            ..Default::default()
        };
        frame(&ctx, &mut page);
        assert!(page.open.is_some());
        let long_ago = Instant::now().checked_sub(CLOSES);
        if let (Some(open), Some(long_ago)) = (&mut page.open, long_ago) {
            open.used = long_ago;
            frame(&ctx, &mut page);
            assert!(page.open.is_none());
        }
    }

    #[test]
    fn a_shown_password_goes_away_by_itself() {
        let ctx = Context::default();
        shellwiz::configure_ui(&ctx, true);
        let mail = saved("Mail", "anna");
        let mut open = Open::new();
        open.kept = Some(Ok(Kept {
            saved: vec![mail.clone()],
            locked: Vec::new(),
        }));
        open.below = Some((
            mail.clone(),
            Below::Shown(Secret::default(), Instant::now()),
        ));
        let mut page = Passwords {
            open: Some(open),
            ..Default::default()
        };
        frame(&ctx, &mut page);
        assert!(page.open.as_ref().unwrap().below.is_some());
        if let Some(before) = Instant::now().checked_sub(VISIBLE) {
            page.open.as_mut().unwrap().below =
                Some((mail, Below::Shown(Secret::default(), before)));
            frame(&ctx, &mut page);
            assert!(page.open.as_ref().unwrap().below.is_none());
        }
    }
}
