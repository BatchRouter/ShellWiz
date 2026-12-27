//! The pictures of flat shapes: Glass and Folds.
use super::paint::*;

pub fn glass(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    let t = Tones::new(tint);
    let light = tint.light;
    let (w, h) = (width as f32, height as f32);
    let unit = (w * h).sqrt() * 0.75;
    let pick = |dark: f32, day: f32| if light { day } else { dark };
    let top = t.tone(pick(0.15, 0.76), pick(0.03, 0.05), 15.);
    let low = t.tone(pick(0.21, 0.88), pick(0.05, 0.035), -20.);
    let shade = t.tone(pick(0.06, 0.45), 0.04, 20.);
    let rim = t.tone(pick(0.88, 0.995), pick(0.06, 0.01), -20.);
    // [x and y as parts of the screen, radius, turn of the color]
    const PANES: [[f32; 4]; 4] = [
        [0.93, 0.04, 0.38, 55.],
        [0.54, 0.34, 0.46, -35.],
        [0.80, 0.72, 0.54, 10.],
        [0.36, 0.98, 0.42, 35.],
    ];
    let panes = PANES.map(|[x, y, r, turn]| {
        let face = t.tone(pick(0.55, 0.80), pick(0.11, 0.09), turn);
        let core = t.tone(pick(0.34, 0.62), pick(0.09, 0.11), turn + 25.);
        ([x * w, y * h, r * unit], face, core)
    });
    let line = (unit / 1100.).max(0.6);
    fill(width, height, |i, j| {
        let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
        let mut c = mix(top, low, (x / w * 0.5 + y / h * 0.6) - 0.1);
        let distance = panes.map(|([cx, cy, r], ..)| (x - cx).hypot(y - cy) - r);
        for (n, &([cx, cy, r], face, core)) in panes.iter().enumerate() {
            let edge = distance[n];
            // A shadow below and to the right of the pane.
            let cast = (x - cx - r * 0.05).hypot(y - cy - r * 0.08) - r;
            if edge > 0. {
                let soft = 1. - step(-r * 0.04, r * 0.16, cast);
                c = mix(c, shade, soft * pick(0.45, 0.22));
            }
            let covered = inside(edge);
            if covered > 0. {
                // Light falls from above and to the left.
                let across = ((x - cx) * 0.6 + (y - cy) * 0.8) / r * 0.5 + 0.5;
                let color = mix(face, core, smooth(across));
                c = mix(c, color, covered * (0.38 - 0.16 * smooth(across)));
                let in_other = (0..4).filter(|&m| m != n).fold(0.0_f32, |most, m| {
                    most.max(1. - step(-r * 0.02, r * 0.02, distance[m]))
                });
                let lit = 1. - step(0.1, 0.9, across);
                let bright = 0.10 + 0.22 * lit + 0.55 * in_other;
                c = screen(c, rim, inside((edge + line).abs() - line) * bright);
                c = screen(
                    c,
                    rim,
                    (edge / (r * 0.035)).exp() * covered * (0.05 + 0.1 * in_other),
                );
            }
        }
        c
    })
}

struct Triangle {
    /// For each side: what to multiply x and y with, and what to add, for the
    /// distance in pixels, positive inside.
    sides: [[f32; 3]; 3],
    color: Rgb,
    slope: [f32; 3],
    rows: [f32; 2],
    columns: [f32; 2],
}

