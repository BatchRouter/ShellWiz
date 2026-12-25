//! Colors and movement.
use super::Shown;
use crate::{
    desktop::{choice_frame, colors, switch_row},
    model::Model,
};
use eframe::egui::{self, Align2, Rect, Sense, Stroke, Ui, pos2, vec2};
use wiz_ui::{
    Product,
    fonts::{LABEL, font},
    settings::settings_card,
};

pub const PAGE: super::Page = super::Page {
    id: "themes",
    title: "Themes",
    words: "colors colours palette appearance accent animations movement motion effects smooth apps default blue sky mint teal moss amber coral rose gold",
    rows: if cfg!(target_os = "linux") {
        &["Smooth animations", "Use these colors in other apps"]
    } else {
        &["Smooth animations"]
    },
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    themes(ui, shown.model);
    #[cfg(target_os = "linux")]
    {
        shown.state::<super::look::Look>().show(ui);
        shown.options(ui);
    }
}

const THEMES: [(Product, &str); 8] = [
    (Product::CoreWiz, "Sky"),
    (Product::ZipWiz, "Teal"),
    (Product::SpaceWiz, "Mint"),
    (Product::BenchWiz, "Moss"),
    (Product::StartWiz, "Gold"),
    (Product::CopyWiz, "Amber"),
    (Product::GrepWiz, "Coral"),
    (Product::WatchWiz, "Rose"),
];

fn themes(ui: &mut Ui, m: &mut Model) {
    let selected = wiz_ui::theme::selected(ui.ctx());
    if let Some(error) = &m.theme_error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    settings_card(ui, "Movement", None, |ui| {
        let mut moving = wiz_ui::theme::animations(ui.ctx());
        let before = moving;
        switch_row(ui, "Smooth animations", &mut moving);
        if moving != before {
            m.choose_animations(ui.ctx(), moving);
        }
        if moving && !crate::motion::allowed() {
            ui.label(
                egui::RichText::new(
                    "Off for the whole system right now. You can change that under Accessibility.",
                )
                .color(colors().muted),
            );
        }
    });
    settings_card(ui, "Colors", None, |ui| {
        let mut own = selected.is_none();
        switch_row(ui, "Use each app’s original colors", &mut own);
        if own != selected.is_none() {
            m.choose_colors(ui.ctx(), (!own).then_some(Product::CoreWiz));
        }
        let column_width = ((ui.available_width() - 3. * wiz_ui::metrics::GAP) / 4.).floor();
        for row in THEMES.chunks(4) {
            ui.horizontal(|ui| {
                for &(product, name) in row {
                    let active = Some(product) == selected;
                    let (rect, res) =
                        ui.allocate_exact_size(vec2(column_width, 76.), Sense::click());
                    res.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            true,
                            active,
                            name,
                        )
                    });
                    choice_frame(ui, rect, &res, active);
                    let pal = product.palette();
                    let p = ui.painter();
                    let tile = Rect::from_min_max(
                        rect.min + vec2(6., 6.),
                        rect.right_bottom() - vec2(6., 29.),
                    );
                    p.rect_filled(tile, 5, pal.bg);
                    let pane = tile.shrink(5.);
                    let nav =
                        Rect::from_min_size(pane.min, vec2(pane.width() * 0.26, pane.height()));
                    p.rect_filled(nav, 3, pal.surface);
                    p.rect_filled(
                        Rect::from_min_size(nav.min + vec2(3., 4.), vec2(nav.width() - 6., 4.)),
                        2,
                        pal.accent,
                    );
                    let start = nav.right() + 5.;
                    let width = pane.right() - start;
                    for (dy, len, color) in [
                        (2., 0.74, pal.muted),
                        (10., 0.94, pal.line),
                        (20., 0.53, pal.accent),
                    ] {
                        p.rect_filled(
                            Rect::from_min_size(
                                pos2(start, pane.top() + dy),
                                vec2(width * len, if dy == 20. { 7. } else { 4. }),
                            ),
                            2,
                            color,
                        );
                    }
                    let dot = pos2(rect.left() + 12., rect.bottom() - 15.);
                    p.circle_filled(dot, 5., pal.accent);
                    p.text(
                        dot + vec2(10., 0.),
                        Align2::LEFT_CENTER,
                        name,
                        font(ui.ctx(), 12., LABEL),
                        pal.text,
                    );
                    if active {
                        let corner = tile.right_top() + vec2(-7., 7.);
                        p.circle_filled(corner, 7., pal.accent);
                        p.line_segment(
                            [corner + vec2(-3., 0.), corner + vec2(-1., 2.)],
                            Stroke::new(1.6_f32, pal.ink),
                        );
                        p.line_segment(
                            [corner + vec2(-1., 2.), corner + vec2(3., -2.)],
                            Stroke::new(1.6_f32, pal.ink),
                        );
                    }
                    if res.clicked() {
                        m.choose_colors(ui.ctx(), Some(product));
                    }
                    res.on_hover_text(format!("{name} · {}", product.name()));
                }
            });
        }
    });
    ui.label(
        egui::RichText::new(if selected.is_none() {
            "Each app uses its own colors. Pick a theme to share it between them."
        } else {
            "The desktop and compatible apps update as soon as you choose a theme."
        })
        .color(colors().muted),
    );
}
