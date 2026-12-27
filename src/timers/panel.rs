//! Timer, alarm and stopwatch below the month.
use super::state::{self, Alarm, State};
use crate::civil::clock_text;
use eframe::egui::{self, Key, RichText, Ui};
use wiz_ui::{Button, Icon, Product, Role};

const READY: [u32; 3] = [5, 10, 25];
const NAMES: [&str; 7] = crate::tray::WEEKDAYS;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Timer,
    Alarm,
    Stopwatch,
}

#[derive(Default)]
pub struct Panel {
    tab: Option<Tab>,
    minutes: String,
    time: String,
    name: String,
    days: u8,
    wrong: Option<&'static str>,
}

/// `Weekdays`, `Every day` or the names.
fn days_text(days: u8) -> String {
    match days {
        0 => "Once".into(),
        127 => "Every day".into(),
        31 => "Weekdays".into(),
        days => {
            let chosen = (0..7).filter(|day| days & (1 << day) != 0);
            chosen.map(|day| NAMES[day]).collect::<Vec<_>>().join(" ")
        }
    }
}

fn muted(ui: &mut Ui, text: impl Into<String>) {
    let color = wiz_ui::theme::current(Product::ShellWiz).muted;
    ui.label(RichText::new(text.into()).size(12.0).color(color));
}

/// Enter in a field does what its button does.
fn entered(ui: &Ui, field: &egui::Response) -> bool {
    field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}

fn field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> egui::Response {
    let edit = wiz_ui::text_edit(ui, text)
        .hint_text(hint)
        .desired_width(width);
    ui.add(edit)
}

impl Panel {
    pub fn show(&mut self, ui: &mut Ui, twelve: bool) {
        let kept = super::snapshot();
        ui.horizontal(|ui| {
            for (tab, icon, label) in [
                (Tab::Timer, Icon::Recent, "Timer"),
                (Tab::Alarm, Icon::Alarm, "Alarm"),
                (Tab::Stopwatch, Icon::Stopwatch, "Stopwatch"),
            ] {
                let role = if self.tab == Some(tab) {
                    Role::Primary
                } else {
                    Role::Secondary
                };
                // With larger text the three do not fit with their icons.
                let icon = (crate::sizes::text(ui.ctx()) <= 1.).then_some(icon);
                let button = Button::new(role, icon, label);
                if ui.add(button).clicked() {
                    self.tab = (self.tab != Some(tab)).then_some(tab);
                    self.wrong = None;
                }
            }
        });
        if let Some(problem) = super::problem() {
            crate::center::warning(ui, problem);
        }
        match self.tab {
            Some(Tab::Timer) => self.timers(ui, &kept),
            Some(Tab::Alarm) => self.alarms(ui, &kept, twelve),
            Some(Tab::Stopwatch) => stopwatch(ui, &kept),
            None => {}
        }
    }

    fn timers(&mut self, ui: &mut Ui, kept: &State) {
        ui.horizontal(|ui| {
            // Five things on one line of a narrow panel.
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 6.0;
            for minutes in READY {
                if ui.button(format!("{minutes} min")).clicked() {
                    super::start_timer(minutes);
                }
            }
            let typed = field(ui, &mut self.minutes, "min", 54.0);
            if ui.button("Start").clicked() || entered(ui, &typed) {
                if let Some(minutes) = state::read_minutes(&self.minutes) {
                    super::start_timer(minutes);
                    self.minutes.clear();
                    self.wrong = None;
                } else {
                    self.wrong = Some("Type the minutes, from 1 to 1440.");
                }
            }
        });
        if let Some(wrong) = self.wrong {
            crate::center::warning(ui, wrong);
        }
        for timer in &kept.timers {
            let left = state::left(timer.ends - super::now());
            let name = if timer.name.is_empty() {
                format!("{} min", timer.minutes)
            } else {
                timer.name.clone()
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(left).size(17.0).strong());
                muted(ui, name);
                remove(ui, timer.id);
            });
        }
        if !kept.timers.is_empty() {
            let part = super::now_ms().rem_euclid(1000) as u64;
            let wait = std::time::Duration::from_millis(1000 - part);
            ui.ctx().request_repaint_after(wait);
        }
    }

    fn alarms(&mut self, ui: &mut Ui, kept: &State, twelve: bool) {
        muted(ui, "An alarm rings only while the computer is awake.");
        for alarm in &kept.alarms {
            alarm_row(ui, alarm, twelve);
        }
        let mut add = false;
        ui.horizontal(|ui| {
            let time = field(ui, &mut self.time, "07:00", 62.0);
            let name = field(ui, &mut self.name, "Name", 140.0);
            add = ui.button("Add").clicked() || entered(ui, &time) || entered(ui, &name);
        });
        muted(ui, "Repeats on");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding.x = 5.0;
            // In the order of the calendar above.
            let first = usize::from(crate::tray::week::rules(ui.ctx()).first_day);
            for day in (first..first + 7).map(|day| day % 7) {
                let name = NAMES[day];
                let mut on = self.days & (1 << day) != 0;
                if ui.toggle_value(&mut on, name).changed() {
                    self.days ^= 1 << day;
                }
            }
        });
        if add {
            if let Some(at) = state::read_time(&self.time) {
                let (name, days) = (std::mem::take(&mut self.name), self.days);
                super::change(move |state, now, offset| {
                    state.add_alarm(&name, at, days, now, offset);
                });
                self.time.clear();
                self.days = 0;
                self.wrong = None;
            } else {
                self.wrong = Some("Type the time like 07:30.");
            }
        }
        if let Some(wrong) = self.wrong {
            crate::center::warning(ui, wrong);
        }
    }
}

