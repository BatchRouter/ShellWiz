//! Start button, search and pinned apps.
use super::Shown;
use crate::{
    art,
    desktop::{choice_frame, colors, switch_row},
    model::{Appearance, BarSize, BatteryText, Grouping, Launcher, SearchStyle, StartMark},
    sketch::{self, Part},
    surfaces::wheel::MiddleClick,
};
use eframe::egui::{self, Align2, Rect, RichText, Sense, Ui, Vec2, pos2, vec2};
use wiz_ui::{
    fonts::{LABEL, font},
    pictures,
    settings::settings_card,
};

pub(super) mod rules;
mod start;

pub const PAGE: super::Page = super::Page {
    id: "taskbar",
    title: "Taskbar",
    words: "peek preview window displays monitors screens every bar start button launcher spotlight alignment left center tiles spark icon wiz pinned apps search box hidden position edge top bottom side vertical column floating dock full width shape middle click scroll wheel windows close height battery percent time left compact normal large size hide automatically cover maximized group combine names super number badge count progress unread meters cpu processor memory graphics gpu network",
    rows: &[
        "Open apps from",
        "Start button",
        "Alignment",
        "Bar height",
        #[cfg(not(windows))]
        "Position",
        #[cfg(not(windows))]
        "Shape",
        #[cfg(not(windows))]
        "Hide the taskbar",
        "Group windows",
        "Taskbar search",
        "Show pinned apps",
        "Start size",
        #[cfg(target_os = "linux")]
        "Show recent apps and files",
        #[cfg(not(target_os = "linux"))]
        "Left-out folders",
        #[cfg(not(target_os = "linux"))]
        "Kept at the top",
        #[cfg(target_os = "linux")]
        "Processor meter",
        #[cfg(target_os = "linux")]
        "Memory meter",
        #[cfg(target_os = "linux")]
        "Network meter",
        "Battery text",
        #[cfg(target_os = "linux")]
        "Sign for removable drives",
        #[cfg(target_os = "linux")]
        "Sign for microphone, camera and screen",
        "Middle click",
        "Scroll on an app",
        "Counts and progress on app icons",
        #[cfg(target_os = "linux")]
        "Peek at windows",
        #[cfg(target_os = "linux")]
        "Show windows on",
    ],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let m = &mut *shown.model;
    let look = &mut m.appearance;
    settings_card(ui, "Open apps from", None, |ui| {
        let now = *look;
        let shown = |launcher| Appearance {
            launcher,
            start_button: launcher == Launcher::Start,
            ..now
        };
        let choices = [
            (Launcher::Start, "Start at the taskbar"),
            (Launcher::Middle, "Launcher in the middle"),
        ];
        let answer = pictures(ui, "Open apps from", &mut look.launcher, &choices, {
            |painter, place, &launcher| sketch::paint(painter, place, &shown(launcher), Part::Apps)
        });
        if answer.changed() {
            // The launcher is opened with a key, so it needs no button.
            look.start_button = look.launcher == Launcher::Start;
        }
        crate::mark::show(ui, "", "Open apps from", answer.rect);
        let hint = RichText::new(opened_with(&m.hotkey));
        ui.label(hint.color(colors().muted));
    });
    let look = &mut m.appearance;
    settings_card(ui, "Start button", None, |ui| {
        let top = ui.next_widget_position();
        sketch::switch_row(ui, "Show the Start button", look, Part::Start, |look| {
            &mut look.start_button
        });
        ui.add_enabled_ui(look.start_button, |ui| start_marks(ui, look));
        let place = Rect::from_min_max(top, pos2(ui.max_rect().right(), ui.min_rect().bottom()));
        crate::mark::show(ui, "", "Start button", place);
    });
    settings_card(ui, "Alignment", None, |ui| {
        let now = *look;
        let sides = [(false, "Center"), (true, "Left")];
        let answer = pictures(ui, "Alignment", &mut look.left, &sides, {
            |painter, place, &left| {
                sketch::paint(painter, place, &Appearance { left, ..now }, Part::Row);
            }
        });
        crate::mark::show(ui, "", "Alignment", answer.rect);
    });
    bar_size(ui, look);
    #[cfg(not(windows))]
    position(ui, look);
    #[cfg(not(windows))]
    shape(ui, look);
    #[cfg(not(windows))]
    hide_bar(ui, look);
    grouping(ui, look);
    #[cfg(target_os = "linux")]
    displays(ui, look);
    settings_card(ui, "Taskbar search", None, |ui| {
        let now = *look;
        let styles = [
            (SearchStyle::Box, "Box"),
            (SearchStyle::Icon, "Icon"),
            (SearchStyle::Hidden, "Hidden"),
        ];
        let answer = pictures(ui, "Taskbar search", &mut look.search, &styles, {
            |painter, place, &search| {
                sketch::paint(painter, place, &Appearance { search, ..now }, Part::Search);
            }
        });
        crate::mark::show(ui, "", "Taskbar search", answer.rect);
    });
    start::size(ui, look);
    #[cfg(target_os = "linux")]
    start::recent(ui, look);
    // Linux has these with the other choices about search, under Privacy.
    #[cfg(not(target_os = "linux"))]
    rules::cards(ui);
    settings_card(ui, "Pinned apps", None, |ui| {
        sketch::switch_row(ui, "Show pinned apps", look, Part::Pins, |look| {
            &mut look.show_pins
        });
    });
    #[cfg(target_os = "linux")]
    meters(ui, look);
    battery_text(ui, look);
    #[cfg(target_os = "linux")]
    settings_card(ui, "Signs by the tray", None, |ui| {
        switch_row(ui, "Sign for removable drives", &mut look.drive_sign);
        let label = "Sign for microphone, camera and screen";
        switch_row(ui, label, &mut look.use_sign);
    });
    settings_card(ui, "Apps on the taskbar", None, |ui| {
        let choices = ui.horizontal_wrapped(|ui| {
            ui.label("Middle click");
            for (choice, name) in [
                (MiddleClick::Open, "Open a new window"),
                (MiddleClick::Close, "Close the window"),
                (MiddleClick::Nothing, "Nothing"),
            ] {
                wiz_ui::radio_value(ui, &mut m.appearance.middle_click, choice, name);
            }
        });
        crate::mark::show(ui, "", "Middle click", choices.response.rect);
        let heading = ui.label("Scroll on an app").rect;
        crate::mark::show(ui, "", "Scroll on an app", heading);
        switch_row(ui, "Changes its windows", &mut m.appearance.scroll_windows);
        let counts = &mut m.appearance.icon_counts;
        switch_row(ui, "Counts and progress on app icons", counts);
        #[cfg(target_os = "linux")]
        peek(ui, &mut m.appearance);
    });
}

