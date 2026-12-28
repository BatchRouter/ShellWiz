//! The settings window and what its pages show.
use super::*;
pub fn settings(ui: &mut Ui, m: &mut Model, views: &mut crate::settings::Views) -> Option<Action> {
    let ctx = ui.ctx().clone();
    let rect = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(rect, 0, colors().panel);
    let x = rect.left() + 20.;
    let right = rect.right() - 20.;
    let top = rect.top() + 19.;
    let pos = |n: f32| pos2(x, top + n);
    let hint = m
        .status
        .as_ref()
        .map_or("Ctrl+F   Search settings", |(message, _)| message);
    wiz_ui::Header::new(Product::ShellWiz)
        .window()
        .title(crate::settings::TITLE)
        .show_inside(ui, |bar| {
            bar.trailing(|ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(hint)
                            .font(font(&ctx, 12., REGULAR))
                            .color(colors().muted),
                    )
                    .truncate(),
                )
            });
        });
    let before = m.appearance;
    let old_wallpaper = m.theme;
    let old_indexed = m.indexed;
    let row_y = rect.bottom() - 52.;
    let footer = Rect::from_min_size(pos2(x, row_y), vec2(right - x, 36.));
    let body = Rect::from_min_max(pos(45.), pos2(right, row_y - 16.));
    let mut page = crate::region(ui, body, "settings-pages");
    if body.height() < 400. {
        page.spacing_mut().item_spacing.y = 3.0;
    }
    let mut state = std::mem::take(&mut m.settings);
    let (mut action, mut go, mut active) = (None, None, "");
    let height = body.height();
    let picture = |painter: &egui::Painter, place: Rect, id: &str| {
        crate::sunset::paint(painter, place, crate::pages::page_pictures::of(id));
    };
    wiz_ui::settings::SettingsView::new(crate::pages::groups())
        .pictures(&picture)
        .show(&mut page, &mut state, |ui, id| {
            active = crate::pages::known(id).unwrap_or_default();
            let mut shown = crate::pages::Shown {
                id: active,
                model: &mut *m,
                views: &mut *views,
                height,
                action: None,
                go: None,
            };
            crate::pages::show(ui, &mut shown);
            (action, go) = (shown.action, shown.go);
        });
    views.retain(active);
    let meant = crate::pages::meant(crate::pages::choices(), active, state.query());
    if meant != views.pointed {
        views.pointed = meant;
        if let Some(place) = meant {
            crate::mark::set(&ctx, place);
        }
    }
    m.settings = if let Some(id) = go {
        wiz_ui::settings::SettingsState::on_page(id)
    } else {
        state
    };
    let widest = 184. * crate::sizes::text(&ctx).max(1.);
    let button_width = ((footer.width() - 16.) / 3.).min(widest);
    let reset_rect = Rect::from_min_size(footer.min, vec2(button_width, 36.));
    let reset_pins = reset_rect.translate(vec2(button_width + 8., 0.));
    let leave = Rect::from_min_size(
        pos2(footer.right() - button_width, row_y),
        vec2(button_width, 36.),
    );
    if place(
        ui,
        reset_rect,
        Align::Min,
        Button::quiet(Icon::Refresh, "Reset appearance"),
    ) {
        m.appearance = crate::model::Appearance {
            replace_taskbar: m.appearance.replace_taskbar,
            ..Default::default()
        };
        m.theme = 0;
        m.choose_colors(&ctx, Some(Product::CoreWiz));
        m.choose_look(&ctx, wiz_ui::Look::default());
        if m.theme_error.is_none() && !wiz_ui::theme::settings_borders(&ctx) {
            m.choose_settings_borders(&ctx, true);
        }
        if m.theme_error.is_none() {
            m.message("Appearance restored.");
        }
    }
    if before != m.appearance || old_wallpaper != m.theme || old_indexed != m.indexed {
        m.save();
    }
    if place(
        ui,
        reset_pins,
        Align::Min,
        Button::quiet(Icon::Refresh, "Restore pins"),
    ) {
        m.reset_pins();
        m.message("Default pins restored.");
    }
    let (label, icon, leave_action) = if own_session() {
        ("Sign out", Icon::Back, Action::Exit)
    } else if m.session {
        ("Return to Windows", Icon::Back, Action::Exit)
    } else if m.shared || cfg!(not(windows)) {
        ("Exit taskbar", Icon::Close, Action::Exit)
    } else {
        ("Separate desktop…", Icon::Forward, Action::Session)
    };
    let button = if m.session {
        Button::primary(icon, label)
    } else {
        Button::quiet(icon, label)
    };
    if place(ui, leave, Align::Max, button) {
        return Some(leave_action);
    }
    action
}
