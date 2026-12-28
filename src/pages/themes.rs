//! Colors and movement.
use super::Shown;
use crate::{
    center,
    desktop::{choice_frame, colors, switch_row},
    model::{Brightness, Model},
    sketch::{self, Part},
};
use eframe::egui::{self, Align2, Painter, Rect, Sense, Stroke, Ui, pos2, vec2};
use wiz_ui::{
    Dropdown, Look, Palette, Product,
    fonts::{LABEL, font},
    pictures,
    settings::settings_card,
    theme,
};

mod own;
mod saved;
mod sizes;
mod windows;

pub const PAGE: super::Page = super::Page {
    id: "themes",
    title: "Themes",
    words: "looks saved save share dark light mode bright night day sunrise sunset high contrast colors colours palette appearance own accent hue text size font large small larger bigger density compact roomy room spacing animations movement motion effects smooth apps default blue sky mint teal moss amber coral rose gold transparency transparent blur glass depth shine through round rounded square corner radius show settings borders borderless flat outline sidebar tiles groups edge frame title bar header browser firefox chrome mouse pointer cursor arrow",
    rows: &[
        "Saved looks",
        "Brightness",
        "Contrast",
        "Your own color",
        "Text size",
        "Room between things",
        "Show settings borders",
        "Window corners",
        "Line around windows",
        #[cfg(any(windows, target_os = "linux"))]
        "Color from the desktop picture",
        #[cfg(any(windows, target_os = "linux"))]
        "See-through panels",
        "Smooth animations",
        #[cfg(any(windows, target_os = "linux"))]
        "Mouse pointer",
        #[cfg(target_os = "linux")]
        "Use these colors in other apps",
        #[cfg(target_os = "linux")]
        "Apps with a title bar of their own",
    ],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    saved::show(ui, shown);
    let m = &mut *shown.model;
    if let Some(error) = &m.theme_error {
        crate::center::failed(ui, error);
    }
    brightness(ui, m);
    contrast(ui, m);
    themes(ui, m);
    sizes::show(ui, m);
    settings_borders(ui, m);
    windows::show(ui, m);
    #[cfg(any(windows, target_os = "linux"))]
    see_through(ui, m);
    movement(ui, m);
    #[cfg(any(windows, target_os = "linux"))]
    shown.state::<super::pointer::Pointer>().show(ui);
    #[cfg(target_os = "linux")]
    {
        shown.state::<super::look::Look>().show(ui);
        shown.state::<super::own_bars::OwnBars>().show(ui);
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

/// The colors that a choice about them would lead to.
fn in_look(ctx: &egui::Context, look: Look) -> Palette {
    look.palette(theme::selected(ctx).unwrap_or(Product::ShellWiz))
}

fn brightness(ui: &mut Ui, m: &mut Model) {
    let now = theme::look(ui.ctx());
    let [dark, light] = [false, true].map(|light| in_look(ui.ctx(), Look { light, ..now }));
    let before = m.appearance;
    settings_card(ui, "Brightness", None, |ui| {
        let choices = [
            (Brightness::Dark, "Dark"),
            (Brightness::Light, "Light"),
            (Brightness::Day, "Light by day"),
            #[cfg(windows)]
            (Brightness::System, "Same as Windows apps"),
        ];
        let options = &mut m.appearance;
        let answer = pictures(ui, "Brightness", &mut options.brightness, &choices, {
            |painter, place, choice| {
                let all = |painter: &Painter, colors| {
                    sketch::paint_with(colors, painter, place, &before, Part::Row);
                };
                all(
                    painter,
                    if *choice == Brightness::Dark {
                        dark
                    } else {
                        light
                    },
                );
                if matches!(choice, Brightness::Day | Brightness::System) {
                    let half = Rect::from_min_max(place.center_top(), place.max);
                    let clip = painter.clip_rect().intersect(half);
                    all(&painter.with_clip_rect(clip), dark);
                }
            }
        });
        crate::mark::show(ui, "", "Brightness", answer.rect);
        if options.brightness == Brightness::Day {
            hour(ui, "Light from", &mut options.light_from, before.clock_12h);
            hour(ui, "Dark from", &mut options.light_until, before.clock_12h);
        }
    });
    if m.appearance != before {
        m.follow_brightness(ui.ctx());
    }
}

fn hour(ui: &mut Ui, label: &str, value: &mut u8, twelve: bool) {
    let names = (0..24).map(|hour| {
        let time = format!("{hour:02}:00");
        if twelve {
            crate::clock::twelve_hour(&time)
        } else {
            time
        }
    });
    let names: Vec<_> = names.collect();
    let options: Vec<_> = (0_u8..).zip(names.iter().map(String::as_str)).collect();
    center::row(ui, label, "", |ui| {
        ui.add(Dropdown::new(label, value, &options).width(120.));
    });
}

/// Also on the page for accessibility.
pub(super) fn contrast(ui: &mut Ui, m: &mut Model) {
    let now = theme::look(ui.ctx());
    let mut high = now.contrast;
    settings_card(ui, "Contrast", None, |ui| {
        let choices = [(false, "Normal"), (true, "High")];
        let options = &m.appearance;
        let answer = pictures(ui, "Contrast", &mut high, &choices, {
            |painter, place, &contrast| {
                let colors = in_look(painter.ctx(), Look { contrast, ..now });
                sketch::paint_with(colors, painter, place, options, Part::Row);
            }
        });
        crate::mark::show(ui, "", "Contrast", answer.rect);
    });
    if high != now.contrast {
        let contrast = high;
        m.choose_look(ui.ctx(), Look { contrast, ..now });
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn see_through(ui: &mut Ui, m: &mut Model) {
    let label = "See-through panels";
    settings_card(ui, "Transparency", None, |ui| {
        let options = &mut m.appearance;
        let hint = if theme::look(ui.ctx()).contrast {
            "Has no effect while the contrast is high."
        } else {
            "The picture on the desktop shines softly through the taskbar and panels."
        };
        crate::center::row(ui, label, hint, |ui| {
            crate::center::switch(ui, &mut options.see_through, label);
        });
        #[cfg(target_os = "linux")]
        if options.see_through && !options.own_desktop {
            let text = "Another program draws the desktop now, so panels stay plain. You can change that on the Desktop page.";
            ui.label(egui::RichText::new(text).color(colors().muted));
        }
    });
}

fn settings_borders(ui: &mut Ui, m: &mut Model) {
    let hint = "Outline the sidebar, groups and Home tiles in Wiz apps.";
    settings_card(ui, "Settings layout", Some(hint), |ui| {
        let mut borders = theme::settings_borders(ui.ctx());
        let before = borders;
        switch_row(ui, "Show settings borders", &mut borders);
        if borders != before {
            m.choose_settings_borders(ui.ctx(), borders);
        }
    });
}

fn movement(ui: &mut Ui, m: &mut Model) {
    settings_card(ui, "Movement", None, |ui| {
        let mut moving = theme::animations(ui.ctx());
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
}

fn themes(ui: &mut Ui, m: &mut Model) {
    let look = theme::look(ui.ctx());
    let selected = theme::selected(ui.ctx()).filter(|_| look.accent.is_none());
    settings_card(ui, "Colors", None, |ui| {
        let mut own = selected.is_none() && look.accent.is_none();
        let before = own;
        switch_row(ui, "Use each app’s original colors", &mut own);
        if own != before {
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
                    let pal = Look {
                        accent: None,
                        ..look
                    }
                    .palette(product);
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
        own::color(ui, m);
        #[cfg(any(windows, target_os = "linux"))]
        own::from_picture(ui, m);
        center::muted(
            ui,
            if own {
                "Each app uses its own colors. Pick a theme to share it between them."
            } else {
                "The desktop and compatible apps change at once."
            },
        );
    });
}