#[cfg(target_os = "linux")]
fn meters(ui: &mut Ui, look: &mut Appearance) {
    let hint = "The last 30 seconds. A click opens the task manager.";
    settings_card(ui, "Meters on the taskbar", Some(hint), |ui| {
        switch_row(ui, "Processor meter", &mut look.meter_processor);
        switch_row(ui, "Memory meter", &mut look.meter_memory);
        if crate::surfaces::meters::has_graphics() == Some(true) {
            switch_row(ui, "Graphics meter", &mut look.meter_graphics);
        }
        switch_row(ui, "Network meter", &mut look.meter_network);
    });
}

fn battery_text(ui: &mut Ui, look: &mut Appearance) {
    let hint = "Beside the battery picture, on a computer with a battery.";
    settings_card(ui, "Battery text", Some(hint), |ui| {
        let choices = ui.horizontal_wrapped(|ui| {
            for (choice, name) in [
                (BatteryText::None, "No text"),
                (BatteryText::Percent, "Percent"),
                (BatteryText::TimeLeft, "Time left"),
            ] {
                wiz_ui::radio_value(ui, &mut look.battery_text, choice, name);
            }
        });
        crate::mark::show(ui, "", "Battery text", choices.response.rect);
    });
}

fn bar_size(ui: &mut Ui, look: &mut Appearance) {
    settings_card(ui, "Bar height", None, |ui| {
        let now = *look;
        let sizes = [
            (BarSize::Compact, "Compact"),
            (BarSize::Normal, "Normal"),
            (BarSize::Large, "Large"),
        ];
        let answer = pictures(ui, "Bar height", &mut look.bar_size, &sizes, {
            |painter, place, &bar_size| {
                let shown = Appearance { bar_size, ..now };
                sketch::paint(painter, place, &shown, Part::Height);
            }
        });
        crate::mark::show(ui, "", "Bar height", answer.rect);
    });
}

#[cfg(not(windows))]
fn position(ui: &mut Ui, look: &mut Appearance) {
    use crate::model::BarPosition;
    settings_card(ui, "Position", None, |ui| {
        let now = *look;
        let edges = [
            (BarPosition::Bottom, "Bottom"),
            (BarPosition::Top, "Top"),
            (BarPosition::Left, "Left"),
            (BarPosition::Right, "Right"),
        ];
        let answer = pictures(ui, "Position", &mut look.bar_position, &edges, {
            |painter, place, &bar_position| {
                let shown = Appearance {
                    bar_position,
                    ..now
                };
                sketch::paint(painter, place, &shown, Part::Dock);
            }
        });
        crate::mark::show(ui, "", "Position", answer.rect);
    });
}

