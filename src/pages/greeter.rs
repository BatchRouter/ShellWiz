//! The screen that asks who signs in, and automatic sign-in.
#[path = "../linux/pages/greeter.rs"]
mod native;

use crate::{
    center::{self, Job},
    desktop::switch_row,
};
use eframe::egui::{self, ComboBox, DragValue, Frame, Order, Slider, Ui, vec2};
use native::{Screen, Status, Values};
use std::path::PathBuf;
use wiz_ui::{Button, Icon, palette, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "greeter",
    title: "Sign-in screen",
    words: "login greeter background user list automatic",
    rows: &[],
    show: |ui, shown| shown.state::<Greeter>().show(ui),
};

const PICKER: f32 = 230.;
/// Room kept below the last card for the bar that saves.
const BAR: f32 = 64.;
const CLOCKS: [(&str, &str); 4] = [
    ("%H:%M", "14:05"),
    ("%l:%M %p", "2:05 PM"),
    ("%a %H:%M", "Thu 14:05"),
    ("%a %-e %b  %H:%M", "Thu 31 Dec  14:05"),
];
const ALIGN: [(&str, &str); 3] = [("left", "Left"), ("center", "Middle"), ("right", "Right")];
const SCALING: [(&str, &str); 3] = [("auto", "Automatic"), ("on", "Always"), ("off", "Never")];

#[derive(Default)]
pub struct Greeter {
    screen: Option<Result<Screen, String>>,
    read: Job<Result<Screen, String>>,
    save: Job<Result<(), String>>,
    /// The picture that was asked for, and the chosen file.
    pick: Job<(&'static str, Result<Option<PathBuf>, String>)>,
    form: Form,
    error: Option<String>,
    saved: bool,
    /// The last time the page was drawn, to notice when it opens again.
    drawn: u64,
}

/// What has been chosen but not saved.
#[derive(Default)]
struct Form {
    edits: Values,
    /// The cards whose rare choices are open.
    more: [bool; 4],
    /// The picture that should be asked for next.
    wanted: Option<&'static str>,
}

impl Greeter {
    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let status = match &self.screen {
            Some(Ok(Some(status))) => status.clone(),
            Some(Ok(None)) => {
                return center::muted(
                    ui,
                    "This computer's sign-in screen cannot be changed from here.",
                );
            }
            Some(Err(error)) => return center::muted(ui, error),
            None => return center::waiting(ui, "Reading the sign-in screen settings"),
        };
        let free = !self.save.busy();
        ui.add_enabled_ui(free, |ui| {
            self.form.background(ui, &status);
            self.form.signing_in(ui, &status);
            self.form.shows(ui, &status);
            self.form.look(ui, &status);
        });
        if let Some(key) = self.form.wanted.take()
            && !self.pick.busy()
        {
            self.pick.start(ui, move || {
                let picked = native::pick_file("Choose a picture", "Pictures", native::PICTURES);
                (key, picked)
            });
        }
        self.bar(ui, &status);
    }

    fn update(&mut self, ui: &Ui) {
        let pass = ui.ctx().cumulative_pass_nr();
        let reopened = pass > self.drawn + 1;
        self.drawn = pass;
        if let Some(screen) = self.read.finished() {
            self.screen = Some(screen);
        }
        if let Some(result) = self.save.finished() {
            self.saved = result.is_ok();
            if self.saved {
                self.form.edits.clear();
            }
            self.error = result.err();
            self.start_reading(ui);
        }
        if let Some((key, picked)) = self.pick.finished() {
            match picked {
                Ok(Some(path)) => {
                    let path = path.to_string_lossy().into_owned();
                    if let Some(Ok(Some(status))) = &self.screen {
                        self.form.choose(status, key, path);
                    }
                }
                Ok(None) => {}
                Err(error) => self.error = Some(error),
            }
        }
        if reopened {
            self.saved = false;
        }
        if (reopened || self.screen.is_none()) && !self.read.busy() && !self.save.busy() {
            self.start_reading(ui);
        }
    }

