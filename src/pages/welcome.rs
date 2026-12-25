//! The guide of the first start: a few choices that the pages have as well.
#[cfg(target_os = "linux")]
#[path = "welcome/first.rs"]
pub mod first;

use super::Shown;
use crate::{
    Action,
    desktop::colors,
    model::{Appearance, BarSize, DEFAULT_BAR_PINS, Launcher, Model},
    sketch::{self, Part},
};
use eframe::egui::{RichText, Ui};
use shellwiz::entry::{Entry, Kind};
use wiz_ui::{Button, Icon, pictures, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "welcome",
    title: "Welcome",
    words: "welcome guide first start setup begin introduction",
    rows: &[],
    show,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Look,
    Bar,
    Apps,
    Pins,
    #[cfg(target_os = "linux")]
    Privacy,
}

const STEPS: &[(Step, &str)] = &[
    (Step::Look, "Light or dark"),
    (Step::Bar, "Taskbar"),
    (Step::Apps, "Where apps are found"),
    (Step::Pins, "Apps on the taskbar"),
    #[cfg(target_os = "linux")]
    (Step::Privacy, "Privacy"),
];

#[derive(Default)]
struct Guide {
    step: usize,
    find: String,
}

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let at = shown.views.pages.get::<Guide>().step.min(STEPS.len() - 1);
    let (step, title) = STEPS[at];
    let last = at + 1 == STEPS.len();
    ui.label(
        RichText::new(format!("Step {} of {}: {title}", at + 1, STEPS.len()))
            .strong()
            .color(colors().text),
    );
    let (mut to, mut leave) = (at, false);
    ui.horizontal(|ui| {
        ui.add_enabled_ui(at > 0, |ui| {
            if ui.add(Button::secondary(Icon::Back, "Back")).clicked() {
                to = at.saturating_sub(1);
            }
        });
        let (icon, next) = if last {
            (Icon::Check, "Done")
        } else {
            (Icon::Forward, "Next")
        };
        if ui.add(Button::secondary(icon, next)).clicked() {
            (to, leave) = (at + 1, last);
        }
        if !last && ui.add(Button::quiet(Icon::Close, "Skip")).clicked() {
            leave = true;
        }
    });
    ui.add_space(4.);
    match step {
        Step::Look => light_or_dark(ui, shown),
        Step::Bar => taskbar(ui, &mut shown.model.appearance),
        Step::Apps => launcher(ui, &mut shown.model.appearance),
        Step::Pins => {
            let guide = shown.views.pages.get::<Guide>();
            pins(ui, shown.model, &mut guide.find);
        }
        #[cfg(target_os = "linux")]
        Step::Privacy => {
            // The page itself, which finds its settings by its name.
            shown.id = super::privacy::PAGE.id;
            (super::privacy::PAGE.show)(ui, shown);
            shown.id = PAGE.id;
        }
    }
    let guide = shown.views.pages.get::<Guide>();
    if leave {
        *guide = Guide::default();
        shown.action = Some(Action::Dismiss);
        ui.ctx().request_repaint();
    } else if to != at {
        guide.step = to;
        ui.ctx().request_repaint();
    }
}

#[cfg(target_os = "linux")]
fn light_or_dark(ui: &mut Ui, shown: &mut Shown<'_>) {
    crate::center::muted(
        ui,
        "This desktop is dark. Under Websites and apps you choose light, dark, or that they decide.",
    );
    shown.state::<super::look::Look>().show(ui);
}

#[cfg(not(target_os = "linux"))]
fn light_or_dark(ui: &mut Ui, shown: &mut Shown<'_>) {
    ui.label(RichText::new("This desktop is dark. Choose its colors.").color(colors().muted));
    (super::themes::PAGE.show)(ui, shown);
}

fn taskbar(ui: &mut Ui, look: &mut Appearance) {
    settings_card(ui, "Bar height", None, |ui| {
        let now = *look;
        let sizes = [
            (BarSize::Compact, "Compact"),
            (BarSize::Normal, "Normal"),
            (BarSize::Large, "Large"),
        ];
        pictures(ui, "Bar height", &mut look.bar_size, &sizes, {
            |painter, place, &bar_size| {
                let shown = Appearance { bar_size, ..now };
                sketch::paint(painter, place, &shown, Part::Height);
            }
        });
    });
    settings_card(ui, "Alignment", None, |ui| {
        let now = *look;
        let sides = [(false, "Center"), (true, "Left")];
        pictures(ui, "Alignment", &mut look.left, &sides, {
            |painter, place, &left| {
                sketch::paint(painter, place, &Appearance { left, ..now }, Part::Row);
            }
        });
    });
}

/// The launcher is opened with a key, so it comes without a button.
fn opened_from(look: Appearance, launcher: Launcher) -> Appearance {
    Appearance {
        launcher,
        start_button: launcher == Launcher::Start,
        ..look
    }
}

