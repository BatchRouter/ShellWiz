//! The pictures of the sky: Aurora, Orbit and Rain.
use super::paint::*;

pub fn aurora(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    if tint.light {
        return haze(width, height, tint);
    }
    let t = Tones::new(tint);
    let (w, h) = (width as f32, height as f32);
    let unit = w.min(h);
    let top = t.tone(0.13, 0.035, 25.);
    let low = t.tone(0.24, 0.055, -10.);
    let hills = [t.tone(0.14, 0.03, 0.), t.tone(0.09, 0.02, 0.)];
    let star = t.tone(0.9, 0.02, 0.);
    // [where the foot is, how high it reaches, strength, seed]
    const CURTAINS: [[f32; 4]; 3] = [
        [0.50, 0.20, 0.55, 1.0],
        [0.66, 0.34, 0.95, 4.0],
        [0.75, 0.15, 0.50, 9.0],
    ];
    let colors = [
        (t.tone(0.66, 0.12, -30.), t.tone(0.48, 0.13, 55.)),
        (t.tone(0.84, 0.15, -65.), t.tone(0.52, 0.14, 40.)),
        (t.tone(0.70, 0.11, -45.), t.tone(0.45, 0.10, 20.)),
    ];
    // For every column: the foot, the reach and the strength of each curtain,
    // and the two lines of hills.
    let columns: Vec<([[f32; 3]; 3], [f32; 2])> = (0..width)
        .map(|i| {
            let x = (i as f32 + 0.5 - w) / h;
            let u = (i as f32 + 0.5) / w;
            let curtains = CURTAINS.map(|[foot, reach, strength, seed]| {
                let bend = wave(x, [0.070, 2.3, seed, 0.030, 5.9, seed * 2.]);
                let fold = noise(x * 3.1 + seed * 7., seed);
                let at = x * 17. + (x * 4. + seed).sin() * 1.8;
                let rays = 0.62 + 0.38 * noise(at + seed * 31., 0.5) * noise(at * 2.9, seed) * 2.;
                let dim = 0.2 + 0.8 * step(0.08, 0.6, u);
                [
                    foot + bend,
                    reach * (0.45 + 1.1 * fold),
                    strength * rays * dim * (0.45 + 0.75 * noise(x * 1.7 + seed, seed * 3.)),
                ]
            });
            let far =
                0.82 + wave(x, [0.022, 3.1, 0.5, 0.010, 8.3, 2.0]) + noise(x * 24., 2.) * 0.006;
            let near =
                0.90 + wave(x, [0.030, 1.9, 3.5, 0.008, 11.0, 0.7]) + noise(x * 40., 7.) * 0.004;
            (curtains, [far, near])
        })
        .collect();
    fill(width, height, |i, j| {
        let y = (j as f32 + 0.5) / h;
        let (curtains, ground) = &columns[i];
        let mut c = mix(top, low, smooth(y / 0.85));
        let (sx, sy) = (i as f32 + 0.5, j as f32 + 0.5);
        c = mix(c, star, stars(sx, sy, unit) * (1. - step(0.35, 0.65, y)));
        for ([foot, reach, strength], (near, far)) in curtains.iter().zip(colors) {
            let up = foot - y;
            let body = if up > 0. {
                (-up / reach).exp() * (0.72 + 0.28 * glow(up / 0.02))
            } else {
                glow(up / 0.012) * (up / 0.05).exp()
            };
            let color = mix(near, far, step(0., 1.3, up / reach));
            c = screen(c, color, body * strength);
        }
        for (line, color) in ground.iter().zip(hills) {
            c = mix(c, color, inside((line - y) * h));
        }
        c
    })
}

/// Sparse dots of different strength, never in rows.
fn stars(x: f32, y: f32, unit: f32) -> f32 {
    let cell = unit / 22.;
    let (i, j) = ((x / cell).floor() as i32, (y / cell).floor() as i32);
    if hash(i, j) > 0.22 {
        return 0.;
    }
    let cx = (i as f32 + 0.2 + 0.6 * hash(i + 57, j)) * cell;
    let cy = (j as f32 + 0.2 + 0.6 * hash(i, j + 91)) * cell;
    let r = (unit / 1500.).max(0.45) * (0.5 + hash(i + 3, j + 5));
    inside((x - cx).hypot(y - cy) - r) * (0.2 + 0.6 * hash(i + 11, j + 7))
}

