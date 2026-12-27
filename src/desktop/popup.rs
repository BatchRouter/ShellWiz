//! Panels that ask a question, such as opening a separate desktop.
use super::*;
pub fn options(ui: &mut Ui, m: &mut Model) -> Option<Action> {
    #[cfg(not(windows))]
    if m.panel == Panel::Snap {
        return crate::snap_picker::show(ui);
    }
    // The screenshot harness renders just the client area on its private desktop.
    if m.panel == Panel::Settings {
        return settings(ui, m, &mut Default::default());
    }
    let rect = ui.max_rect();
    let p = ui.painter().clone();
    let ctx = ui.ctx().clone();
    p.rect(
        rect,
        12,
        colors().panel,
        Stroke::new(1.0_f32, colors().line),
        StrokeKind::Inside,
    );
    let x = rect.left() + 24.;
    let right = rect.right() - 24.;
    let top = rect.top() + 23.;
    let pos = |n: f32| pos2(x, top + n);
    let title = |n: f32, t: &str| {
        p.text(
            pos(n),
            Align2::LEFT_TOP,
            t,
            font(&ctx, 15., HEADING),
            colors().text,
        )
    };
    let small = |n: f32, t: &str| {
        p.text(
            pos(n),
            Align2::LEFT_TOP,
            t,
            font(&ctx, 13., REGULAR),
            colors().muted,
        )
    };
    let button = Rect::from_min_size(pos2(right - 32., top - 2.), Vec2::splat(32.));
    let close = ui.interact(button, ui.id().with("close"), Sense::click());
    close.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Close settings")
    });
    if close.hovered() || close.has_focus() {
        p.rect_filled(button, 7, colors().hover);
    }
    icons::paint(
        &p,
        button.shrink(7.),
        Icon::Close,
        colors().muted,
        colors().muted,
    );
    if close.clicked() {
        return Some(Action::Dismiss);
    }
    if m.panel == Panel::Confirm {
        p.text(
            pos(0.),
            Align2::LEFT_TOP,
            "Open a separate desktop?",
            font(&ctx, 23., BRAND),
            colors().text,
        );
        small(48., "Your Windows desktop and its apps stay open.");
        small(70., "Some apps may reopen on your Windows desktop.");
        small(
            109.,
            "Close apps on the separate desktop before returning, or reopen it to resume.",
        );
        if m.shared {
            small(
                131.,
                "Start, FileWiz and KeyWiz are already available here.",
            );
        }
        title(176., "Return with Ctrl + Alt + F11");
        small(
            203.,
            "Or click the chevron by the clock and choose Return to Windows.",
        );
        let yes = Rect::from_min_size(pos(251.), vec2(207., 39.));
        if place(
            ui,
            yes,
            Align::Min,
            Button::primary(Icon::Forward, "Open separate desktop"),
        ) {
            return Some(Action::Session);
        }
        let no = Rect::from_min_size(yes.min + vec2(220., 0.), vec2(115., 39.));
        let label = if m.shared { "Stay here" } else { "Cancel" };
        if place(ui, no, Align::Min, Button::secondary(Icon::Back, label)) {
            return Some(Action::Dismiss);
        }
        return None;
    }
    None
}
