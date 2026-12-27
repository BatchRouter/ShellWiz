//! The network pictures: Wi-Fi, cable or globe, with marks on top.
use super::*;
use glyphs::unknown_mark;

pub(super) fn network_icon(painter: &Painter, center: Pos2, size: f32, network: Network) {
    let scale = size / 20.0;
    let point = |x, y| center + vec2(x, y) * scale;
    let color = match network.reach {
        Reach::Online | Reach::Local | Reach::Limited => colors().accent,
        Reach::Offline | Reach::Unknown => colors().muted,
    };
    match network.link {
        Link::Wifi(level) => wifi(painter, center, scale, level, color),
        Link::Cable => cable(painter, center, scale, color),
        Link::Other => globe(painter, center, scale, network.reach, color),
    }
    if matches!(network.reach, Reach::Local | Reach::Limited) {
        // A warning at the top: the network is there, the internet is not.
        let mark = point(7.0, -6.0);
        painter.circle_filled(mark, 4.2 * scale, colors().warning);
        let ink = Stroke::new(1.3 * scale, colors().bg);
        painter.line_segment(
            [
                mark + vec2(0.0, -2.4) * scale,
                mark + vec2(0.0, 0.5) * scale,
            ],
            ink,
        );
        painter.circle_filled(mark + vec2(0.0, 2.3) * scale, 0.75 * scale, colors().bg);
    }
    if network.vpn {
        padlock(painter, point(6.0, 5.0), scale);
    }
}

fn wifi(painter: &Painter, center: Pos2, scale: f32, level: u8, color: Color32) {
    let base = center + vec2(0.0, 6.0) * scale;
    painter.circle_filled(base, 1.6 * scale, color);
    for (arc, radius) in (1..=3).zip([4.6, 8.4, 12.2]) {
        let points = (0..=12).map(|step| {
            let angle = (-135.0 + 7.5 * step as f32).to_radians();
            base + vec2(angle.cos(), angle.sin()) * radius * scale
        });
        let color = if arc <= level {
            color
        } else {
            colors().muted.gamma_multiply(0.35)
        };
        painter.add(Shape::line(
            points.collect(),
            Stroke::new(1.7 * scale, color),
        ));
    }
}

/// A screen with a plug under it.
fn cable(painter: &Painter, center: Pos2, scale: f32, color: Color32) {
    let point = |x, y| center + vec2(x, y) * scale;
    let stroke = Stroke::new(1.45 * scale, color);
    painter.rect_stroke(
        Rect::from_min_max(point(-8.0, -7.0), point(8.0, 3.5)),
        1.5 * scale,
        stroke,
        StrokeKind::Inside,
    );
    painter.line_segment([point(0.0, 3.5), point(0.0, 7.0)], stroke);
    painter.line_segment([point(-4.5, 7.2), point(4.5, 7.2)], stroke);
}

fn padlock(painter: &Painter, center: Pos2, scale: f32) {
    let point = |x, y| center + vec2(x, y) * scale;
    let body = Rect::from_min_max(point(-3.8, -0.6), point(3.8, 4.8));
    // A rim in the color of the bar keeps it apart from what is under it.
    painter.rect_filled(body.expand(1.3 * scale), 2.0 * scale, colors().bg);
    let shackle = [
        (-2.2, 0.0),
        (-2.2, -2.6),
        (-1.1, -3.8),
        (1.1, -3.8),
        (2.2, -2.6),
        (2.2, 0.0),
    ];
    painter.add(Shape::line(
        shackle.into_iter().map(|(x, y)| point(x, y)).collect(),
        Stroke::new(1.4 * scale, colors().text),
    ));
    painter.rect_filled(body, 1.2 * scale, colors().text);
}

fn globe(painter: &Painter, center: Pos2, scale: f32, reach: Reach, color: Color32) {
    let point = |x, y| center + vec2(x, y) * scale;
    let stroke = Stroke::new(1.45 * scale, color);
    painter.circle_stroke(center, 7.8 * scale, stroke);
    if reach == Reach::Unknown {
        unknown_mark(painter, center, scale * 0.95, color);
        return;
    }
    let inner = Stroke::new(1.1 * scale, color);
    painter.line_segment([point(-7.5, 0.0), point(7.5, 0.0)], inner);
    for direction in [-1.0, 1.0] {
        painter.add(Shape::line(
            vec![
                point(0.0, -7.7),
                point(direction * 2.3, -5.7),
                point(direction * 3.2, -3.1),
                point(direction * 3.5, 0.0),
                point(direction * 3.2, 3.1),
                point(direction * 2.3, 5.7),
                point(0.0, 7.7),
            ],
            inner,
        ));
    }
    if reach == Reach::Offline {
        painter.line_segment(
            [point(-8.4, 8.4), point(8.4, -8.4)],
            Stroke::new(1.8 * scale, colors().muted),
        );
    }
}