fn launcher(ui: &mut Ui, look: &mut Appearance) {
    settings_card(ui, "Open apps from", None, |ui| {
        let now = *look;
        let choices = [
            (Launcher::Start, "Start at the taskbar"),
            (Launcher::Middle, "Launcher in the middle"),
        ];
        let mut chosen = now.launcher;
        let answer = pictures(ui, "Open apps from", &mut chosen, &choices, {
            |painter, place, &launcher| {
                sketch::paint(painter, place, &opened_from(now, launcher), Part::Apps);
            }
        });
        if answer.changed() {
            *look = opened_from(now, chosen);
        }
        ui.label(RichText::new("The Win key opens it.").color(colors().muted));
    });
}

/// The apps that the taskbar shows now. Until somebody chooses, these are the
/// first pinned ones.
fn on_the_bar<'a>(chosen: Option<&'a [Entry]>, pins: &'a [Entry]) -> Vec<&'a Entry> {
    match chosen {
        Some(chosen) => chosen.iter().collect(),
        None => pins
            .iter()
            .filter(|pin| pin.kind == Kind::App)
            .take(DEFAULT_BAR_PINS)
            .collect(),
    }
}

/// What can be switched on: the pinned apps and those on the bar, or what a
/// search finds. The order does not change when a switch is turned.
fn offered(bar: &[&Entry], pins: &[Entry], apps: &[Entry], find: &str) -> Vec<Entry> {
    let find = find.trim().to_lowercase();
    let mut found: Vec<Entry> = Vec::new();
    let known: Box<dyn Iterator<Item = &Entry>> = if find.is_empty() {
        Box::new(pins.iter().chain(bar.iter().copied()))
    } else {
        Box::new(
            apps.iter()
                .filter(|app| app.label.to_lowercase().contains(&find)),
        )
    };
    for app in known.filter(|app| app.kind == Kind::App) {
        if !found.iter().any(|other| other.path == app.path) {
            found.push(app.clone());
        }
    }
    found.truncate(12);
    found
}

fn pins(ui: &mut Ui, model: &mut Model, find: &mut String) {
    let look = &mut model.appearance;
    settings_card(ui, "Pinned apps", None, |ui| {
        sketch::switch_row(ui, "Show pinned apps", look, Part::Pins, |look| {
            &mut look.show_pins
        });
    });
    if !model.loaded {
        ui.label(RichText::new("Looking for apps").color(colors().muted));
        return;
    }
    let mut turned = None;
    settings_card(ui, "Which apps", None, |ui| {
        let search = wiz_ui::text_edit(ui, find)
            .hint_text("Find another app")
            .desired_width(f32::INFINITY);
        search.show(ui);
        let view = model.view();
        let bar = on_the_bar(view.taskbar_pins, view.pins);
        let apps = offered(&bar, view.pins, view.apps, find);
        if apps.is_empty() {
            ui.label(RichText::new("No app has that name.").color(colors().muted));
        }
        for app in apps {
            let before = bar.iter().any(|other| other.path == app.path);
            let mut on = before;
            ui.push_id(&app.path, |ui| {
                crate::desktop::switch_row(ui, &app.label, &mut on);
            });
            if on != before {
                turned = Some(app);
            }
        }
    });
    if let Some(app) = turned {
        model.pin_taskbar(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> Entry {
        Entry {
            label: name.to_owned(),
            path: name.into(),
            kind: Kind::App,
        }
    }

    fn names(apps: &[Entry]) -> Vec<&str> {
        apps.iter().map(|app| app.label.as_str()).collect()
    }

    #[test]
    fn until_somebody_chooses_the_first_pins_are_on_the_bar() {
        let pins: Vec<_> = "abcdefgh".chars().map(|c| app(&c.to_string())).collect();
        assert_eq!(on_the_bar(None, &pins).len(), DEFAULT_BAR_PINS);
        let chosen = [app("z")];
        assert_eq!(on_the_bar(Some(&chosen), &pins)[0].label, "z");
    }

    #[test]
    fn the_list_is_the_pins_or_what_a_search_finds() {
        let mut folder = app("Home");
        folder.kind = Kind::Folder;
        let pins = [app("Files"), folder, app("Notes")];
        let apps = [app("Files"), app("Music"), app("Notes")];
        let bar = [&apps[1]];
        assert_eq!(
            names(&offered(&bar, &pins, &apps, " ")),
            ["Files", "Notes", "Music"]
        );
        assert_eq!(names(&offered(&bar, &pins, &apps, "mus")), ["Music"]);
        assert!(offered(&bar, &pins, &apps, "zzz").is_empty());
    }

    #[test]
    fn the_launcher_comes_without_a_start_button() {
        let look = opened_from(Appearance::default(), Launcher::Middle);
        assert!(!look.start_button);
        assert!(opened_from(look, Launcher::Start).start_button);
    }
}
