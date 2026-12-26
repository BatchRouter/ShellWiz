//! What every picture of ours is made of. Nothing here needs a screen, so a
//! picture is a pure function of its size, the accent and the look.
use std::f32::consts::{PI, TAU};

/// Colors are sRGB from 0 to 255 while a picture is mixed.
pub type Rgb = [f32; 3];

/// The accent that the pictures were drawn with first.
pub const FIRST_ACCENT: [u8; 3] = [0x82, 0xc9, 0xff];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tint {
    pub accent: [u8; 3],
    pub light: bool,
    pub contrast: bool,
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let k = t.clamp(0., 1.);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}
pub fn add(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + b[i] * t)
}
/// Lays light over what is there, without ever going past white.
pub fn screen(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let k = t.clamp(0., 1.);
    std::array::from_fn(|i| a[i] + (255. - a[i]) * (b[i] / 255.) * k)
}
pub fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
/// 0 before `from`, 1 after `to`.
pub fn step(from: f32, to: f32, x: f32) -> f32 {
    smooth((x - from) / (to - from))
}
pub fn glow(x: f32) -> f32 {
    1. / (1. + x * x)
}
/// How much of a pixel lies inside, from its distance to the edge in pixels.
pub fn inside(distance: f32) -> f32 {
    (0.5 - distance).clamp(0., 1.)
}

/// The same number from 0 to 1 for the same place, on every computer.
pub fn hash(x: i32, y: i32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841));
    n = (n ^ (n >> 13)).wrapping_mul(0x9E37_79B9);
    ((n ^ (n >> 16)) >> 8) as f32 / 16_777_216.
}

/// Soft random hills, from 0 to 1, one for each step of 1.
pub fn noise(x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (i, j) = (fx as i32, fy as i32);
    let fade = |t: f32| t * t * t * (t * (t * 6. - 15.) + 10.);
    let (tx, ty) = (fade(x - fx), fade(y - fy));
    let top = hash(i, j) + (hash(i + 1, j) - hash(i, j)) * tx;
    let low = hash(i, j + 1) + (hash(i + 1, j + 1) - hash(i, j + 1)) * tx;
    top + (low - top) * ty
}

/// A smooth line: two waves over each other.
pub fn wave(x: f32, [a, f, p, b, g, q]: [f32; 6]) -> f32 {
    a * (x * f + p).sin() + b * (x * g + q).sin()
}

/// The colors of one picture, made around the accent. They are chosen by how
/// light the eye sees them, so that every accent gives an equally calm picture.
#[derive(Clone, Copy)]
pub struct Tones {
    hue: f32,
    strength: f32,
}

impl Tones {
    pub fn new(tint: Tint) -> Self {
        let [_, a, b] = oklab(tint.accent);
        let chroma = a.hypot(b);
        Self {
            hue: b.atan2(a),
            // A gray accent gives a gray picture.
            strength: (chroma / 0.1).min(1.15),
        }
    }

    /// `lightness` from 0 to 1, `chroma` up to about 0.15, `turn` in degrees
    /// away from the hue of the accent.
    pub fn tone(&self, lightness: f32, chroma: f32, turn: f32) -> Rgb {
        let hue = self.hue + turn * PI / 180.;
        let c = chroma * self.strength;
        from_oklab([lightness, c * (hue % TAU).cos(), c * (hue % TAU).sin()])
    }

    /// A color of a hue that the accent does not move, such as the warm one of
    /// an evening. A gray accent still makes it gray.
    pub fn fixed(&self, lightness: f32, chroma: f32, degrees: f32) -> Rgb {
        let own = Self { hue: 0., ..*self };
        own.tone(lightness, chroma, degrees)
    }

    /// How far the accent is turned from the first one, in radians.
    pub fn turned(&self) -> (f32, f32) {
        let first = Self::new(Tint {
            accent: FIRST_ACCENT,
            light: false,
            contrast: false,
        });
        (self.hue - first.hue, self.strength / first.strength)
    }
}

fn linear(value: u8) -> f32 {
    let v = f32::from(value) / 255.;
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn oklab(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(linear);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_oklab([lightness, a, b]: [f32; 3]) -> Rgb {
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
    .map(|v| {
        let v = v.clamp(0., 1.);
        255. * if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    })
}

/// The fine grain that keeps slow changes of color from showing as steps.
pub fn grain(i: usize, j: usize) -> f32 {
    let n = (i as u32).wrapping_mul(15731) ^ (j as u32).wrapping_mul(789_221);
    (n.wrapping_mul(0x9E37_79B9) >> 24) as f32 / 255. - 0.5
}

/// Fills `width * height` pixels of three bytes, the rows shared out over the
/// cores. `shade` is asked for the middle of each pixel.
pub fn fill(width: usize, height: usize, shade: impl Fn(usize, usize) -> Rgb + Sync) -> Vec<u8> {
    let mut out = vec![0; width * height * 3];
    if out.is_empty() {
        return out;
    }
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    // Small ones are done sooner than the threads are started.
    let cores = if width * height < 100_000 { 1 } else { cores };
    // Many thin bands, because some parts of a picture take longer than others.
    let band = height.div_ceil(cores * 8).max(1);
    let bands = std::sync::Mutex::new(out.chunks_mut(width * 3 * band).enumerate());
    let work = || {
        loop {
            let next = bands.lock().map(|mut bands| bands.next());
            let Ok(Some((at, rows))) = next else { break };
            for (row, pixels) in rows.chunks_mut(width * 3).enumerate() {
                let j = at * band + row;
                for (i, pixel) in pixels.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    let color = shade(i, j);
                    let grain = grain(i, j) * 2.8;
                    for (to, from) in pixel.iter_mut().zip(color) {
                        *to = (from + grain) as u8;
                    }
                }
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..cores {
            scope.spawn(work);
        }
        work();
    });
    out
}