pub fn folds(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    let t = Tones::new(tint);
    let light = tint.light;
    let (w, h) = (width as f32, height as f32);
    let cell = w.max(h) / 4.2;
    let (across, down) = ((w / cell).ceil() as i32, (h / cell).ceil() as i32);
    // A corner of the sheet: where it is and how high it stands.
    let corner = |i: i32, j: i32| {
        let shift = |k: i32| (hash(i * 7 + k, j * 13 + 3) - 0.5) * 0.66;
        [
            (i as f32 + shift(1)) * cell,
            (j as f32 + shift(2)) * cell,
            hash(i * 3 + 40, j * 5 + 9) * cell * 0.34,
        ]
    };
    let toward = {
        let v: [f32; 3] = [-0.52, -0.62, 0.59];
        let long = v.iter().map(|v| v * v).sum::<f32>().sqrt();
        v.map(|v| v / long)
    };
    let mut all = Vec::new();
    for j in -1..=down {
        for i in -1..=across {
            let [a, b] = [corner(i, j), corner(i + 1, j)];
            let [c, d] = [corner(i, j + 1), corner(i + 1, j + 1)];
            let pair = if hash(i + 100, j + 200) < 0.5 {
                [[a, b, c], [b, d, c]]
            } else {
                [[a, b, d], [a, d, c]]
            };
            for [p, q, r] in pair {
                let one: [f32; 3] = std::array::from_fn(|k| q[k] - p[k]);
                let two: [f32; 3] = std::array::from_fn(|k| r[k] - p[k]);
                let normal = [
                    one[1] * two[2] - one[2] * two[1],
                    one[2] * two[0] - one[0] * two[2],
                    one[0] * two[1] - one[1] * two[0],
                ];
                let long = normal.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-3);
                let lit = (0..3).map(|k| normal[k] / long * toward[k]).sum::<f32>() - toward[2];
                let (base, gain) = if light { (0.79, 0.30) } else { (0.27, 0.34) };
                let color = t.tone(
                    (base + lit * gain).clamp(base - 0.13, base + 0.17),
                    if light { 0.065 } else { 0.06 },
                    0.,
                );
                let sides = [[p, q], [q, r], [r, p]].map(|[from, to]| {
                    let (x, y) = (to[0] - from[0], to[1] - from[1]);
                    let long = x.hypot(y).max(1e-3);
                    [-y / long, x / long, (y * from[0] - x * from[1]) / long]
                });
                let span =
                    |k: usize| [p[k].min(q[k]).min(r[k]) - 1., p[k].max(q[k]).max(r[k]) + 1.];
                // Each sheet bends a little, so that no face is one flat color.
                let slope = [
                    -normal[0] / long / cell,
                    -normal[1] / long / cell,
                    (normal[0] * (p[0] + q[0] + r[0]) + normal[1] * (p[1] + q[1] + r[1]))
                        / 3.
                        / long
                        / cell,
                ];
                all.push(Triangle {
                    sides,
                    color,
                    slope,
                    rows: span(1),
                    columns: span(0),
                });
            }
        }
    }
    let rows: Vec<Vec<usize>> = (0..height)
        .map(|j| {
            let y = j as f32 + 0.5;
            (0..all.len())
                .filter(|&n| all[n].rows[0] <= y && y <= all[n].rows[1])
                .collect()
        })
        .collect();
    let paper = t.tone(if light { 0.95 } else { 0.55 }, 0.04, 0.);
    let deep = t.tone(if light { 0.55 } else { 0.10 }, 0.05, 0.);
    fill(width, height, |i, j| {
        let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
        let mut sum = [0.; 3];
        let mut weight = 0.;
        for &n in &rows[j] {
            let tri = &all[n];
            if x < tri.columns[0] || x > tri.columns[1] {
                continue;
            }
            let near = tri
                .sides
                .iter()
                .map(|[a, b, c]| a * x + b * y + c)
                .fold(f32::MAX, f32::min);
            let covered = (near + 0.5).clamp(0., 1.);
            if covered > 0. {
                let bend = tri.slope[0] * x + tri.slope[1] * y + tri.slope[2];
                let mut color = mix(tri.color, paper, bend * 0.16);
                color = mix(color, deep, -bend * 0.16);
                // A faint shine along the crease.
                color = mix(color, paper, glow(near / (cell * 0.008)) * 0.07);
                sum = add(sum, color, covered);
                weight += covered;
            }
        }
        let c = sum.map(|v| v / f32::max(weight, 1e-3));
        // Darker towards the lower right, away from the light.
        let away = (x / w + y / h) * 0.5;
        mix(
            mix(c, deep, (away - 0.35) * 0.35),
            paper,
            (0.35 - away) * 0.12,
        )
    })
}
