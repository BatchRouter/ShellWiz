//! The pictures of a landscape: Dunes, Paper, Lake and Contours.
use super::paint::*;
use std::f32::consts::PI;

pub fn dunes(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    let t = Tones::new(tint);
    let light = tint.light;
    let h = height as f32;
    let pick = |dark: f32, day: f32| if light { day } else { dark };
    let sky_top = t.tone(pick(0.17, 0.74), pick(0.035, 0.075), 0.);
    let sky_low = t.tone(pick(0.36, 0.91), pick(0.06, 0.045), -18.);
    let sun = t.tone(pick(0.92, 0.99), 0.03, -40.);
    // Lit and shaded side of each ridge, the far ones close to the sky.
    let ridges: [(Rgb, Rgb); 6] = std::array::from_fn(|i| {
        let near = i as f32 / 5.;
        let turn = -22. + 30. * near;
        let lit = t.tone(
            pick(0.43 - 0.14 * near, 0.86 - 0.19 * near),
            pick(0.065, 0.07 + 0.04 * near),
            turn - 8.,
        );
        let shade = t.tone(
            pick(0.25 - 0.13 * near, 0.69 - 0.26 * near),
            pick(0.05, 0.06 + 0.05 * near),
            turn + 14.,
        );
        (
            mix(lit, sky_low, 0.5 - near * 0.7),
            mix(shade, sky_low, 0.5 - near * 0.7),
        )
    });
    // [base, height, waves for each height of the screen, where it starts]
    const SHAPES: [[f32; 4]; 6] = [
        [0.50, 0.050, 2.9, 0.4],
        [0.56, 0.075, 2.3, 2.1],
        [0.63, 0.095, 1.8, 0.9],
        [0.72, 0.120, 1.5, 2.6],
        [0.82, 0.130, 1.2, 1.4],
        [0.96, 0.150, 1.0, 0.2],
    ];
    let crest = |i: usize, x: f32| {
        let [base, amp, f, p] = SHAPES[i];
        let phase = x * f + p;
        // Round in the trough, and only a little rounded on the crest.
        let ridge = (phase.sin().powi(2) + 0.0015).sqrt();
        base + amp * (ridge - 0.62) + 0.012 * (x * f * 2.7 + p * 3.).sin()
    };
    let columns: Vec<[f32; 6]> = (0..width)
        .map(|i| {
            let x = (i as f32 + 0.5 - width as f32) / h;
            std::array::from_fn(|r| crest(r, x))
        })
        .collect();
    fill(width, height, |i, j| {
        let (x, y) = ((i as f32 + 0.5 - width as f32) / h, (j as f32 + 0.5) / h);
        let mut c = mix(sky_top, sky_low, smooth(y / 0.56));
        // Far to the right, also on an upright display.
        let dx = x + (0.2 * width as f32 / h).min(0.34);
        let far = (dx * dx + (y - 0.2) * (y - 0.2)).sqrt();
        c = mix(c, sun, inside((far - 0.05) * h) * pick(0.9, 1.));
        c = screen(c, sun, pick(0.20, 0.3) * glow(far * 9.));
        for r in 0..6 {
            let over = y - columns[i][r];
            let covered = inside(-over * h);
            if covered <= 0. {
                continue;
            }
            let [_, _, f, p] = SHAPES[r];
            // The line between light and shade runs down and to the side.
            let slant = over.max(0.);
            // It leaves the top steeply and then runs out to the side.
            let phase = x * f + p - f * (slant * 0.9 + slant * slant * 9.);
            let turn = (phase / PI).rem_euclid(1.);
            let edge = turn.min(1. - turn) * PI / f * h * 0.6;
            let mut lit = 1. - step(0.12, 0.66, turn);
            if edge < 1. {
                lit = 0.5 + if turn < 0.5 { 0.5 } else { -0.5 } * edge;
            }
            let (bright, shade) = ridges[r];
            let mut ground = mix(shade, bright, lit);
            // Mist lies at the foot of the far ones.
            let mist = (1. - r as f32 / 5.) * 0.55;
            ground = mix(ground, sky_low, step(0.02, 0.2, over) * mist);
            // The light catches the top of the crest.
            let catch = lit * (1. - step(0., 0.012, over)) * pick(0.22, 0.4);
            ground = mix(ground, sun, catch * (1. - r as f32 / 8.));
            c = mix(c, ground, covered);
        }
        c
    })
}

