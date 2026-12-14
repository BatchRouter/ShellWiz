//! The shared desktop uses Windows Notification Center. Without Explorer
//! keep ShellWiz feedback local to this session, without reading app toasts.
use eframe::egui::{self, RichText, Ui};
use std::collections::VecDeque;
use wiz_ui::fonts;

#[derive(Default)]
pub struct History(VecDeque<(String, String)>);
impl History {
    pub fn push(&mut self, message: &str, time: &str) {
        if self
            .0
            .front()
            .is_some_and(|(m, t)| m == message && t == time)
        {
            return;
        }
        self.0.push_front((message.into(), time.into()));
        self.0.truncate(40);
    }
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
            ui.label(
                RichText::new("ShellWiz  ·  This session")
                    .color(p.accent)
                    .size(12.),
            );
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
                    ui.label("ShellWiz updates will appear here.");
                });
            }
            egui::ScrollArea::vertical()
                .max_height(bounds.height() - 66.)
                .show(ui, |ui| {
                    let mut remove = None;
                    for (i, (message, time)) in self.0.iter().enumerate() {
                        egui::Frame::NONE
                            .fill(p.panel)
                            .corner_radius(8)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_width((bounds.width() - 34.).max(40.));
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("ShellWiz   {time}"))
                                            .size(12.)
                                            .color(p.accent),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button("×").on_hover_text("Dismiss").clicked() {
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
    ui.painter().rect(
        ui.max_rect(),
        12,
        p.panel,
        egui::Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Inside,
    );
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
        assert_eq!(h.0[0].0, "49");
        assert_eq!(h.0[39].0, "10");
    }
}
