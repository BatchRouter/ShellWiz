//! On Windows the shared desktop uses Notification Center. Without Explorer
//! keep ShellWiz feedback local to this session, without reading app toasts.
//! On Linux this panel also holds app notifications.
#[cfg(target_os = "linux")]
#[path = "linux/banners.rs"]
mod cards;
#[cfg(target_os = "linux")]
#[path = "linux/notify.rs"]
mod server;
#[cfg(target_os = "linux")]
pub use {
    cards::banners,
    server::{
        Arrived, Quiet, change_quiet, filled, order, plain, post, problem, quiet_choices, serving,
        since, start, take_more_asked, tall_stack, there,
    },
};

use eframe::egui::Ui;
#[cfg(windows)]
use eframe::egui::{self, RichText};
use std::collections::VecDeque;
#[cfg(windows)]
use wiz_ui::fonts;

struct Line {
    message: String,
    time: String,
    #[cfg(target_os = "linux")]
    order: u64,
}

#[derive(Default)]
pub struct History(VecDeque<Line>);
impl History {
    pub fn push(&mut self, message: &str, time: &str) {
        if self
            .0
            .front()
            .is_some_and(|line| line.message == message && line.time == time)
        {
            return;
        }
        self.0.push_front(Line {
            message: message.into(),
            time: time.into(),
            #[cfg(target_os = "linux")]
            order: server::order(),
        });
        self.0.truncate(40);
    }
    /// More than fits into the small panel.
    pub fn many(&self) -> bool {
        #[cfg(target_os = "linux")]
        let apps = server::inbox().notes.len();
        #[cfg(not(target_os = "linux"))]
        let apps = 0;
        self.0.len() + apps > 1
    }
    #[cfg(target_os = "linux")]
    pub fn show(&mut self, ui: &mut Ui) {
        cards::panel(ui, &mut self.0);
    }
    #[cfg(windows)]
    pub fn show(&mut self, ui: &mut Ui) {
        let p = wiz_ui::palette(ui.ctx());
        gui_background(ui);
        let bounds = ui.max_rect().shrink(17.);
        ui.scope_builder(egui::UiBuilder::new().max_rect(bounds), |ui| {
            ui.set_width(bounds.width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Notifications")
                        .color(p.text)
                        .font(fonts::font(ui.ctx(), 19., fonts::HEADING)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!self.0.is_empty(), egui::Button::new("Clear all"))
                        .clicked()
                    {
                        self.0.clear();
                    }
                });
            });
            ui.add_space(6.);
            ui.label(RichText::new("This session").color(p.accent).size(12.));
            ui.add_space(11.);
            if self.0.is_empty() {
                ui.add_space(88.);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("You're all caught up")
                            .size(17.)
                            .strong()
                            .color(p.text),
                    );
                    ui.add_space(6.);
                    ui.label("New messages will appear here.");
                });
            }
            egui::ScrollArea::vertical()
                .max_height(bounds.height() - 66.)
                .show(ui, |ui| {
                    let mut remove = None;
                    for (i, Line { message, time }) in self.0.iter().enumerate() {
                        egui::Frame::NONE
                            .fill(p.panel)
                            .corner_radius(8)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_width((bounds.width() - 34.).max(40.));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(time.as_str()).size(12.).color(p.accent),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let cross = ui.button("×");
                                            let cross = crate::access::button(cross, "Dismiss");
                                            if cross.on_hover_text("Dismiss").clicked() {
                                                remove = Some(i);
                                            }
                                        },
                                    );
                                });
                                ui.label(RichText::new(message).color(p.text));
                            });
                        ui.add_space(6.);
                    }
                    if let Some(i) = remove {
                        self.0.remove(i);
                    }
                });
        });
    }
}
fn gui_background(ui: &Ui) {
    let p = wiz_ui::palette(ui.ctx());
    crate::depth::panel(ui.painter(), ui.max_rect(), 12, p.panel, p.line);
}
#[cfg(test)]
mod tests {
    #[test]
    fn history_is_bounded_and_newest_first() {
        let mut h = super::History::default();
        for n in 0..50 {
            h.push(&n.to_string(), "11:15");
        }
        h.push("49", "11:15");
        assert_eq!(h.0.len(), 40);
        assert_eq!(h.0[0].message, "49");
        assert_eq!(h.0[39].message, "10");
    }
}
