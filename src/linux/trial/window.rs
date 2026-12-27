//! The two windows of a trial: what to do while it runs, and what happened
//! when it is over. Each is a process of its own.
use crate::shots::window::{self, close, pressed};
use eframe::egui::{self, Context, Key, Modifiers, RichText};
use std::{cell::Cell, process::Command, rc::Rc};
use wiz_ui::{Button, Icon};

/// Opened from the sign in the taskbar.
pub const ASK: &str = "--try-ask";
pub const OVER: &str = "--try-over";
/// The exit code for another round.
const AGAIN: i32 = 10;
const TITLE: &str = "Trying it out";

struct Words {
    text: String,
    hint: &'static str,
    first: (Icon, &'static str),
    second: (Icon, &'static str),
}

struct Window {
    words: Words,
    /// 1 or 2 for the button that was pressed.
    chosen: Rc<Cell<u8>>,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let colors = wiz_ui::palette(&ctx);
        ui.painter().rect_filled(ui.max_rect(), 0., colors.bg);
        if pressed(&ctx, Modifiers::NONE, Key::Escape) {
            close(&ctx);
        }
        egui::Frame::NONE.inner_margin(16).show(ui, |ui| {
            ui.label(&self.words.text);
            ui.add_space(4.);
            ui.label(RichText::new(self.words.hint).color(colors.muted));
            ui.add_space(12.);
            ui.horizontal(|ui| {
                let (icon, name) = self.words.first;
                if ui.add(Button::primary(icon, name)).clicked() {
                    self.choose(&ctx, 1);
                }
                let (icon, name) = self.words.second;
                if ui.add(Button::secondary(icon, name)).clicked() {
                    self.choose(&ctx, 2);
                }
            });
        });
    }
}

impl Window {
    fn choose(&self, ctx: &Context, button: u8) {
        self.chosen.set(button);
        close(ctx);
    }
}

fn show(words: Words) -> Result<u8, String> {
    let chosen = Rc::new(Cell::new(0));
    let viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([480., 146. + window::HEADER])
        .with_resizable(false)
        .with_always_on_top();
    let said = Rc::clone(&chosen);
    window::open(TITLE, viewport, false, |_| {
        Box::new(Window {
            words,
            chosen: said,
        })
    })?;
    Ok(chosen.get())
}

/// `14 minutes`, and at the end `40 seconds`.
fn time(left: std::time::Duration) -> String {
    match left.as_secs() {
        1 => "1 second".into(),
        seconds @ ..60 => format!("{seconds} seconds"),
        60..120 => "1 minute".into(),
        seconds => format!("{} minutes", seconds / 60),
    }
}

pub fn ask() -> Result<(), String> {
    let left = super::left().ok_or("Nothing is being tried out.")?;
    let chosen = show(Words {
        text: format!("The trial ends in {}.", time(left)),
        hint: "Then your old taskbar comes back, and the settings you made here are removed.",
        first: (Icon::Stopwatch, "15 more minutes"),
        second: (Icon::Close, "End now"),
    })?;
    match chosen {
        1 => super::longer(),
        2 => super::end_now(),
        _ => Ok(()),
    }
    .map_err(|error| format!("The trial could not be changed: {error}"))
}

pub fn over() -> Result<(), String> {
    let chosen = show(Words {
        text: "The trial is over, and your old taskbar is back.".into(),
        hint: "Nothing was installed. What you changed in the system itself, such as the volume, stays as it is now.",
        first: (Icon::Check, "Close"),
        second: (Icon::Refresh, "Try it again"),
    })?;
    if chosen == 2 {
        std::process::exit(AGAIN);
    }
    Ok(())
}

/// Shows the last window and says whether there is another round.
pub fn again() -> Result<bool, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let status = Command::new(program).arg(OVER).status();
    Ok(status.map_err(|error| error.to_string())?.code() == Some(AGAIN))
}

#[cfg(test)]
mod tests {
    use super::time;
    use std::time::Duration;

    #[test]
    fn the_time_is_said_in_words() {
        for (seconds, text) in [
            (0, "0 seconds"),
            (1, "1 second"),
            (59, "59 seconds"),
            (119, "1 minute"),
            (899, "14 minutes"),
        ] {
            assert_eq!(time(Duration::from_secs(seconds)), text);
        }
    }
}