pub fn paper(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    let t = Tones::new(tint);
    let light = tint.light;
    let h = height as f32;
    let pick = |dark: f32, day: f32| if light { day } else { dark };
    let sheets: [Rgb; 7] = std::array::from_fn(|i| {
        let near = i as f32 / 6.;
        t.tone(
            pick(0.46 - 0.30 * near, 0.93 - 0.40 * near),
            pick(0.055 + 0.01 * near, 0.035 + 0.085 * near),
            -25. + 50. * near,
        )
    });
    const EDGES: [[f32; 7]; 6] = [
        [0.36, 0.070, 2.2, 0.3, 0.020, 5.3, 1.0],
        [0.47, 0.065, 2.7, 3.6, 0.024, 6.1, 4.0],
        [0.57, 0.085, 1.9, 1.7, 0.018, 4.7, 2.2],
        [0.69, 0.060, 2.5, 5.2, 0.028, 4.1, 0.4],
        [0.80, 0.075, 1.6, 2.9, 0.020, 5.6, 5.1],
        [0.93, 0.065, 2.1, 0.9, 0.022, 3.8, 3.3],
    ];
    let columns: Vec<[[f32; 2]; 6]> = (0..width)
        .map(|i| {
            std::array::from_fn(|l| {
                let [base, a, f, p, b, g, q] = EDGES[l];
                let x = (i as f32 + 0.5 - width as f32 * 0.5) / h;
                let at = |x: f32| base + wave(x, [a, f, p, b, g, q]);
                // The edge, and where its shadow begins: light from the left.
                [at(x), at(x - 0.035)]
            })
        })
        .collect();
    let deep = t.tone(pick(0.07, 0.30), pick(0.03, 0.09), 20.);
    fill(width, height, |i, j| {
        let (u, y) = ((i as f32 + 0.5) / width as f32, (j as f32 + 0.5) / h);
        let edges = &columns[i];
        // The nearest sheet that covers this pixel.
        let mut c = mix(sheets[0], sheets[1], (1. - y / 0.4) * -0.2 + (1. - u) * 0.5);
        let shadow = |c: Rgb, next: usize| {
            let Some([_, cast]) = edges.get(next) else {
                return c;
            };
            let above = (cast - 0.012 - y).max(0.);
            let dark = (1. - above / 0.075).max(0.);
            mix(c, deep, dark * dark * pick(0.55, 0.34))
        };
        c = shadow(c, 0);
        for l in 0..6 {
            let over = y - edges[l][0];
            let covered = inside(-over * h);
            if covered > 0. {
                // Paper is a little lighter along its cut edge.
                let mut sheet = mix(sheets[l + 1], sheets[l], (1. - over / 0.2).max(0.) * 0.22);
                sheet = shadow(sheet, l + 1);
                c = mix(c, sheet, covered);
            }
        }
        let tooth = noise(i as f32 / h * 420., y * 420.) - 0.5;
        add(c, [1., 1., 1.], tooth * 3.)
    })
}

