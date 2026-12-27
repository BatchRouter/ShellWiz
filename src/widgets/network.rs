//! How fast the network is, down and up.
use super::{
    layout::Size,
    sampler::{self, Sampler, rate},
    *,
};

pub fn size(size: Size) -> Vec2 {
    of_size(size, [vec2(188., 76.), vec2(WIDTH, 152.), vec2(320., 228.)])
}

/// The top of the graph: the fastest speed in it, but never less than this, so
/// that a quiet network does not look busy.
fn ceiling(traffic: impl Iterator<Item = (f64, f64)>) -> f64 {
    traffic.fold(100_000., |most, (down, up)| most.max(down).max(up))
}

pub fn show(painter: &Painter, rect: Rect, size: Size, sampler: &Sampler) {
    card(painter, rect, false);
    let (down, up) = sampler.traffic.back().copied().unwrap_or_default();
    if size == Size::Small {
        line(painter, rect, 25., "Down", &rate(down));
        line(painter, rect, 51., "Up", &rate(up));
        return;
    }
    let most = ceiling(sampler.traffic.iter().copied());
    let each = (rect.height() - 24.) / 2.;
    for (index, (name, now, of)) in [("Down", down, 0), ("Up", up, 1)].into_iter().enumerate() {
        let top = rect.top() + 12. + each * index as f32;
        let part = Rect::from_min_max(pos2(rect.left(), top), rect.max);
        line(painter, part, 10., name, &rate(now));
        let area = Rect::from_min_max(
            pos2(rect.left() + 17., top + 22.),
            pos2(rect.right() - 17., top + each - 4.),
        );
        let values: Vec<_> = sampler
            .traffic
            .iter()
            .map(|&(down, up)| ([down, up][of] / most) as f32)
            .collect();
        graph(painter, area, &values, sampler::MOST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_network_stays_low_in_the_graph() {
        assert_eq!(ceiling([(10., 20.)].into_iter()), 100_000.);
        assert_eq!(ceiling([(10., 3e6), (2e6, 0.)].into_iter()), 3e6);
    }
}