fn remove(ui: &mut Ui, id: u64) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.add(Button::icon(Icon::Close, "Remove")).clicked() {
            super::change(move |state, _, _| state.remove(id));
        }
    });
}

fn alarm_row(ui: &mut Ui, alarm: &Alarm, twelve: bool) {
    // Every row has a switch of the same name.
    ui.push_id(alarm.id, |ui| alarm_line(ui, alarm, twelve));
}

fn alarm_line(ui: &mut Ui, alarm: &Alarm, twelve: bool) {
    let id = alarm.id;
    ui.horizontal(|ui| {
        let mut on = alarm.on;
        let size = egui::vec2(36.0, wiz_ui::CONTROL_HEIGHT);
        let (place, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        wiz_ui::switch_at(ui, place, &mut on, "On");
        if on != alarm.on {
            super::change(move |state, now, offset| state.turn(id, on, now, offset));
        }
        let at = clock_text(i64::from(alarm.at) * 60, twelve);
        let mut time = RichText::new(at).size(17.0).strong();
        if !alarm.on {
            time = time.weak();
        }
        ui.label(time);
        let mut about = days_text(alarm.days);
        if !alarm.name.is_empty() {
            about = format!("{} · {about}", alarm.name);
        }
        if alarm.missed.is_some() {
            about.push_str(" · missed");
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(Button::icon(Icon::Close, "Remove")).clicked() {
                super::change(move |state, _, _| state.remove(id));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(about).size(12.0)).truncate());
            });
        });
    });
}

fn stopwatch(ui: &mut Ui, kept: &State) {
    let watch = &kept.stopwatch;
    let runs = watch.since.is_some();
    let counted = watch.counted(super::now_ms());
    ui.label(RichText::new(state::counted(counted)).size(27.0));
    ui.horizontal(|ui| {
        let (icon, label) = if runs {
            (Icon::Pause, "Pause")
        } else {
            (Icon::Play, "Start")
        };
        if ui.add(Button::primary(icon, label)).clicked() {
            let now = super::now_ms();
            super::change(move |state, _, _| state.stopwatch.start_or_pause(now));
        }
        if ui.add_enabled(runs, egui::Button::new("Lap")).clicked() {
            let now = super::now_ms();
            super::change(move |state, _, _| state.stopwatch.lap(now));
        }
        if ui
            .add_enabled(counted > 0, egui::Button::new("Reset"))
            .clicked()
        {
            super::change(|state, _, _| state.stopwatch = Default::default());
        }
    });
    for (at, lap) in watch.laps.iter().enumerate().rev().take(state::MOST_LAPS) {
        muted(ui, format!("Lap {}   {}", at + 1, state::counted(*lap)));
    }
    if runs {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_named_shortly() {
        assert_eq!(days_text(0), "Once");
        assert_eq!(days_text(31), "Weekdays");
        assert_eq!(days_text(127), "Every day");
        assert_eq!(days_text(0b1000001), "Mon Sun");
    }
}