    fn start_reading(&mut self, ui: &Ui) {
        self.read.start(ui, || native::read(&native::root()));
    }

    /// Stays at the bottom of the window while there is something to say.
    fn bar(&mut self, ui: &mut Ui, status: &Status) {
        // What was changed back by hand needs no saving.
        self.form
            .edits
            .retain(|key, value| status.values.get(key) != Some(value));
        let changed = !self.form.edits.is_empty();
        if changed {
            self.saved = false;
        }
        if !changed && !self.saved && self.error.is_none() {
            return;
        }
        ui.add_space(BAR);
        let width = ui.available_width();
        let bottom = ui.clip_rect().bottom() - 8.;
        let colors = palette(ui.ctx());
        egui::Area::new(ui.id().with("save-bar"))
            .order(Order::Foreground)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .fixed_pos(egui::pos2(ui.min_rect().left(), bottom))
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style())
                    .fill(colors.surface)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_width(width - 22.);
                        if let Some(error) = &self.error {
                            center::warning(ui, error);
                        }
                        if self.save.busy() {
                            center::waiting(
                                ui,
                                "Waiting for the system. It may ask for your password.",
                            );
                        } else if changed {
                            ui.horizontal(|ui| {
                                if ui.add(Button::primary(Icon::Check, "Save")).clicked() {
                                    self.error = None;
                                    let edits = self.form.edits.clone();
                                    self.save
                                        .start(ui, move || native::save(&native::root(), &edits));
                                }
                                if ui.add(Button::quiet(Icon::Back, "Undo changes")).clicked() {
                                    self.form.edits.clear();
                                    self.error = None;
                                }
                                center::muted(ui, "Not saved yet");
                            });
                        } else if self.saved {
                            center::muted(ui, "Saved.");
                        }
                    });
            });
    }
}

impl Form {
    fn value(&self, status: &Status, key: &str) -> String {
        self.edits
            .get(key)
            .or_else(|| status.values.get(key))
            .cloned()
            .unwrap_or_default()
    }

    fn on(&self, status: &Status, key: &str) -> bool {
        self.value(status, key) == "true"
    }

    fn choose(&mut self, status: &Status, key: &'static str, value: String) {
        if status.values.get(key) == Some(&value) {
            self.edits.remove(key);
        } else {
            self.edits.insert(key, value);
        }
    }

    fn switch(&mut self, ui: &mut Ui, status: &Status, key: &'static str, label: &str) {
        let old = self.on(status, key);
        let mut on = old;
        switch_row(ui, label, &mut on);
        if on != old {
            self.choose(status, key, on.to_string());
        }
    }

