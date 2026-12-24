//! The Themes page and the choices on the Desktop page.
use super::*;
#[cfg(target_os = "linux")]
pub(super) fn desktop_choices(ui: &mut Ui, m: &mut Model) {
    use wiz_ui::settings::settings_card;
    let look = &mut m.appearance;
    if !own_session() && can_replace() {
        settings_card(ui, "Icons and widgets", None, |ui| {
            switch_row(ui, "Show them on the desktop", &mut look.own_desktop);
            if !look.own_desktop {
                ui.weak("The desktop that came with this system is in use.");
            }
        });
        if !look.own_desktop {
            return;
        }
    } else if !own_session() {
        return;
    }
    settings_card(ui, "Behind the icons", None, |ui| {
        ui.horizontal_wrapped(|ui| {
            wiz_ui::radio_value(ui, &mut look.own_picture, true, "Your picture");
            for (index, label) in art::THEMES.into_iter().enumerate() {
                let mut chosen = (!look.own_picture).then_some(m.theme);
                if wiz_ui::radio_value(ui, &mut chosen, Some(index), label).changed() {
                    look.own_picture = false;
                    m.theme = index;
                }
            }
        });
    });
    settings_card(ui, "Icons", None, |ui| {
        switch_row(ui, "Files, drives and Trash", &mut look.desktop_files);
        switch_row(ui, "Folder shortcuts", &mut look.desktop_shortcuts);
    });
    settings_card(ui, "Widgets", None, |ui| {
        switch_row(ui, "Clock", &mut look.desktop_clock);
        switch_row(ui, "System load", &mut look.desktop_system);
        switch_row(ui, "Storage space", &mut look.storage);
        switch_row(ui, "Calendar", &mut look.desktop_calendar);
    });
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

pub(super) fn themes(ui: &mut Ui, m: &mut Model) {
    use wiz_ui::settings::settings_card;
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
