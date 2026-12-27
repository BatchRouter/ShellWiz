//! Silk: folded waves of light. The dark one with the first accent is the
//! painting that has been there from the start.
use super::paint::*;
use std::f32::consts::TAU;

struct Curve {
    start: f32,
    width: f32,
    base: Rgb,
    end: Rgb,
    alpha: f32,
    lines: f32,
}

/// Every pixel of a column shares the curves' places.
fn column(x: f32) -> [Curve; 4] {
    let s = |t: f32| (TAU * t).sin();
    let lower = 0.93 - 0.64 * x + 0.138 * s(1.09 * x - 0.38);
    let upper = 0.64 - 0.63 * x + 0.167 * s(0.88 * x - 0.19);
    let front = 0.93 - 0.43 * x + 0.114 * s(1.31 * x - 0.195);
    let bend = 0.14 * s(x * 0.94 - 0.1) + 0.04;
    let curve = |start, width, base, end, alpha, lines| Curve {
        start,
        width,
        base,
        end,
        alpha,
        lines,
    };
    [
        curve(
            upper - 0.055,
            0.32 + bend,
            [45., 99., 198.],
            [30., 98., 185.],
            0.40,
            0.0,
        ),
        curve(
            upper,
            0.36 - bend,
            [45., 124., 221.],
            [68., 198., 211.],
            0.78,
            1.0,
        ),
        curve(
            lower + 0.043,
            0.37 - 0.19 * s(x * 1.14 + 0.18),
            [64., 118., 236.],
            [23., 222., 190.],
            0.97,
            1.0,
        ),
        curve(
            front,
            0.31 + 0.19 * s(x * 1.07 - 0.29),
            [33., 68., 146.],
            [37., 145., 208.],
            0.96,
            0.0,
        ),
    ]
}

fn dark(x: f32, y: f32, curves: &[Curve; 4]) -> Rgb {
    let s = |t: f32| (TAU * t).sin();
    let left = smooth((x - 0.02) * 1.5);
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
    for (n, curve) in curves.iter().enumerate() {
        let d = y - curve.start;
        let v = d / curve.width;
        let fade = (0.28 + 0.72 * left) * curve.alpha;
        let tone = mix(
            curve.base,
            curve.end,
            smooth(x * 2.35 - 0.90 + 0.19 * n as f32),
        );
        let light = (0.25 + 0.75 * glow((x - 0.70 + n as f32 * 0.037) * 4.3)) * fade;
        let face = (0.12 + 0.88 * glow(v * 4.4)) * light;
        let edge = (0.70 * glow(d * 600.) + 0.14 * glow(d * 67.)) * light;
        if d >= 0.0 {
            let mut fill = add([6., 14., 30.], tone, face);
            let silk = (0.5 + 0.5 * (TAU * (v * 29. + 0.85 * s(x * 1.64) * v)).cos()).powi(12);
            fill = add(
                fill,
                [70., 120., 160.],
                silk * glow(v * 2.9) * curve.lines * fade * 0.37,
            );
            c = mix(c, fill, curve.alpha * (1.0 - smooth((v - 0.5) * 1.8)));
        }
        c = add(c, tone, edge);
        c = add(c, [92., 68., 44.], edge * 0.86);
    }
    c
}

/// Turns every color around the gray one by the angle that the accent is turned.
fn matrix((angle, strength): (f32, f32)) -> [Rgb; 3] {
    let (sin, cos) = angle.sin_cos();
    let (cos, sin) = (cos * strength, sin * strength);
    let third = 1. / 3.;
    let part = (1. - cos) * third;
    let off = sin * third.sqrt();
    [
        [cos + part, part - off, part + off],
        [part + off, cos + part, part - off],
        [part - off, part + off, cos + part],
    ]
}

/// The dark one with the first accent, each color passed through `color`.
pub fn painting(width: usize, height: usize, color: &(dyn Fn(Rgb) -> Rgb + Sync)) -> Vec<u8> {
    let columns: Vec<_> = (0..width)
        .map(|i| column(i as f32 / width as f32))
        .collect();
    fill(width, height, |i, j| {
        let (x, y) = (i as f32 / width as f32, j as f32 / height as f32);
        color(dark(x, y, &columns[i]))
    })
}

pub fn draw(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    let tones = Tones::new(tint);
    // By day the folds have hard edges between light and dark, which show their
    // steps. So a pixel near one is the middle of four.
    let (across, down) = (width * 2, height * 2);
    let columns: Vec<_> = (0..across)
        .map(|i| column(i as f32 / across as f32))
        .collect();
    let turn = (tint.accent != FIRST_ACCENT).then(|| matrix(tones.turned()));
    let ground = tones.tone(0.80, 0.05, 0.);
    let deep = tones.tone(0.52, 0.11, 8.);
    let shine = tones.tone(0.94, 0.03, -20.);
    let at = |i: usize, j: usize| {
        let (x, y) = (i as f32 / across as f32, j as f32 / down as f32);
        let mut c = dark(x, y, &columns[i]);
        if let Some(m) = turn {
            c = m.map(|row| (row[0] * c[0] + row[1] * c[1] + row[2] * c[2]).clamp(0., 255.));
        }
        if !tint.light {
            return c;
        }
        // By day the light of the dark one becomes the shade of the folds, and
        // only its brightest lines shine.
        let luma = 0.21 * c[0] + 0.72 * c[1] + 0.07 * c[2];
        let base = mix(ground, tones.tone(0.90, 0.035, -30.), x * 1.2 - y * 0.5);
        let mut c = mix(base, deep, smooth((luma - 14.) / 130.));
        c = mix(c, shine, smooth((luma - 120.) / 100.));
        mix(c, deep, (1. - step(0., 0.8, x)) * 0.22)
    };
    fill(width, height, |i, j| {
        let edge = |curve: &Curve| (j as f32 - curve.start * height as f32).abs() < 6.;
        if !tint.light || !columns[i * 2].iter().any(edge) {
            return at(i * 2, j * 2);
        }
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)];
        let sum = four.map(|(right, below)| at(i * 2 + right, j * 2 + below));
        let sum = sum
            .into_iter()
            .fold([0.; 3], |sum, part| add(sum, part, 1.));
        sum.map(|value| value * 0.25)
    })
}