/// The light one of Aurora: morning haze with faint bands.
fn haze(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    let t = Tones::new(tint);
    let (w, h) = (width as f32, height as f32);
    let top = t.tone(0.70, 0.075, 15.);
    let low = t.tone(0.93, 0.035, 120.);
    let bands = [
        t.tone(0.93, 0.05, -55.),
        t.tone(0.80, 0.075, 50.),
        t.tone(0.96, 0.04, 100.),
    ];
    let hills = [
        t.tone(0.78, 0.045, 10.),
        t.tone(0.67, 0.06, 0.),
        t.tone(0.55, 0.065, -5.),
    ];
    let columns: Vec<([f32; 3], [f32; 3])> = (0..width)
        .map(|i| {
            let x = (i as f32 + 0.5 - w) / h;
            let places = [
                0.28 + wave(x, [0.09, 1.7, 0.6, 0.03, 4.1, 2.0]),
                0.43 + wave(x, [0.08, 1.4, 2.9, 0.035, 3.3, 0.2]),
                0.56 + wave(x, [0.06, 2.0, 4.4, 0.02, 5.0, 1.0]),
            ];
            let ridges = [
                0.73 + wave(x, [0.040, 2.4, 0.2, 0.014, 6.7, 1.0]) + noise(x * 22., 1.) * 0.005,
                0.82 + wave(x, [0.045, 1.8, 2.3, 0.012, 7.9, 0.0]) + noise(x * 30., 4.) * 0.005,
                0.92 + wave(x, [0.040, 1.5, 4.1, 0.010, 9.0, 3.0]) + noise(x * 40., 8.) * 0.004,
            ];
            (places, ridges)
        })
        .collect();
    fill(width, height, |i, j| {
        let y = (j as f32 + 0.5) / h;
        let x = (i as f32 + 0.5 - w) / h;
        let (places, ridges) = &columns[i];
        let mut c = mix(top, low, smooth(y / 0.8));
        for (n, (place, color)) in places.iter().zip(bands).enumerate() {
            let away = (y - place) / (0.045 + 0.02 * n as f32);
            let wisp = 0.55 + 0.45 * noise(x * 2.4 + n as f32 * 9., y * 14.);
            c = mix(c, color, (-away * away).exp() * wisp * 0.8);
        }
        for (n, (line, color)) in ridges.iter().zip(hills).enumerate() {
            // Haze lies in the valleys between the ridges.
            let over = y - line;
            let ground = mix(color, low, step(0.0, 0.13, over) * (0.7 - 0.25 * n as f32));
            c = mix(c, ground, inside(-over * h));
        }
        c
    })
}

pub fn orbit(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    let t = Tones::new(tint);
    let light = tint.light;
    let (w, h) = (width as f32, height as f32);
    let unit = w.min(h);
    let pick = |dark: f32, day: f32| if light { day } else { dark };
    let far = t.tone(pick(0.12, 0.66), pick(0.03, 0.085), 10.);
    let near = t.tone(pick(0.19, 0.89), pick(0.05, 0.045), -20.);
    let night = t.tone(pick(0.10, 0.45), pick(0.03, 0.09), 25.);
    let day = t.tone(pick(0.36, 0.74), pick(0.08, 0.10), -5.);
    let cloud = t.tone(pick(0.50, 0.90), pick(0.045, 0.04), -40.);
    let air = t.tone(pick(0.80, 0.93), pick(0.12, 0.07), -25.);
    let white = t.tone(0.98, 0.02, -40.);
    let star = t.tone(0.92, 0.02, 0.);
    let r = w.max(h) * 0.60;
    let (cx, cy) = (w * 0.84, h + r * 0.58);
    fill(width, height, |i, j| {
        let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
        let (dx, dy) = (x - cx, y - cy);
        let distance = dx.hypot(dy);
        let edge = distance - r;
        let (nx, ny) = (dx / distance.max(1.), dy / distance.max(1.));
        // The sun stands above and to the left of the planet.
        let sun = step(-0.35, 1.0, -(nx * 0.62 + ny * 0.55) + 0.12);
        let mut c = mix(
            far,
            near,
            glow((x - w * 0.75).hypot(y - h * 0.35) / (unit * 0.7)),
        );
        if !light {
            c = mix(c, star, stars(x, y, unit) * step(0., r * 0.06, edge));
        }
        if edge > -1. {
            let thin = (-edge.max(0.) / (r * 0.010)).exp();
            let wide = (-edge.max(0.) / (r * 0.075)).exp();
            c = screen(c, air, sun * (0.75 * thin + 0.38 * wide));
        }
        let covered = inside(edge);
        if covered > 0. {
            let depth = (-edge / r).max(0.);
            // Weather in long soft bands that follow the curve of the planet.
            let around = dy.atan2(dx);
            let bend = noise(around * 4., depth * 6.) * 2.2;
            let weather = noise(around * 2.2 + bend, depth * 21. + bend * 2.)
                + noise(around * 5. + bend, depth * 55. + bend * 3.) * 0.45;
            let lit = sun * (1. - step(0.02, 0.55, depth) * 0.7);
            let mut ground = mix(night, day, lit);
            ground = mix(ground, cloud, step(0.55, 1.2, weather) * lit * 0.6);
            let rim = (-depth / 0.028).exp();
            ground = screen(ground, air, sun * rim * 0.7);
            ground = screen(ground, white, sun * sun * (-depth / 0.004).exp() * 0.8);
            c = mix(c, ground, covered);
        }
        c
    })
}

struct Drop {
    x: f32,
    top: f32,
    foot: f32,
    wide: f32,
    strength: f32,
}

