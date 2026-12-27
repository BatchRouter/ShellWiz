//! Pieces shared by the pages of the control panel.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod question;
use eframe::egui::{self, Align, Label, Layout, Response, RichText, Sense, Ui, vec2};
#[cfg_attr(not(target_os = "linux"), allow(unused_imports))]
pub use question::question;
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};
use wiz_ui::{Button, CONTROL_HEIGHT, Icon, Notice, fonts, motion, palette};

/// Work that must not hold up the window, such as a question to a system
/// service or a change that waits for a password.
pub struct Job<T>(Option<Receiver<T>>);

impl<T> Default for Job<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Send + 'static> Job<T> {
    /// Forgets older work, because its answer would be out of date.
    pub fn start(&mut self, ui: &Ui, work: impl FnOnce() -> T + Send + 'static) {
        let (sender, result) = mpsc::channel();
        let ctx = ui.ctx().clone();
        let viewport = ctx.viewport_id();
        thread::spawn(move || {
            let _ = sender.send(work());
            ctx.request_repaint_of(viewport);
        });
        self.0 = Some(result);
    }

    pub fn busy(&self) -> bool {
        self.0.is_some()
    }

    pub fn finished(&mut self) -> Option<T> {
        let result = self.0.as_ref()?.try_recv();
        if !matches!(result, Err(TryRecvError::Empty)) {
            self.0 = None;
        }
        result.ok()
    }
}

/// A name with a smaller detail below it, and controls at the end of the line.
/// The last control added is the leftmost one.
pub fn row<R>(ui: &mut Ui, name: &str, detail: &str, controls: impl FnOnce(&mut Ui) -> R) -> R {
    let muted = palette(ui.ctx()).muted;
    let room = crate::sizes::room(ui.ctx());
    let height = (CONTROL_HEIGHT + if detail.is_empty() { 0. } else { 10. }) * room;
    let line = ui.text_style_height(&eframe::egui::TextStyle::Body);
    let drawn = ui.allocate_ui_with_layout(
        vec2(ui.available_width(), height),
        Layout::right_to_left(Align::Center),
        |ui| {
            let result = controls(ui);
            let title = Label::new(fonts::weight(ui.ctx(), name, 600.)).truncate();
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                if detail.is_empty() {
                    ui.add_space(((height - line) / 2.).max(0.));
                    ui.add(title);
                } else {
                    ui.add_space(2.);
                    ui.add(title);
                    ui.add(Label::new(RichText::new(detail).small().color(muted)).truncate());
                }
            });
            result
        },
    );
    crate::mark::show(ui, "", name, drawn.response.rect);
    drawn.inner
}

/// A switch for the end of a `row`, which already says what it is for.
pub fn switch(ui: &mut Ui, value: &mut bool, label: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(56., CONTROL_HEIGHT), Sense::hover());
    // It is drawn 4 points inside, and other controls end at the edge.
    wiz_ui::switch_at(ui, rect.translate(vec2(4., 0.)), value, label);
}

pub fn muted(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(palette(ui.ctx()).muted));
}

pub fn warning(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(ui.visuals().warn_fg_color));
}

// The next three are about a whole page or card of Settings. A line about one
// field or row is `warning` or `muted`.

/// Something that was asked for did not work.
pub fn failed(ui: &mut Ui, text: &str) {
    Notice::error(text).show(ui);
}

/// Something to know before going on, also when this computer lacks a thing.
pub fn caution(ui: &mut Ui, text: &str) {
    Notice::warning(text).show(ui);
}

/// Why there is nothing to set here.
pub fn info(ui: &mut Ui, text: &str) {
    Notice::info(text).show(ui);
}

/// Rarely needed things behind a button. The rest of the page moves along when
/// they come and go. Returns whether the button was pressed.
pub fn more(ui: &mut Ui, open: bool, contents: impl FnOnce(&mut Ui)) -> bool {
    let button = more_button(ui, open);
    motion::height(ui, button.id, open, contents);
    button.clicked()
}

/// Only the button of `more`, for things that have to be read first.
pub fn more_button(ui: &mut Ui, open: bool) -> Response {
    let (icon, label) = if open {
        (Icon::ChevronDown, "Fewer options")
    } else {
        (Icon::ChevronRight, "More options")
    };
    ui.add(Button::quiet(icon, label))
}

/// How long something is past, in words.
pub fn ago(seconds: u64) -> String {
    let (value, unit) = match seconds {
        0..60 => return "just now".into(),
        60..3600 => (seconds / 60, "minute"),
        3600..86_400 => (seconds / 3600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    let s = if value == 1 { "" } else { "s" };
    format!("{value} {unit}{s} ago")
}

/// Shown while something takes a moment.
pub fn waiting(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(14.));
        muted(ui, text);
    });
}
