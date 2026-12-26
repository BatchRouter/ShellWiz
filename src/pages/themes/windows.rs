//! The corners of windows and the line around them.
use crate::{desktop::colors, model::Model, sketch};
use eframe::egui::Ui;
use wiz_ui::{Corners, Frame, Line, Look, pictures, settings::settings_card, theme};

pub(super) const CORNERS: &str = "Window corners";
pub(super) const LINE: &str = "Line around windows";

pub(super) fn show(ui: &mut Ui, m: &mut Model) {
    let now = theme::look(ui.ctx());
    let mut frame = now.frame;
    settings_card(ui, CORNERS, None, |ui| {
        let choices = [
            (Corners::Square, "Square"),
            (Corners::Small, "A little round"),
            (Corners::Round, "Round"),
        ];
        let line = frame.line;
        let answer = pictures(ui, CORNERS, &mut frame.corners, &choices, {
            |painter, place, &corners| {
                sketch::window(painter, place, Frame { corners, line }, colors());
            }
        });
        crate::mark::show(ui, "", CORNERS, answer.rect);
    });
    settings_card(ui, LINE, None, |ui| {
        let choices = [(Line::Thin, "Thin"), (Line::Thick, "Thick")];
        let corners = frame.corners;
        let answer = pictures(ui, LINE, &mut frame.line, &choices, {
            |painter, place, &line| {
                sketch::window(painter, place, Frame { corners, line }, colors());
            }
        });
        crate::mark::show(ui, "", LINE, answer.rect);
    });
    if frame != now.frame {
        m.choose_look(ui.ctx(), Look { frame, ..now });
    }
}