pub fn rain(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    let t = Tones::new(tint);
    let light = tint.light;
    let (w, h) = (width as f32, height as f32);
    let unit = w.min(h);
    let pick = |dark: f32, day: f32| if light { day } else { dark };
    let top = t.tone(pick(0.21, 0.78), pick(0.035, 0.035), 0.);
    let low = t.tone(pick(0.12, 0.62), pick(0.03, 0.05), 25.);
    let mist = t.tone(pick(0.31, 0.88), pick(0.05, 0.025), -20.);
    let shine = t.tone(pick(0.78, 0.99), pick(0.05, 0.015), -20.);
    let shade = t.tone(pick(0.08, 0.50), 0.03, 10.);
    let lamps = [
        t.tone(pick(0.74, 0.95), 0.12, 0.),
        t.tone(pick(0.80, 0.97), 0.11, 170.),
        t.tone(pick(0.66, 0.89), 0.11, 55.),
    ];
    // Out of focus lights far behind the glass, to the right.
    let lights: Vec<([f32; 3], usize, f32)> = (0..17)
        .map(|n| {
            let x = w - unit * (0.04 + 0.85 * hash(n, 1) * hash(n, 4).sqrt());
            let y = h * (0.45 + 0.42 * hash(n, 2) - 0.1 * hash(n, 5));
            let r = unit * (0.018 + 0.055 * hash(n, 3) * hash(n, 3));
            ([x, y, r], n as usize % 3, 0.20 + 0.34 * hash(n, 6))
        })
        .collect();
    let count = (w / h * 46.).ceil() as i32;
    let drops: Vec<Drop> = (0..count)
        .map(|n| {
            let x = (n as f32 + hash(n, 11)) / count as f32 * w;
            let top = h * (hash(n, 12) * 1.15 - 0.3);
            let long = h * (0.12 + 0.45 * hash(n, 13));
            let wide = unit * (0.0016 + 0.0042 * hash(n, 14) * hash(n, 15));
            let dim = 0.35 + 0.65 * step(0.1, 0.55, x / w);
            Drop {
                x,
                top,
                foot: top + long,
                wide: wide.max(0.6),
                strength: (0.18 + 0.5 * hash(n, 16)) * dim,
            }
        })
        .collect();
    // The drops that can be seen in each column.
    let reach = unit * 0.022;
    let columns: Vec<Vec<usize>> = (0..width)
        .map(|i| {
            let near = |d: &(usize, &Drop)| (d.1.x - i as f32 - 0.5).abs() < reach + d.1.wide * 4.;
            drops.iter().enumerate().filter(near).map(|d| d.0).collect()
        })
        .collect();
    fill(width, height, |i, j| {
        let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
        let (u, v) = (x / w, y / h);
        let mut c = mix(top, low, smooth(v));
        let cloud = noise(x / (unit * 0.45), y / (unit * 0.3))
            * noise(x / (unit * 0.21) + 5., y / (unit * 0.6));
        c = mix(c, mist, cloud * (0.35 + 0.65 * u));
        for &([cx, cy, r], color, strength) in &lights {
            let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
            if dx < r * 2.6 && dy < r * 2.6 {
                let far = dx.hypot(dy) / r;
                let disc = 1. - step(0.82, 1.12, far);
                let round = disc * (0.72 + 0.28 * far * far)
                    + 0.3 * glow(far * 1.3) * (1. - step(1.8, 2.6, far));
                c = screen(c, lamps[color], round * strength);
            }
        }
        // Water that runs far out of focus, in long soft streaks.
        let lean = (noise(y / (unit * 0.5), 3.) - 0.5) * 0.35;
        let run = noise(x / (unit * 0.030) + lean, y / (unit * 0.75));
        let fine = noise(x / (unit * 0.011) + lean * 3., y / (unit * 0.42) + 9.);
        let streak = step(0.56, 0.95, run * 0.65 + fine * 0.35);
        c = screen(c, mist, streak * (0.20 + 0.22 * u) * pick(1., 0.8));
        for &n in &columns[i] {
            let d = &drops[n];
            let head = d.foot + d.wide * 5.;
            if y < d.top || y > head {
                continue;
            }
            let bend = (noise(n as f32 * 3.7, y / (h * 0.09)) - 0.5) * unit * 0.014;
            let off = x - d.x - bend;
            // The trail grows stronger down to the drop that leaves it.
            let along = step(d.top, d.foot, y);
            if y < d.foot {
                let thin = d.wide * (0.45 + 0.55 * along);
                let line = glow(off / thin);
                c = screen(c, shine, line * line * along * d.strength * 0.8);
            }
            let (ex, ey) = (off / (d.wide * 1.9), (y - d.foot) / (d.wide * 2.6));
            let far = ex.hypot(ey);
            if far < 1.3 {
                let body = 1. - step(0.75, 1.15, far);
                // A drop turns what is behind it upside down.
                let glint = step(-0.2, 0.9, ey);
                c = mix(c, shade, body * (1. - glint) * d.strength);
                c = screen(c, shine, body * glint * (d.strength + 0.2));
            }
        }
        c
    })
}