    /// A list of values with their names. One that is not listed is shown as
    /// it is.
    fn pick<'a>(
        &mut self,
        ui: &mut Ui,
        status: &Status,
        key: &'static str,
        (title, detail): (&str, &str),
        choices: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) {
        let current = self.value(status, key);
        let choices: Vec<_> = choices.into_iter().collect();
        let shown = choices
            .iter()
            .find(|(value, _)| *value == current)
            .map_or(current.as_str(), |(_, name)| name);
        let mut chosen = None;
        center::row(ui, title, detail, |ui| {
            ComboBox::from_id_salt(key)
                .width(PICKER)
                .truncate()
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (value, name) in &choices {
                        if ui.selectable_label(*value == current, *name).clicked() {
                            chosen = Some((*value).to_owned());
                        }
                    }
                });
        });
        if let Some(value) = chosen {
            self.choose(status, key, value);
        }
    }

    fn picture(&mut self, ui: &mut Ui, status: &Status, key: &'static str, title: &str) {
        let path = self.value(status, key);
        let name = if path.is_empty() {
            "No picture".into()
        } else {
            native::shown_name(&path)
        };
        ui.push_id(key, |ui| {
            center::row(ui, title, &name, |ui| {
                if !path.is_empty() && ui.add(Button::quiet(Icon::Close, "Remove")).clicked() {
                    self.choose(status, key, String::new());
                }
                if ui.add(Button::secondary(Icon::Image, "Choose")).clicked() {
                    self.wanted = Some(key);
                }
            });
        });
    }

    fn more(&mut self, ui: &mut Ui, card: usize, rare: impl FnOnce(&mut Self, &mut Ui)) {
        if center::more(ui, self.more[card], |ui| rare(self, ui)) {
            self.more[card] = !self.more[card];
        }
    }

    fn background(&mut self, ui: &mut Ui, status: &Status) {
        settings_card(ui, "Background", None, |ui| {
            self.picture(ui, status, "background", "Picture");
            let current = self.value(status, "background-color");
            let mut color = native::color(&current).unwrap_or_default();
            let changed = center::row(ui, "Color", "Seen where there is no picture.", |ui| {
                ui.color_edit_button_srgb(&mut color).changed()
            });
            if changed {
                let [r, g, b] = color;
                self.choose(
                    status,
                    "background-color",
                    format!("#{r:02x}{g:02x}{b:02x}"),
                );
            }
            self.switch(
                ui,
                status,
                "draw-user-backgrounds",
                "Show each person's own background",
            );
            self.more(ui, 0, |form, ui| {
                form.switch(
                    ui,
                    status,
                    "stretch-background-across-monitors",
                    "Stretch the picture over all displays",
                );
                form.switch(ui, status, "draw-grid", "Draw a grid of dots");
            });
        });
    }

    fn signing_in(&mut self, ui: &mut Ui, status: &Status) {
        settings_card(ui, "Signing in", None, |ui| {
            center::muted(ui, "These apply after the computer restarts.");
            let names: Vec<_> = status
                .accounts
                .iter()
                .map(|account| {
                    let label = if account.full_name.is_empty() {
                        account.name.clone()
                    } else {
                        format!("{} ({})", account.full_name, account.name)
                    };
                    (account.name.as_str(), label)
                })
                .collect();
            let choices = std::iter::once(("", "Nobody"))
                .chain(names.iter().map(|(name, label)| (*name, label.as_str())));
            self.pick(
                ui,
                status,
                "autologin-user",
                ("Sign in automatically", ""),
                choices,
            );
            let user = self.value(status, "autologin-user");
            if !user.is_empty() {
                center::warning(
                    ui,
                    "Anyone who starts the computer gets in without a password.",
                );
                if status
                    .accounts
                    .iter()
                    .any(|a| a.name == user && a.encrypted)
                {
                    center::warning(
                        ui,
                        "This account's folder is encrypted, so signing in automatically will fail.",
                    );
                }
                self.delay(ui, status);
            }
            self.switch(ui, status, "greeter-hide-users", "Hide the list of people");
            self.more(ui, 1, |form, ui| {
                if form.on(status, "greeter-hide-users") {
                    center::muted(ui, "A name can be typed while the list is hidden.");
                } else {
                    form.switch(
                        ui,
                        status,
                        "greeter-show-manual-login",
                        "Allow typing a name",
                    );
                }
                if status.guests {
                    form.switch(ui, status, "allow-guest", "Allow guests without a password");
                }
            });
        });
    }

    fn delay(&mut self, ui: &mut Ui, status: &Status) {
        let old: u32 = self
            .value(status, "autologin-user-timeout")
            .parse()
            .unwrap_or(0);
        let mut seconds = old;
        center::row(
            ui,
            "Wait first",
            "Touching anything stops the wait.",
            |ui| {
                ui.add(
                    DragValue::new(&mut seconds)
                        .range(0..=native::LONGEST_DELAY)
                        .clamp_existing_to_range(false)
                        .suffix(" seconds"),
                );
            },
        );
        if seconds != old {
            self.choose(status, "autologin-user-timeout", seconds.to_string());
        }
    }

    fn shows(&mut self, ui: &mut Ui, status: &Status) {
        settings_card(ui, "What it shows", None, |ui| {
            self.switch(ui, status, "show-clock", "Clock");
            if self.on(status, "show-clock") {
                let current = self.value(status, "clock-format");
                let own = format!("Your own ({current})");
                let saved = status.values.get("clock-format");
                // The format in use stays on offer after another is tried.
                let kept = saved
                    .filter(|saved| !CLOCKS.iter().any(|(code, _)| code == saved))
                    .map(|saved| (saved.as_str(), own.as_str()));
                self.pick(
                    ui,
                    status,
                    "clock-format",
                    ("Clock looks like", ""),
                    CLOCKS.into_iter().chain(kept),
                );
            }
            self.switch(ui, status, "show-hostname", "Computer name");
            self.switch(ui, status, "show-power", "Battery");
            self.more(ui, 2, |form, ui| {
                form.switch(ui, status, "show-keyboard", "Keyboard layout");
                form.switch(ui, status, "show-a11y", "Accessibility menu");
                form.switch(ui, status, "show-quit", "Menu to shut down or restart");
            });
        });
    }

    fn look(&mut self, ui: &mut Ui, status: &Status) {
        settings_card(ui, "Look", None, |ui| {
            let same = |list: &'_ [String]| -> Vec<(String, String)> {
                list.iter()
                    .map(|name| (name.clone(), name.clone()))
                    .collect()
            };
            for (key, title, list) in [
                ("theme-name", "Theme for apps", &status.themes),
                ("icon-theme-name", "Icons", &status.icons),
                ("cursor-theme-name", "Mouse pointer", &status.pointers),
            ] {
                let choices = same(list);
                let choices = choices.iter().map(|(v, n)| (v.as_str(), n.as_str()));
                self.pick(ui, status, key, (title, ""), choices);
            }
            let old: u32 = self
                .value(status, "cursor-theme-size")
                .parse()
                .unwrap_or(24);
            let mut size = old;
            center::row(ui, "Pointer size", "", |ui| {
                let (low, high) = native::POINTER_SIZES;
                ui.visuals_mut().widgets.inactive.bg_fill = palette(ui.ctx()).line;
                ui.spacing_mut().slider_width = 144.;
                ui.add(Slider::new(&mut size, low..=high).trailing_fill(true));
            });
            if size != old {
                self.choose(status, "cursor-theme-size", size.to_string());
            }
            self.more(ui, 3, |form, ui| form.rare_look(ui, status));
        });
    }

    fn rare_look(&mut self, ui: &mut Ui, status: &Status) {
        self.pick(ui, status, "content-align", ("Sign-in box", ""), ALIGN);
        self.picture(ui, status, "logo", "Picture at the bottom left");
        self.picture(
            ui,
            status,
            "other-monitors-logo",
            "Picture on other displays",
        );
        let displays = std::iter::once(("auto", "The one with the pointer")).chain(
            status
                .monitors
                .iter()
                .map(|name| (name.as_str(), name.as_str())),
        );
        self.pick(
            ui,
            status,
            "only-on-monitor",
            ("Show sign-in on", ""),
            displays,
        );
        self.pick(
            ui,
            status,
            "enable-hidpi",
            ("Larger text and controls", "For very sharp displays."),
            SCALING,
        );
        let detail = if status.numlock {
            ""
        } else {
            "Needs the numlockx package."
        };
        let old = status.numlock && self.on(status, "activate-numlock");
        let mut on = old;
        center::row(ui, "Turn on Num Lock", detail, |ui| {
            ui.add_enabled_ui(status.numlock, |ui| {
                let (area, _) = ui.allocate_exact_size(vec2(56., 32.), egui::Sense::hover());
                wiz_ui::switch_at(ui, area, &mut on, "Turn on Num Lock");
            });
        });
        if on != old {
            self.choose(status, "activate-numlock", on.to_string());
        }
        if !status.keyboards.is_empty() {
            self.pick(
                ui,
                status,
                "onscreen-keyboard-layout",
                ("On-screen keyboard", ""),
                status
                    .keyboards
                    .iter()
                    .map(|(file, name)| (file.as_str(), name.as_str())),
            );
        }
    }
}
