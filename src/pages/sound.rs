//! Devices, levels and the volume of each app.
use super::Shown;
use eframe::egui::{Rect, Ui, vec2};

pub const PAGE: super::Page = super::Page {
    id: "sound",
    title: "Sound",
    words: "audio mixer volume microphone input applications devices speakers output headphones mute",
    rows: if cfg!(target_os = "linux") {
        &["Allow speaker volume above 100%"]
    } else {
        &[]
    },
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let top = ui.next_widget_position().y;
    #[cfg(target_os = "linux")]
    shown.state::<super::sound_devices::SoundDevices>().show(ui);
    let height = shown.height - (ui.next_widget_position().y - top);
    let area = Rect::from_min_size(
        ui.next_widget_position(),
        vec2(ui.available_width(), (height - 44.).max(200.)),
    );
    let mut mixer = crate::region(ui, area, shown.id);
    shown.views.show(&mut mixer, shown.id);
    ui.advance_cursor_after_rect(area);
    #[cfg(target_os = "linux")]
    shown.options(ui);
}