pub fn lake(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    let t = Tones::new(tint);
    let light = tint.light;
    let (w, h) = (width as f32, height as f32);
    let unit = w.min(h);
    let pick = |dark: f32, day: f32| if light { day } else { dark };
    let top = t.tone(pick(0.16, 0.66), pick(0.045, 0.085), 12.);
    let middle = t.tone(pick(0.31, 0.79), pick(0.07, 0.065), 30.);
    // The evening is warm with every accent.
    let low = t.fixed(pick(0.58, 0.93), pick(0.09, 0.05), 8.);
    let orb = t.fixed(pick(0.95, 0.995), pick(0.03, 0.025), 50.);
    let halo = t.fixed(pick(0.70, 0.95), 0.08, 30.);
    let shore = [
        t.tone(pick(0.25, 0.66), pick(0.05, 0.065), 15.),
        t.tone(pick(0.14, 0.50), pick(0.035, 0.08), 0.),
    ];
    let water = t.tone(pick(0.11, 0.52), pick(0.035, 0.075), 0.);
    let level = h * 0.62;
    let (cx, cy, r) = (w * 0.68, level - unit * 0.17, unit * 0.072);
    let sky = |x: f32, y: f32| {
        let up = ((level - y) / level).clamp(0., 1.);
        let mut c = mix(middle, top, step(0.22, 0.95, up));
        let near = glow((x - cx) / (w * 0.42));
        c = mix(c, low, (1. - step(0., 0.36, up)) * (0.35 + 0.65 * near));
        let far = (x - cx).hypot(y - cy);
        c = screen(c, halo, 0.42 * glow(far / (r * 2.4)));
        // A few long thin clouds.
        let band = noise(x / (unit * 0.55), y / (unit * 0.032));
        let cloud = step(0.62, 0.9, band) * step(0.05, 0.2, up) * (1. - step(0.3, 0.6, up));
        mix(c, halo, cloud * pick(0.22, 0.4))
    };
    // How high the two shores stand over the water, in pixels.
    let columns: Vec<[f32; 2]> = (0..width)
        .map(|i| {
            let x = (i as f32 + 0.5 - w) / unit;
            let u = (i as f32 + 0.5) / w;
            let rough = |s: f32| noise(x * 26. * s, s) * 0.006 + noise(x * 90., s) * 0.002;
            let far = 0.030 + wave(x, [0.022, 2.9, 1.0, 0.012, 7.3, 0.4]) + rough(1.);
            let left = 1. - step(0.05, 0.56, u);
            let near = left * (0.085 + wave(x, [0.02, 4.1, 2.0, 0.01, 9.7, 1.1]) + rough(3.));
            [far.max(0.) * unit, near.max(0.) * unit]
        })
        .collect();
    fill(width, height, |i, j| {
        let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
        let heights = columns[i];
        if y < level {
            let mut c = sky(x, y);
            let far = (x - cx).hypot(y - cy);
            c = mix(c, orb, inside(far - r));
            for (land, color) in heights.into_iter().zip(shore) {
                c = mix(c, color, inside(level - y - land));
            }
            return c;
        }
        let deep = (y - level) / (h - level);
        // Still water: the ripples grow towards the person who looks.
        let swell = noise(
            x / (unit * (0.05 + 0.2 * deep)),
            y / (unit * (0.004 + 0.02 * deep)),
        );
        let shift = (swell - 0.5) * unit * (0.004 + 0.05 * deep);
        let mirrored = level - (y - level) * 0.85;
        let mut c = mix(sky(x + shift, mirrored.max(0.)), water, 0.30 + 0.45 * deep);
        let at = (i as isize + shift as isize).clamp(0, width as isize - 1) as usize;
        for (land, color) in columns[at].into_iter().zip(shore) {
            let cover = inside((y - level) - land * 0.85);
            c = mix(c, mix(color, water, 0.35), cover);
        }
        // The broken reflection, in strokes that lie flat on the water.
        let wide = r * (0.85 + 1.7 * deep);
        let stroke = noise(
            (x + shift * 3.) / (r * (0.5 + 1.4 * deep)),
            y / (unit * (0.0035 + 0.012 * deep)),
        );
        let column = 1. - step(0.45, 1.0, (x + shift * 2. - cx).abs() / wide);
        let shine = step(0.40, 0.68, stroke) * column * (1. - 0.75 * deep);
        c = mix(c, orb, shine * 0.9);
        c = screen(c, halo, column * 0.12 * (1. - deep));
        // A thin line of light where the water begins.
        screen(c, low, 0.35 * inside((y - level) - unit / 700.))
    })
}

pub fn contours(width: usize, height: usize, tint: Tint) -> Vec<u8> {
    let t = Tones::new(tint);
    let light = tint.light;
    let (w, h) = (width as f32, height as f32);
    let unit = w.min(h);
    let pick = |dark: f32, day: f32| if light { day } else { dark };
    let ground = t.tone(pick(0.17, 0.80), pick(0.028, 0.04), 0.);
    let lift = t.tone(pick(0.23, 0.90), pick(0.045, 0.035), -15.);
    let line = t.tone(pick(0.74, 0.48), pick(0.09, 0.11), -10.);
    const LEVELS: f32 = 17.;
    // Towards the left the land is stretched, so the lines stand further apart.
    let land = |x: f32, y: f32| {
        let u = x / w;
        let across = (u * u * 0.42 + u * 0.22) * w / unit;
        let down = y / unit * (0.55 + 0.45 * u);
        let (bx, by) = (
            noise(across * 1.3 + 7., down * 1.3),
            noise(across * 1.3, down * 1.3 + 9.),
        );
        noise(across * 1.55 + bx * 0.9 + 3.1, down * 1.55 + by * 0.9 + 1.7)
            + noise(across * 3.3 + 11., down * 3.3 + 5.) * 0.22
    };
    let half = (unit / 1400.).max(0.5);
    fill(width, height, |i, j| {
        let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
        let value = land(x, y);
        let slope = (land(x + 1., y) - value).hypot(land(x, y + 1.) - value) * LEVELS;
        let at = value * LEVELS;
        let away = (at - at.round()).abs() / slope.max(1e-6);
        let main = (at.round() as i32).rem_euclid(5) == 0;
        let wide = if main { half * 1.5 } else { half };
        let cover = inside(away - wide) * (1. - step(0.25, 0.6, slope));
        let u = x / w;
        let glow_at = glow(((x - w * 0.74) / unit).hypot((y - h * 0.3) / unit) * 1.6);
        let c = mix(ground, lift, glow_at);
        let strength = (0.16 + 0.5 * step(0.05, 0.75, u)) * if main { 1.45 } else { 1. };
        mix(c, line, cover * strength)
    })
}