#[cfg(not(windows))]
fn shape(ui: &mut Ui, look: &mut Appearance) {
    use crate::model::BarShape;
    settings_card(ui, "Shape", None, |ui| {
        let now = *look;
        let shapes = [
            (BarShape::Full, "Full width"),
            (BarShape::Floating, "Floating"),
        ];
        let answer = pictures(ui, "Shape", &mut look.bar_shape, &shapes, {
            |painter, place, &bar_shape| {
                let shown = Appearance { bar_shape, ..now };
                sketch::paint(painter, place, &shown, Part::Dock);
            }
        });
        crate::mark::show(ui, "", "Shape", answer.rect);
    });
}

#[cfg(not(windows))]
fn hide_bar(ui: &mut Ui, look: &mut Appearance) {
    use crate::model::HideBar;
    settings_card(ui, "Hide the taskbar", None, |ui| {
        let now = *look;
        let ways = [
            (HideBar::Never, "Never"),
            (HideBar::Always, "Always"),
            (HideBar::Covered, "When a window covers it"),
        ];
        let answer = pictures(ui, "Hide the taskbar", &mut look.hide_bar, &ways, {
            |painter, place, &hide_bar| {
                let shown = Appearance { hide_bar, ..now };
                sketch::paint(painter, place, &shown, Part::Hide);
            }
        });
        crate::mark::show(ui, "", "Hide the taskbar", answer.rect);
        let hint = "A hidden bar comes back when the pointer rests at the screen edge.";
        ui.label(RichText::new(hint).color(colors().muted));
    });
}

fn grouping(ui: &mut Ui, look: &mut Appearance) {
    settings_card(ui, "Group windows", None, |ui| {
        let now = *look;
        let ways = [
            (Grouping::Always, "Always"),
            (Grouping::WhenFull, "When the bar is full"),
            (Grouping::Never, "Never"),
        ];
        let answer = pictures(ui, "Group windows", &mut look.group_windows, &ways, {
            |painter, place, &group_windows| {
                let shown = Appearance {
                    group_windows,
                    ..now
                };
                sketch::paint(painter, place, &shown, Part::Names);
            }
        });
        crate::mark::show(ui, "", "Group windows", answer.rect);
    });
}

#[cfg(target_os = "linux")]
fn displays(ui: &mut Ui, look: &mut Appearance) {
    let hint = "With a taskbar on each display.";
    settings_card(ui, "Show windows on", Some(hint), |ui| {
        let now = *look;
        let ways = [
            (false, "Every bar"),
            (true, "Only the bar of their display"),
        ];
        let answer = pictures(ui, "Show windows on", &mut look.bar_own_windows, &ways, {
            |painter, place, &bar_own_windows| {
                let shown = Appearance {
                    bar_own_windows,
                    ..now
                };
                sketch::paint(painter, place, &shown, Part::Displays);
            }
        });
        crate::mark::show(ui, "", "Show windows on", answer.rect);
    });
}

#[cfg(target_os = "linux")]
fn peek(ui: &mut Ui, look: &mut Appearance) {
    // Only our own window manager can fade the windows of other apps.
    let can = crate::wm::ours::get().is_some();
    let top = ui.next_widget_position();
    ui.add_enabled_ui(can, |ui| {
        sketch::switch_row(ui, "Peek at windows", look, Part::Peek, |look| {
            &mut look.peek
        });
    });
    let hint = if can {
        "Rest the pointer on a preview to see only that window."
    } else {
        "Peeking is not available on this desktop."
    };
    ui.label(RichText::new(hint).color(colors().muted));
    let place = Rect::from_min_max(top, pos2(ui.max_rect().right(), ui.min_rect().bottom()));
    crate::mark::show(ui, "", "Peek at windows", place);
}

fn opened_with(hotkey: &str) -> String {
    if hotkey.is_empty() {
        "The Win key opens it.".to_owned()
    } else {
        format!("The Win key opens it, and so does {hotkey}.")
    }
}

/// The pictures that the Start button can have.
fn start_marks(ui: &mut Ui, look: &mut Appearance) {
    ui.horizontal_wrapped(|ui| {
        for (mark, label) in [
            (StartMark::Tiles, "Tiles"),
            (StartMark::Spark, "Spark"),
            (StartMark::Wiz, "Wiz"),
        ] {
            let selected = look.start_mark == mark;
            let (area, res) = ui.allocate_exact_size(vec2(90., 32.), Sense::click());
            res.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, label)
            });
            choice_frame(ui, area, &res, selected);
            art::start_mark(
                ui.painter(),
                Rect::from_center_size(area.left_center() + vec2(18., 0.), Vec2::splat(18.)),
                mark,
            );
            ui.painter().text(
                area.left_center() + vec2(34., 0.),
                Align2::LEFT_CENTER,
                label,
                font(ui.ctx(), 13., LABEL),
                colors().text,
            );
            if res.clicked() {
                look.start_mark = mark;
            }
        }
    });
}
