//! The month, with today marked.
use super::{layout::Size, *};
use crate::tray::{Month, WEEKDAYS};
use shellwiz::LocalTime;

pub fn size(size: Size) -> Vec2 {
    of_size(
        size,
        [vec2(172., 128.), vec2(WIDTH, 214.), vec2(320., 280.)],
    )
}

pub fn show(painter: &Painter, rect: Rect, size: Size) {
    let now = shellwiz::native::local_time();
    let month = Month {
        year: now.year,
        month: now.month.clamp(1, 12),
    };
    card(painter, rect, false);
    if size == Size::Small {
        return today(painter, rect, month, now);
    }
    // The large one is the medium one, bigger.
    let grow = rect.width() / WIDTH;
    let ctx = painter.ctx();
    painter.text(
        rect.min + vec2(17., 22.) * grow,
        Align2::LEFT_CENTER,
        format!("{} {}", month.name(), month.year),
        fonts::font(ctx, 14. * grow, fonts::HEADING),
        colors().text,
    );
    let width = (rect.width() - 24. * grow) / 7.;
    let center = |column: usize, y: f32| {
        pos2(
            rect.left() + 12. * grow + (column as f32 + 0.5) * width,
            rect.top() + y * grow,
        )
    };
    let small = fonts::font(ctx, 11.5 * grow, fonts::LABEL);
    for (column, name) in WEEKDAYS.iter().enumerate() {
        let letters: String = name.chars().take(2).collect();
        painter.text(
            center(column, 46.),
            Align2::CENTER_CENTER,
            letters,
            small.clone(),
            colors().muted,
        );
    }
    for day in 1..=month.days() {
        let index = month.first_weekday() + usize::from(day) - 1;
        let at = center(index % 7, 70. + (index / 7) as f32 * 25.);
        let today = day == now.day;
        if today {
            painter.circle_filled(at, 11.5 * grow, colors().accent);
        }
        let ink = if today { colors().ink } else { colors().text };
        painter.text(at, Align2::CENTER_CENTER, day, small.clone(), ink);
    }
}

/// Only the day.
fn today(painter: &Painter, rect: Rect, month: Month, now: LocalTime) {
    let ctx = painter.ctx();
    let index = month.first_weekday() + usize::from(now.day.max(1)) - 1;
    let parts = [
        (24., 13., WEEKDAYS[index % 7].to_owned()),
        (66., 46., now.day.to_string()),
        (108., 13., month.name().to_string()),
    ];
    for (y, size, text) in parts {
        painter.text(
            pos2(rect.center().x, rect.top() + y),
            Align2::CENTER_CENTER,
            text,
            fonts::font(ctx, size, fonts::HEADING),
            colors().text,
        );
    }
}
