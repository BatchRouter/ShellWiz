//! Lock, sleep, sign out, restart and shut down, from Start.
use crate::Action;
use eframe::egui::{
    self, Align2, Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, WidgetInfo, WidgetType,
    pos2, vec2,
};
use std::f32::consts::{PI, TAU};
use wiz_ui::{
    fonts,
    icons::{self, Icon},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

const CHOICES: [(Power, &str); 5] = [
    (Power::Lock, "Lock"),
    (Power::Sleep, "Sleep"),
    (Power::SignOut, "Sign out"),
    (Power::Restart, "Restart"),
    (Power::ShutDown, "Shut down"),
];

/// Opens the menu as soon as its button is there.
pub fn open(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(wanted(), true));
}

fn wanted() -> egui::Id {
    egui::Id::new("open-power-menu")
}

/// The Power button. Its menu opens above it.
pub fn button(ui: &Ui, rect: Rect) -> Option<Action> {
    let response = ui.interact(rect, ui.id().with("power"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Power"));
    row(ui, &response, "Power", |painter, center, color| {
        power_mark(painter, center, color);
    });
    let asked = ui.data_mut(|data| data.remove_temp::<bool>(wanted()));
    if asked.is_some() {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&response));
        response.request_focus();
    }
    egui::Popup::menu(&response)
        .align(egui::RectAlign::TOP_END)
        .gap(6.0)
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut chosen = None;
            for (power, label) in CHOICES {
                let (_, response) = ui.allocate_exact_size(vec2(164.0, 32.0), Sense::click());
                response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
                row(ui, &response, label, |painter, center, color| {
                    let area = Rect::from_center_size(center, egui::Vec2::splat(16.0));
                    let known = |icon| icons::paint(painter, area, icon, color, color);
                    match power {
                        Power::Lock => known(Icon::Lock),
                        Power::Sleep => moon(painter, center, color),
                        Power::SignOut => known(Icon::Back),
                        Power::Restart => known(Icon::Refresh),
                        Power::ShutDown => power_mark(painter, center, color),
                    }
                });
                if response.clicked() {
                    chosen = Some(Action::Power(power));
                }
            }
            chosen
        })
        .and_then(|shown| shown.inner)
}

fn row(
    ui: &Ui,
    response: &egui::Response,
    label: &str,
    mark: impl FnOnce(&Painter, Pos2, Color32),
) {
    let palette = wiz_ui::palette(ui.ctx());
    let rect = response.rect;
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 6.0, palette.hover);
    }
    mark(
        ui.painter(),
        pos2(rect.left() + 17.0, rect.center().y),
        palette.accent,
    );
    ui.painter().text(
        rect.left_center() + vec2(33.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        fonts::font(ui.ctx(), 12.0, fonts::LABEL),
        palette.text,
    );
}

fn arc(center: Pos2, radius: f32, from: f32, to: f32) -> impl Iterator<Item = Pos2> {
    const STEPS: usize = 24;
    (0..=STEPS).map(move |step| {
        let angle = from + (to - from) * step as f32 / STEPS as f32;
        center + radius * vec2(angle.cos(), angle.sin())
    })
}

fn power_mark(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    let (top, gap) = (-PI / 2.0, 0.7);
    painter.add(Shape::line(
        arc(center + vec2(0.0, 0.7), 5.6, top + gap, top + TAU - gap).collect(),
        stroke,
    ));
    painter.line_segment([center - vec2(0.0, 7.0), center - vec2(0.0, 0.6)], stroke);
}

fn moon(painter: &Painter, center: Pos2, color: Color32) {
    // Two circles that meet at the tips of the crescent.
    let outer = arc(center, 6.2, -0.1, 1.5 * PI + 0.1);
    let inner = arc(
        center + vec2(3.3, -3.3),
        4.6,
        1.0 * PI + 0.35,
        0.5 * PI - 0.35,
    );
    painter.add(Shape::closed_line(
        outer.chain(inner).collect(),
        Stroke::new(1.5_f32, color),
    ));
}
