use crate::{
    Action, Panel, art,
    catalog::{Entry, Kind},
    model::{Model, View},
    native,
};
use eframe::egui::{
    self, Align, Align2, Color32 as C, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use wiz_ui::{
    Button, Icon, Product,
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

/// A button in `rect`, at its start or its end. Whether it was clicked.
pub(crate) fn place(ui: &mut Ui, rect: Rect, end: Align, button: Button<'_>) -> bool {
    let layout = match end {
        Align::Max => egui::Layout::right_to_left(Align::Center),
        _ => egui::Layout::left_to_right(Align::Center),
    };
    let builder = egui::UiBuilder::new().max_rect(rect).layout(layout);
    ui.new_child(builder).add(button).clicked()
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
