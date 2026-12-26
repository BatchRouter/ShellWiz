//! The weather as a small drawing of simple shapes.
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use std::f32::consts::TAU;

const SUN: Color32 = Color32::from_rgb(250, 196, 84);
const MOON: Color32 = Color32::from_rgb(214, 222, 240);
const CLOUD: Color32 = Color32::from_rgb(176, 188, 208);
const DARK: Color32 = Color32::from_rgb(122, 134, 158);
const WATER: Color32 = Color32::from_rgb(98, 170, 255);
const SNOW: Color32 = Color32::from_rgb(232, 242, 255);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    Sun,
    /// Sun and cloud.
    Partly,
    Cloud,
    Rain,
    Snow,
    Thunder,
    Fog,
}

/// From the service's word, such as `lightrainshowers_night`. The second part
/// says whether the sun is down.
pub fn of(symbol: &str) -> (Sign, bool) {
    let has = |part: &str| symbol.contains(part);
    let sign = if has("thunder") {
        Sign::Thunder
    } else if has("snow") || has("sleet") {
        Sign::Snow
    } else if has("rain") || has("drizzle") {
        Sign::Rain
    } else if has("fog") {
        Sign::Fog
    } else if has("partlycloudy") || has("fair") {
        Sign::Partly
    } else if has("clearsky") {
        Sign::Sun
    } else {
        Sign::Cloud
    };
    (sign, symbol.ends_with("_night"))
}

pub fn paint(painter: &Painter, rect: Rect, symbol: &str) {
    let (sign, night) = of(symbol);
    let side = rect.width().min(rect.height());
    // Everything is measured in hundredths of the side, from the middle.
    let at = |x: f32, y: f32| rect.center() + vec2(x, y) * side / 100.;
    let unit = side / 100.;
    let line = |from: Pos2, to: Pos2, width: f32, color| {
        painter.line_segment([from, to], Stroke::new(width * unit, color));
    };
    let sun = |center: Pos2, size: f32| {
        if night {
            moon(painter, center, size * 1.5 * unit);
            return;
        }
        painter.circle_filled(center, size * unit, SUN);
        for step in 0..8 {
            let out = Vec2::angled(step as f32 * TAU / 8.) * size * unit;
            line(center + out * 1.4, center + out * 1.9, 6., SUN);
        }
    };
    // A flat bottom with three round tops.
    let cloud = |x: f32, y: f32, color| {
        for (dx, dy, radius) in [(-20., 6., 16.), (1., -4., 24.), (23., 7., 15.)] {
            painter.circle_filled(at(x + dx, y + dy), radius * unit, color);
        }
        let bottom = Rect::from_min_max(at(x - 21., y + 6.), at(x + 24., y + 22.));
        painter.rect_filled(bottom, 0, color);
    };
    match sign {
        Sign::Sun => sun(at(0., 0.), 23.),
        Sign::Partly => {
            sun(at(17., -17.), 15.);
            cloud(-5., 8., CLOUD);
        }
        Sign::Cloud => {
            cloud(13., -13., DARK);
            cloud(-5., 4., CLOUD);
        }
        Sign::Rain => {
            cloud(0., -13., CLOUD);
            for x in [-18., 2., 22.] {
                line(at(x, 19.), at(x - 8., 38.), 7., WATER);
            }
        }
        Sign::Snow => {
            cloud(0., -13., CLOUD);
            for (x, y) in [(-20., 24.), (1., 35.), (21., 24.)] {
                for step in 0..3 {
                    let out = Vec2::angled(step as f32 * TAU / 6.) * 8. * unit;
                    line(at(x, y) - out, at(x, y) + out, 3.5, SNOW);
                }
            }
        }
        Sign::Thunder => {
            cloud(0., -13., DARK);
            // Two halves, because the whole bolt has a corner that goes in.
            for half in [
                [(2., 6.), (16., 6.), (-2., 26.), (-12., 26.)],
                [(-3., 22.), (13., 22.), (-10., 46.), (-1., 26.)],
            ] {
                let points = half.map(|(x, y)| at(x, y)).to_vec();
                painter.add(Shape::convex_polygon(points, SUN, Stroke::NONE));
            }
        }
        Sign::Fog => {
            for (row, inset) in [(-24., 14.), (-8., 0.), (8., 8.), (24., 0.)] {
                line(at(-38. + inset, row), at(38. - inset / 2., row), 8., CLOUD);
            }
        }
    }
}

/// A crescent: the part of a disc that another disc does not cover.
fn moon(painter: &Painter, center: Pos2, radius: f32) {
    let steps = 14;
    let arc = |step: usize, width: f32| {
        let angle = TAU / 4. + step as f32 / steps as f32 * TAU / 2.;
        center + vec2(angle.cos() * width, angle.sin()) * radius
    };
    for step in 0..steps {
        let points = vec![
            arc(step, 1.),
            arc(step + 1, 1.),
            arc(step + 1, 0.35),
            arc(step, 0.35),
        ];
        painter.add(Shape::convex_polygon(points, MOON, Stroke::NONE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_has_a_drawing() {
        for (word, sign) in [
            ("clearsky_day", Sign::Sun),
            ("fair_night", Sign::Partly),
            ("partlycloudy_day", Sign::Partly),
            ("cloudy", Sign::Cloud),
            ("lightrainshowers_day", Sign::Rain),
            ("sleet", Sign::Snow),
            ("heavysnowandthunder", Sign::Thunder),
            ("fog", Sign::Fog),
            ("", Sign::Cloud),
        ] {
            assert_eq!(of(word).0, sign, "{word}");
        }
        assert!(of("clearsky_night").1 && !of("fog").1);
    }
}
