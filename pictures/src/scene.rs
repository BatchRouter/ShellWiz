//! The ten pictures by name, and what every one of them gets afterwards.
use super::paint::*;
use super::{land, shapes, silk, sky};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    #[default]
    Silk,
    Dunes,
    Aurora,
    Paper,
    Lake,
    Contours,
    Glass,
    Orbit,
    Folds,
    Rain,
}

impl Kind {
    pub const ALL: [Self; 10] = [
        Self::Silk,
        Self::Dunes,
        Self::Aurora,
        Self::Paper,
        Self::Lake,
        Self::Contours,
        Self::Glass,
        Self::Orbit,
        Self::Folds,
        Self::Rain,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Silk => "Silk",
            Self::Dunes => "Dunes",
            Self::Aurora => "Aurora",
            Self::Paper => "Paper",
            Self::Lake => "Lake",
            Self::Contours => "Contours",
            Self::Glass => "Glass",
            Self::Orbit => "Orbit",
            Self::Folds => "Folds",
            Self::Rain => "Rain",
        }
    }

    /// As it is written in files. A name that is not known is Silk.
    pub fn read(name: &str) -> Self {
        let known = |kind: &Self| kind.name().eq_ignore_ascii_case(name);
        Self::ALL.into_iter().find(known).unwrap_or_default()
    }
}

/// The brightest that the left side may be, as sRGB brightness: where the icons
/// are, their white names have to stay readable.
pub const LEFT_DARK: f32 = 100.;
pub const LEFT_LIGHT: f32 = 184.;

/// Three bytes for each pixel, row by row.
pub fn render(kind: Kind, tint: Tint, width: usize, height: usize) -> Vec<u8> {
    let draw = match kind {
        Kind::Silk => silk::draw,
        Kind::Dunes => land::dunes,
        Kind::Aurora => sky::aurora,
        Kind::Paper => land::paper,
        Kind::Lake => land::lake,
        Kind::Contours => land::contours,
        Kind::Glass => shapes::glass,
        Kind::Orbit => sky::orbit,
        Kind::Folds => shapes::folds,
        Kind::Rain => sky::rain,
    };
    let mut pixels = draw(width, height, tint);
    // The painting from the start stays as it was, to the last pixel.
    let first = !tint.light && !tint.contrast && tint.accent == FIRST_ACCENT;
    if !(first && kind == Kind::Silk) {
        finish(&mut pixels, width, tint);
    }
    pixels
}

/// Holds the left side down, and makes all of it calmer in high contrast.
fn finish(pixels: &mut [u8], width: usize, tint: Tint) {
    if width == 0 {
        return;
    }
    let most = if tint.light { LEFT_LIGHT } else { LEFT_DARK };
    let knee = most * 0.74;
    // Lets go over a long way, so that no edge shows where it ends.
    let from = if tint.light { 0.08 } else { 0.2 };
    let holds: Vec<f32> = (0..width)
        .map(|i| 1. - step(from, 0.74, i as f32 / width as f32))
        .collect();
    let tones = Tones::new(tint);
    let ground = if tint.light {
        tones.tone(0.80, 0.04, 0.)
    } else {
        tones.tone(0.14, 0.02, 0.)
    };
    // What a bright pixel is mixed with: the accent, so that it does not turn gray.
    let under = tones.tone(if tint.light { 0.64 } else { 0.30 }, 0.085, 0.);
    let below = luma(under);
    for row in pixels.chunks_exact_mut(width * 3) {
        for (pixel, hold) in row.as_chunks_mut::<3>().0.iter_mut().zip(&holds) {
            let mut c: Rgb = std::array::from_fn(|k| f32::from(pixel[k]));
            if tint.contrast {
                c = mix(c, ground, 0.45);
            }
            let bright = luma(c);
            if bright > knee && *hold > 0. {
                // Bends over towards the limit instead of cutting at it.
                let room = most - knee;
                let held = knee + room * (1. - (-(bright - knee) / room).exp());
                c = mix(c, under, hold * (bright - held) / (bright - below).max(1.));
            } else if !tint.contrast {
                continue;
            }
            for (to, from) in pixel.iter_mut().zip(c) {
                *to = from.round() as u8;
            }
        }
    }
}

/// How bright the eye finds an sRGB color, on the same scale.
pub fn luma(c: Rgb) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
