use crate::{
    Action, Panel, art,
    catalog::{Entry, Kind},
    model::{Model, View},
    native,
};
use eframe::egui::{
    self, Align2, Color32 as C, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use wiz_ui::{
    Icon, Product,
    fonts::{BRAND, HEADING, LABEL, REGULAR, font},
    icons,
};

pub(crate) fn colors() -> wiz_ui::Palette {
    wiz_ui::theme::current(Product::ShellWiz)
}

mod popup;
#[cfg(target_os = "linux")]
mod screens;
pub use popup::options;
#[cfg(target_os = "linux")]
pub(crate) use screens::screens;
mod settings_window;
pub use settings_window::settings;
mod shortcut_menu;
pub use shortcut_menu::shortcuts;
mod storage;
pub(crate) use storage::{storage_card, storage_height};
#[cfg(not(target_os = "linux"))]
mod ours;
mod wall;
pub use wall::Desktop;

pub(crate) fn control(ui: &Ui, rect: Rect, label: &str, icon: Icon, primary: bool) -> bool {
    let res = ui.interact(rect, ui.id().with(label), Sense::click());
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let p = ui.painter();
    let ink = if primary { colors().ink } else { colors().text };
    let fill = match (primary, res.hovered() || res.has_focus()) {
        (true, true) => colors().accent.lerp_to_gamma(C::WHITE, 0.2),
        (true, false) => colors().accent,
        (false, true) => colors().hover,
        (false, false) => colors().surface,
    };
    p.rect(
        rect,
        9,
        fill,
        Stroke::new(
            1.0_f32,
            if res.has_focus() {
                colors().accent
            } else if primary {
                fill
            } else {
                colors().line
            },
        ),
        StrokeKind::Inside,
    );
    icons::paint(
        p,
        Rect::from_center_size(rect.left_center() + vec2(21., 0.), Vec2::splat(18.)),
        icon,
        ink,
        ink,
    );
    p.text(
        rect.left_center() + vec2(39., 0.),
        Align2::LEFT_CENTER,
        label,
        font(ui.ctx(), 13., LABEL),
        ink,
    );
    res.clicked()
}

/// Whether the desktop here can be covered by ours.
#[cfg(target_os = "linux")]
pub fn can_replace() -> bool {
    use crate::control;
    static CAN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(test)
        || *CAN
            .get_or_init(|| control::desktop() == control::Desktop::Cinnamon && !control::wayland())
}

/// Whether ShellWiz is the whole Linux desktop, so leaving it signs out.
pub fn own_session() -> bool {
    #[cfg(target_os = "linux")]
    return crate::session::own();
    #[cfg(not(target_os = "linux"))]
    false
}

/// Opens the file browser where no app entry for it exists.
pub fn home_folder() -> Option<Action> {
    cfg!(not(windows)).then(std::env::home_dir)?.map(|path| {
        Action::Launch(shellwiz::catalog::Entry {
            label: "FileWiz".into(),
            path,
            kind: shellwiz::catalog::Kind::Folder,
        })
    })
}

pub(crate) fn switch_row(ui: &mut Ui, label: &str, value: &mut bool) {
    let (rect, _) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            wiz_ui::CONTROL_HEIGHT * crate::sizes::room(ui.ctx()),
        ),
        Sense::hover(),
    );
    // Its text and its switch are 4 points inside, unlike those of other rows.
    wiz_ui::switch_at(ui, rect.expand2(vec2(4., 0.)), value, label);
    crate::mark::show(ui, "", label, rect);
}

/// The edge of a card on the desktop. The picture shines through it a little.
pub(crate) fn edge(lit: bool) -> egui::Color32 {
    colors().text.gamma_multiply(if lit { 0.32 } else { 0.12 })
}

pub(crate) fn choice_frame(ui: &Ui, rect: Rect, response: &egui::Response, selected: bool) {
    let p = colors();
    let fill = if selected {
        p.active
    } else if response.hovered() {
        p.hover
    } else {
        p.panel
    };
    let stroke = if selected || response.has_focus() {
        p.accent
    } else {
        p.line
    };
    ui.painter().rect(
        rect,
        8,
        fill,
        Stroke::new(
            if response.has_focus() {
                2.0_f32
            } else {
                1.0_f32
            },
            stroke,
        ),
        StrokeKind::Inside,
    );
}
