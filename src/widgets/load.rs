//! The processor, memory and network in one card.
use super::{
    layout::Size,
    sampler::{self, Sampler, rate},
    *,
};

const GIB: f64 = (1_u64 << 30) as f64;

pub fn size(size: Size) -> Vec2 {
    of_size(
        size,
        [vec2(WIDTH, 82.), vec2(WIDTH, 152.), vec2(320., 216.)],
    )
}

pub fn show(painter: &Painter, rect: Rect, size: Size, sampler: &Sampler, lit: bool) {
    card(painter, rect, lit);
    let load = sampler.load.back().copied().unwrap_or(0.);
    line(
        painter,
        rect,
        22.,
        "Processor",
        &format!("{:.0} %", load * 100.),
    );
    let left = rect.left() + 17.;
    let right = rect.right() - 17.;
    // The graph takes what the size adds.
    let extra = match size {
        Size::Small => -46.,
        Size::Medium => 0.,
        Size::Large => 64.,
    };
    if size != Size::Small {
        let area = Rect::from_min_max(
            pos2(left, rect.top() + 36.),
            pos2(right, rect.top() + 72. + extra),
        );
        let values: Vec<_> = sampler.load.iter().copied().collect();
        graph(painter, area, &values, sampler::MOST);
    }
    let top = rect.top() + extra;
    let lower = Rect::from_min_max(pos2(rect.left(), top), rect.max);
    let (used, total) = sampler.memory;
    let memory = format!("{:.1} of {:.0} GB", used as f64 / GIB, total as f64 / GIB);
    let y = if size == Size::Small { 90. } else { 92. };
    line(painter, lower, y, "Memory", &memory);
    let track = Rect::from_min_max(pos2(left, top + y + 12.), pos2(right, top + y + 16.));
    painter.rect_filled(track, 2, colors().surface);
    let mut fill = track;
    fill.max.x = left + track.width() * (used as f32 / total.max(1) as f32).min(1.);
    painter.rect_filled(fill, 2, colors().accent);
    if size != Size::Small {
        let (down, up) = sampler.traffic.back().copied().unwrap_or_default();
        let speeds = format!("{} in, {} out", rate(down), rate(up));
        line(painter, lower, 130., "Network", &speeds);
    }
}
