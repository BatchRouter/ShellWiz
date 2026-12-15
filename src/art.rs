//! Original desktop artwork. The curves are pre-rendered once, then reused as a texture.
use eframe::egui::{self, Color32 as C, Pos2, Rect, Shape, Stroke};
use std::f32::consts::TAU;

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
            for i in 0..4 * steps {
                let dir = egui::Vec2::angled((i / steps) as f32 * TAU / 4.);
                let t = (i % steps) as f32 / steps as f32;
                let v = dir * (1. - t).powi(2)
                    + dir.rot90() * t.powi(2)
                    + (dir + dir.rot90()) * (0.32 * t * (1. - t));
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
type Rgb = [f32; 3];
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let k = t.clamp(0., 1.);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}
fn add(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + b[i] * t)
}
fn glow(x: f32) -> f32 {
    1. / (1. + x * x)
}
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn hue(col: Rgb, theme: usize) -> C {
    let [r, g, b] = col;
    let [r, g, b] = match theme {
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
    };
    C::from_rgb(r as u8, g as u8, b as u8)
}
/// Parametric folded waves. Compute in columns so all pixels on a curve
/// share its phase and tangent. Signed widths let a ribbon flip orientation.
pub fn wallpaper(theme: usize) -> egui::ColorImage {
    let (w, h) = (2048usize, 1280usize);
    let mut out = egui::ColorImage::filled([w, h], C::BLACK);
    for i in 0..w {
        let x = i as f32 / w as f32;
        let s = |t: f32| (TAU * t).sin();
        let lower = 0.93 - 0.64 * x + 0.138 * s(1.09 * x - 0.38);
        let upper = 0.64 - 0.63 * x + 0.167 * s(0.88 * x - 0.19);
        let front = 0.93 - 0.43 * x + 0.114 * s(1.31 * x - 0.195);
        let bend = 0.14 * s(x * 0.94 - 0.1) + 0.04;
        let left = smooth((x - 0.02) * 1.5);
        let curves = [
            (
                upper - 0.055,
                0.32 + bend,
                [45., 99., 198.],
                [30., 98., 185.],
                0.40,
                0.0,
            ),
            (
                upper,
                0.36 - bend,
                [45., 124., 221.],
                [68., 198., 211.],
                0.78,
                1.0,
            ),
            (
                lower + 0.043,
                0.37 - 0.19 * s(x * 1.14 + 0.18),
                [64., 118., 236.],
                [23., 222., 190.],
                0.97,
                1.0,
            ),
            (
                front,
                0.31 + 0.19 * s(x * 1.07 - 0.29),
                [33., 68., 146.],
                [37., 145., 208.],
                0.96,
                0.0,
            ),
        ];
        for j in 0..h {
            let y = j as f32 / h as f32;
            let mut c = [8., 14., 26.];
            c = add(
                c,
                [8., 32., 57.],
                glow((x - 0.72) * 3.1) * glow((y - 0.11) * 3.8),
            );
            c = add(
                c,
                [10., 18., 39.],
                glow((x - 0.14) * 4.3) * glow((y - 0.85) * 5.),
            );
            for (n, &(start, width, base, end, alpha, lines)) in curves.iter().enumerate() {
                let d = y - start;
                let v = d / width;
                let fade = (0.28 + 0.72 * left) * alpha;
                let tone = mix(base, end, smooth(x * 2.35 - 0.90 + 0.19 * n as f32));
                let light = (0.25 + 0.75 * glow((x - 0.70 + n as f32 * 0.037) * 4.3)) * fade;
                let face = (0.12 + 0.88 * glow(v * 4.4)) * light;
                let edge = (0.70 * glow(d * 600.) + 0.14 * glow(d * 67.)) * light;
                if d >= 0.0 {
                    let mut fill = add([6., 14., 30.], tone, face);
                    let silk =
                        (0.5 + 0.5 * (TAU * (v * 29. + 0.85 * s(x * 1.64) * v)).cos()).powi(12);
                    fill = add(
                        fill,
                        [70., 120., 160.],
                        silk * glow(v * 2.9) * lines * fade * 0.37,
                    );
                    c = mix(c, fill, alpha * (1.0 - smooth((v - 0.5) * 1.8)));
                }
                c = add(c, tone, edge);
                c = add(c, [92., 68., 44.], edge * 0.86);
            }
            let grain = (((i as u32).wrapping_mul(15731) ^ (j as u32).wrapping_mul(789221))
                .wrapping_mul(0x9E3779B9)
                >> 24) as f32
                / 255.0
                - 0.5;
            out.pixels[j * w + i] = hue(add(c, [1., 1., 1.], grain * 2.8), theme);
        }
    }
    out
}
