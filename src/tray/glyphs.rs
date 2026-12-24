//! The network, speaker and battery pictures.
use super::*;
pub(super) fn chevron(painter: &Painter, center: Pos2, direction: f32) {
    painter.add(Shape::line(
        vec![
            center + vec2(-direction * 2.0, -4.0),
            center + vec2(direction * 2.0, 0.0),
            center + vec2(-direction * 2.0, 4.0),
        ],
        Stroke::new(1.6_f32, colors().text),
    ));
}

pub(super) fn network_icon(painter: &Painter, center: Pos2, size: f32, state: Network) {
    let scale = size / 20.0;
    let point = |x, y| center + vec2(x, y) * scale;
    let color = match state {
        Network::Online => colors().accent,
        Network::Local | Network::Limited => colors().accent,
        Network::Offline | Network::Unknown => colors().muted,
    };
    let stroke = Stroke::new(1.45 * scale, color);
    painter.circle_stroke(center, 7.8 * scale, stroke);
    if state == Network::Unknown {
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
    if state == Network::Offline {
        painter.line_segment(
            [point(-8.4, 8.4), point(8.4, -8.4)],
            Stroke::new(1.8 * scale, colors().muted),
        );
    } else if matches!(state, Network::Local | Network::Limited) {
        painter.circle_filled(point(6.5, 6.1), 2.0 * scale, AMBER);
    }
}

pub(super) fn speaker_icon(painter: &Painter, center: Pos2, size: f32, audio: Option<Audio>) {
    let scale = size / 20.0;
    let point = |x, y| center + vec2(x, y) * scale;
    let color = match audio {
        Some(audio) if !audio.muted => colors().accent,
        Some(_) | None => colors().muted,
    };
    let stroke = Stroke::new(1.45 * scale, color);
    painter.add(Shape::closed_line(
        vec![
            point(-8.4, -2.7),
            point(-5.3, -2.7),
            point(-1.3, -6.4),
            point(-1.3, 6.4),
            point(-5.3, 2.7),
            point(-8.4, 2.7),
        ],
        stroke,
    ));
    if let Some(audio) = audio {
        if audio.muted {
            let mute = Stroke::new(1.5 * scale, colors().muted);
            painter.line_segment([point(2.4, -2.5), point(7.4, 2.5)], mute);
            painter.line_segment([point(7.4, -2.5), point(2.4, 2.5)], mute);
        } else if audio.volume > 0 {
            painter.add(Shape::line(
                vec![
                    point(2.1, -3.2),
                    point(3.4, -1.6),
                    point(3.9, 0.0),
                    point(3.4, 1.6),
                    point(2.1, 3.2),
                ],
                stroke,
            ));
            if audio.volume >= 45 {
                painter.add(Shape::line(
                    vec![
                        point(5.1, -6.1),
                        point(7.2, -3.5),
                        point(8.0, 0.0),
                        point(7.2, 3.5),
                        point(5.1, 6.1),
                    ],
                    stroke,
                ));
            }
        }
    } else {
        unknown_mark(painter, point(5.0, 0.0), scale * 0.82, colors().muted);
    }
}

fn unknown_mark(painter: &Painter, center: Pos2, scale: f32, color: Color32) {
    let point = |x, y| center + vec2(x, y) * scale;
    painter.add(Shape::line(
        vec![
            point(-1.6, -2.2),
            point(-0.8, -3.2),
            point(1.0, -3.2),
            point(1.6, -2.2),
            point(1.3, -1.0),
            point(0.0, 0.1),
            point(0.0, 1.1),
        ],
        Stroke::new(1.15 * scale, color),
    ));
    painter.circle_filled(point(0.0, 3.0), 0.65 * scale, color);
}

pub(super) fn battery_icon(painter: &Painter, center: Pos2, size: f32, battery: Battery) {
    let scale = size / 20.0;
    let point = |x, y| center + vec2(x, y) * scale;
    let color = match battery.power {
        BatteryPower::Charging => colors().accent,
        BatteryPower::OnBattery if battery.percent.is_some_and(|percent| percent <= 20) => AMBER,
        _ => colors().accent,
    };
    painter.rect_stroke(
        Rect::from_min_max(point(-9.0, -4.7), point(7.0, 4.7)),
        2.3 * scale,
        Stroke::new(1.35 * scale, color),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [point(8.7, -1.4), point(8.7, 1.4)],
        Stroke::new(1.4 * scale, color),
    );
    if battery.power == BatteryPower::Charging {
        painter.add(Shape::line(
            vec![
                point(0.0, -3.0),
                point(-2.2, 0.2),
                point(0.3, 0.2),
                point(-0.8, 3.0),
            ],
            Stroke::new(1.45 * scale, colors().accent),
        ));
    } else if let Some(percent) = battery.percent {
        let fill = f32::from(percent) * 0.125;
        if fill > 0.0 {
            painter.rect_filled(
                Rect::from_min_max(point(-7.3, -2.9), point(-7.3 + fill, 2.9)),
                1.15 * scale,
                color,
            );
        }
    } else {
        painter.line_segment(
            [point(-2.4, 0.0), point(0.4, 0.0)],
            Stroke::new(1.2 * scale, color),
        );
    }
}
