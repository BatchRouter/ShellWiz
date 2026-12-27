//! Free space on the drives. The card itself is shared with other systems.
use super::{layout::Size, *};
use crate::{desktop, model::Model, native::Disk};
use eframe::egui::Ui;

/// How often the desktop asks for the drives.
pub const EVERY: std::time::Duration = std::time::Duration::from_secs(30);

fn rows(size: Size) -> usize {
    match size {
        Size::Small => 1,
        Size::Medium => 2,
        Size::Large => 4,
    }
}

pub fn size(size: Size, disks: usize) -> Vec2 {
    let width = of_size(size, [vec2(200., 0.), vec2(WIDTH, 0.), vec2(320., 0.)]).x;
    vec2(width, desktop::storage_height(disks.min(rows(size))))
}

pub fn show(
    ui: &Ui,
    rect: Rect,
    size: Size,
    disks: &[Disk],
    model: &Model,
) -> Option<crate::Action> {
    let shown = &disks[..disks.len().min(rows(size))];
    desktop::storage_card(ui, rect, shown, &model.apps)
}
