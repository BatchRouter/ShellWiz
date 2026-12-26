//! What happens when a device is connected.
use super::{
    Apps, Place,
    native::{self, Action, Media},
};
use crate::{
    center::{self, Job},
    desktop::switch_row,
};
use eframe::egui::{ComboBox, Ui};
use wiz_ui::settings::settings_card;

fn label_of(action: &Action) -> &str {
    match action {
        Action::Ask => "Ask me",
        Action::Nothing => "Do nothing",
        Action::Folder => "Open the folder",
        Action::App(app) => &app.name,
    }
}

#[derive(Default)]
pub struct Card {
    job: Job<Option<Media>>,
    now: Option<Media>,
    /// Whether the rarely needed choices are open.
    more: bool,
}

impl Apps {
    pub(super) fn read_media(&mut self, ui: &Ui) {
        self.media.job.start(ui, native::media);
    }

    pub(super) fn take_media(&mut self) {
        if let Some(media) = self.media.job.finished() {
            self.media.now = media;
        }
    }

    pub(super) fn media_card(&mut self, ui: &mut Ui) {
        let Some(media) = self.media.now.clone() else {
            return;
        };
        settings_card(ui, "When you connect a device", None, |ui| {
            self.problem(ui, Place::Media);
            let mut wanted = media.clone();
            switch_row(ui, "Make drives ready to use", &mut wanted.mount);
            switch_row(ui, "Open their folder", &mut wanted.open);
            let mut ask = !wanted.never;
            switch_row(ui, "Ask or open an app for what is on them", &mut ask);
            wanted.never = !ask;
            let mut change = None;
            for (key, old, new) in [
                (native::MOUNT, media.mount, wanted.mount),
                (native::OPEN, media.open, wanted.open),
                (native::NEVER, media.never, wanted.never),
            ] {
                if old != new {
                    change = Some((key, new));
                }
            }
            if let Some((key, on)) = change
                && !self.change.busy()
            {
                self.media.now = Some(wanted);
                self.save(ui, Place::Media, move || native::set_media(key, on));
            }
            if media.never {
                return;
            }
            let pressed = center::more(ui, self.media.more, |ui| {
                for content in &media.contents {
                    let mut action = content.action.clone();
                    center::row(ui, content.name, "", |ui| {
                        ComboBox::from_id_salt(content.kind)
                            .width(210.)
                            .selected_text(label_of(&content.action))
                            .show_ui(ui, |ui| {
                                let apps = content.apps.iter().cloned().map(Action::App);
                                for one in [Action::Ask, Action::Nothing, Action::Folder]
                                    .into_iter()
                                    .chain(apps)
                                {
                                    let label = label_of(&one).to_owned();
                                    ui.selectable_value(&mut action, one, label);
                                }
                            });
                    });
                    if action != content.action && !self.change.busy() {
                        let kind = content.kind;
                        for one in self.media.now.iter_mut().flat_map(|m| &mut m.contents) {
                            if one.kind == kind {
                                one.action = action.clone();
                            }
                        }
                        self.save(ui, Place::Media, move || native::set_content(kind, &action));
                    }
                }
            });
            if pressed {
                self.media.more = !self.media.more;
            }
        });
    }
}
