//! Original desktop artwork. The curves are pre-rendered once, then reused as a texture.
use crate::wallpapers::Rgb;
use eframe::egui::{self, Color32 as C, Pos2, Rect, Shape, Stroke, Vec2};

pub fn start_mark(p: &egui::Painter, r: Rect, style: crate::model::StartMark) {
    use crate::model::StartMark;
    let size = r.width().min(r.height());
    let center = r.center();
    let palette = wiz_ui::theme::current(wiz_ui::Product::ShellWiz);
    let tint = |original, shade| {
        if palette == wiz_ui::Product::CoreWiz.palette() {
            original
        } else {
            palette.accent.lerp_to_gamma(
                if shade < 0. { palette.bg } else { palette.text },
                f32::abs(shade),
            )
        }
    };
    match style {
        StartMark::Tiles => {
            let side = size * 0.435;
            let offset = (size - side) * 0.5;
            for (dx, dy, color) in [
                (-1., -1., tint(C::from_rgb(105, 198, 255), 0.)),
                (1., -1., tint(C::from_rgb(111, 240, 207), 0.38)),
                (-1., 1., tint(C::from_rgb(62, 144, 255), -0.34)),
                (1., 1., tint(C::from_rgb(45, 196, 209), -0.14)),
            ] {
                let tile = Rect::from_center_size(
                    center + egui::vec2(dx, dy) * offset,
                    egui::Vec2::splat(side),
                );
                p.rect_filled(tile, (side * 0.23).round() as u8, color);
            }
        }
        StartMark::Spark => {
            // Four quadratic arcs meet at the tips. A one-pixel transparent
            // rim keeps the concave silhouette smooth on fractional scale displays.
            let mut mesh = egui::Mesh::default();
            let blue = tint(C::from_rgb(69, 150, 255), -0.32);
            let mint = tint(C::from_rgb(117, 250, 208), 0.45);
            mesh.colored_vertex(center, blue.lerp_to_gamma(mint, 0.5));
            let steps = 12;
            let radius = size * 0.53;
            let feather = 1. / p.pixels_per_point();
            // End each arc at the next arc's start. A jump to the opposite
            // tip would draw the transparent rim through the middle.
            let tips = [Vec2::RIGHT, Vec2::DOWN, Vec2::LEFT, Vec2::UP];
            for i in 0..4 * steps {
                let quarter = (i / steps) as usize;
                let from = tips[quarter];
                let to = tips[(quarter + 1) % tips.len()];
                let t = (i % steps) as f32 / steps as f32;
                let v =
                    from * (1. - t).powi(2) + to * t.powi(2) + (from + to) * (0.32 * t * (1. - t));
                let color = blue.lerp_to_gamma(mint, 0.5 + (v.x - v.y) * 0.5);
                mesh.colored_vertex(center + v * (radius - feather * 0.5), color);
                mesh.colored_vertex(
                    center + v * (radius - feather * 0.5) + v.normalized() * feather,
                    C::TRANSPARENT,
                );
                let a = 1 + 2 * i;
                let b = 1 + 2 * ((i + 1) % (4 * steps));
                mesh.add_triangle(0, a, b);
                mesh.add_triangle(a, a + 1, b);
                mesh.add_triangle(b, a + 1, b + 1);
            }
            p.add(egui::Shape::mesh(mesh));
        }
        StartMark::Wiz => logo(
            p,
            Rect::from_center_size(center, egui::Vec2::splat(size * 1.22)),
        ),
    }
}

pub fn logo(p: &egui::Painter, r: Rect) {
    let pos = |x: f32, y: f32| {
        Pos2::new(
            r.left() + x * r.width() / 40.0,
            r.top() + y * r.height() / 40.0,
        )
    };
    for (points, c) in [
        (
            [(1., 8.), (9.8, 8.), (17.6, 32.), (9.2, 32.)],
            C::from_rgb(99, 165, 249),
        ),
        (
            [(9.2, 32.), (17.7, 8.), (25.1, 8.), (17.6, 32.)],
            C::from_rgb(143, 216, 255),
        ),
        (
            [(17.7, 8.), (25.1, 8.), (31., 32.), (23., 32.)],
            C::from_rgb(65, 155, 217),
        ),
        (
            [(23., 32.), (31.3, 8.), (39.6, 8.), (31., 32.)],
            C::from_rgb(115, 240, 208),
        ),
    ] {
        p.add(Shape::convex_polygon(
            points.iter().map(|&(x, y)| pos(x, y)).collect(),
            c,
            Stroke::NONE,
        ));
    }
}
pub use shellwiz::desktop_icon as icon;
pub const THEMES: [&str; 3] = ["Tide", "Dusk", "Glacier"];
pub const ACCENTS: [C; 3] = [
    C::from_rgb(96, 223, 204),
    C::from_rgb(237, 164, 188),
    C::from_rgb(145, 170, 255),
];
fn hue([r, g, b]: Rgb, theme: usize) -> Rgb {
    match theme {
        1 => [
            0.83 * g + 0.29 * r,
            0.46 * g + 0.4 * r,
            0.64 * b + 0.17 * g + 0.07 * r,
        ],
        2 => [
            0.48 * g + 0.45 * r,
            0.75 * b + 0.12 * r,
            0.65 * g + 0.62 * b,
        ],
        _ => [r, g, b],
    }
}
/// Parametric folded waves, in one of three sets of colors.
pub fn wallpaper(theme: usize) -> egui::ColorImage {
    crate::wallpapers::painting(2048, 1280, |color| hue(color, theme))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BarSize, StartMark};

    #[test]
    fn spark_outline_stays_on_the_perimeter_at_every_tip() {
        let ctx = egui::Context::default();
        let center = egui::pos2(32.5, 32.5);
        for (bar, scale) in [
            (BarSize::Compact, 1.0),
            (BarSize::Normal, 1.25),
            (BarSize::Large, 2.0),
        ] {
            ctx.set_pixels_per_point(scale);
            let size = bar.measures().start_mark;
            let rect = Rect::from_center_size(center, Vec2::splat(size));
            let output = ctx.run_ui(Default::default(), |ui| {
                start_mark(ui.painter(), rect, StartMark::Spark);
            });
            let mesh = output
                .shapes
                .iter()
                .find_map(|part| match &part.shape {
                    Shape::Mesh(mesh) => Some(mesh),
                    _ => None,
                })
                .expect("Spark mesh");
            let mut segments = 0;
            for [_, a, b] in mesh.triangles().filter(|tri| tri[0] == 0) {
                let a = mesh.vertices[a as usize].pos - center;
                let b = mesh.vertices[b as usize].pos - center;
                assert!(a.x * b.y > a.y * b.x, "reversed arc at {segments}");
                assert!((a - b).length() < size * 0.1, "rim crossed the Spark");
                segments += 1;
            }
            assert_eq!(segments, 4 * 12);
        }
    }
}
