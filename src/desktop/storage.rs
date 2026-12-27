//! The card with the free space of the drives.
use super::*;
use native::Disk;

pub fn storage_height(disks: usize) -> f32 {
    45. + disks as f32 * 46.
}

/// Shows these drives. A click opens SpaceWiz, or the first drive.
pub fn storage_card(ui: &Ui, card: Rect, disks: &[Disk], apps: &[Entry]) -> Option<Action> {
    let p = ui.painter();
    let hit = ui.interact(card, ui.id().with("storage"), Sense::click());
    let hit =
        crate::access::button(hit, "Storage, show what takes space").on_hover_text("Open SpaceWiz");
    let line = if hit.has_focus() {
        colors().accent
    } else {
        edge(hit.hovered())
    };
    p.rect(
        card,
        16,
        colors().bg.gamma_multiply(0.9),
        Stroke::new(1.0_f32, line),
        StrokeKind::Inside,
    );
    let ink = colors().accent;
    let mark = Rect::from_min_size(card.min + vec2(15., 10.), Vec2::splat(23.));
    wiz_ui::mark::paint(p, mark, Product::SpaceWiz);
    p.text(
        pos2(mark.right() + 8., mark.center().y),
        Align2::LEFT_CENTER,
        "Storage",
        font(ui.ctx(), 14., HEADING),
        colors().text,
    );
    icons::paint(
        p,
        Rect::from_center_size(pos2(card.right() - 23., mark.center().y), Vec2::splat(16.)),
        Icon::ChevronRight,
        colors().muted,
        ink,
    );
    for (i, d) in disks.iter().enumerate() {
        let y = card.top() + 53. + i as f32 * 46.;
        let left = card.left() + 17.;
        let right = card.right() - 17.;
        p.text(
            pos2(left, y),
            Align2::LEFT_CENTER,
            d.name.clone(),
            font(ui.ctx(), 13., HEADING),
            colors().text,
        );
        p.text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            format!("{:.1} GB free", d.free as f64 / 1e9),
            font(ui.ctx(), 12., REGULAR),
            colors().muted,
        );
        let track = Rect::from_min_max(pos2(left, y + 13.), pos2(right, y + 17.));
        p.rect_filled(track, 2, colors().surface);
        let used = (1. - d.free as f64 / d.total as f64).clamp(0., 1.) as f32;
        let mut fill = track;
        fill.max.x = left + used * track.width();
        let full = colors().warning;
        p.rect_filled(fill, 2, if used > 0.95 { full } else { ink });
    }
    let first = disks.first()?;
    hit.clicked().then(|| {
        let space = apps.iter().find(|e| e.label == "SpaceWiz").cloned();
        Action::Launch(space.unwrap_or_else(|| Entry {
            label: "System drive".into(),
            path: first.path.clone(),
            kind: Kind::Folder,
        }))
    })
}
