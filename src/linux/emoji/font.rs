//! Reads the pictures out of the color emoji font of the system, away from
//! the drawing.

#[path = "ligatures.rs"]
mod ligatures;

use eframe::egui::{self, ColorImage};
use ligatures::Ligatures;
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    bitmap::{BitmapData, BitmapStrikes},
    instance::Size,
};
use std::{
    collections::{HashMap, HashSet},
    process::Command,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

pub enum Reply {
    /// The signs that have a picture. None without a usable font.
    Drawable(Option<HashSet<&'static str>>),
    Picture(&'static str, ColorImage),
    /// A font of the system for the signs that our own has no glyph for.
    Letters(Vec<u8>, u32),
}

pub struct Pictures {
    ask: Sender<(&'static str, usize)>,
    told: Receiver<Reply>,
}

impl Pictures {
    pub fn start(ctx: egui::Context) -> Self {
        let (ask, asked) = mpsc::channel();
        let (tell, told) = mpsc::channel();
        thread::spawn(move || work(&ctx, &asked, &tell));
        Self { ask, told }
    }

    pub fn ask(&self, sign: &'static str, cell: usize) {
        // Nobody is left to draw it when this fails.
        let _ = self.ask.send((sign, cell));
    }

    pub fn next(&self) -> Option<Reply> {
        self.told.try_recv().ok()
    }
}

/// What fontconfig would draw emoji with.
fn find(wanted: &str) -> Option<(Vec<u8>, u32)> {
    let found = Command::new("fc-match")
        .args(["--format=%{index}\n%{file}", wanted])
        .output()
        .ok()?;
    let found = String::from_utf8(found.stdout).ok()?;
    let (index, file) = found.split_once('\n')?;
    Some((std::fs::read(file).ok()?, index.parse().ok()?))
}

fn work(ctx: &egui::Context, asked: &Receiver<(&'static str, usize)>, tell: &Sender<Reply>) {
    if let Some((data, index)) = find(":charset=21d2 2154 2208")
        && tell.send(Reply::Letters(data, index)).is_err()
    {
        return;
    }
    let data = find("emoji:color=true");
    let font = data
        .as_ref()
        .and_then(|(data, index)| FontRef::from_index(data, *index).ok());
    let glyphs = font.as_ref().map(glyphs).unwrap_or_default();
    let drawable = (!glyphs.is_empty()).then(|| glyphs.keys().copied().collect());
    if tell.send(Reply::Drawable(drawable)).is_err() {
        return;
    }
    ctx.request_repaint();
    let Some(font) = font else {
        return;
    };
    let strikes = BitmapStrikes::new(&font);
    for (sign, cell) in asked {
        let image = glyphs
            .get(sign)
            .and_then(|glyph| picture(&strikes, *glyph, cell));
        let Some(image) = image else { continue };
        if tell.send(Reply::Picture(sign, image)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// The glyph of every emoji and of every tone that the font has a picture of.
fn glyphs(font: &FontRef<'_>) -> HashMap<&'static str, GlyphId> {
    let strikes = BitmapStrikes::new(font);
    let charmap = font.charmap();
    let ligatures = Ligatures::read(font);
    let mut found = HashMap::new();
    let tones = |emoji: &'static emojis::Emoji| {
        let all = emoji.skin_tones().into_iter().flatten();
        all.chain(std::iter::once(emoji))
    };
    for emoji in emojis::iter().flat_map(tones) {
        // The mark for "as a picture" has no glyph of its own.
        let letters = emoji.as_str().chars().filter(|c| *c != '\u{fe0f}');
        let letters: Option<Vec<u16>> = letters
            .map(|letter| charmap.map(letter)?.to_u32().try_into().ok())
            .collect();
        let Some(glyph) = letters.and_then(|letters| ligatures.join(letters)) else {
            continue;
        };
        let glyph = GlyphId::new(u32::from(glyph));
        if strikes.glyph_for_size(Size::new(128.0), glyph).is_some() {
            found.insert(emoji.as_str(), glyph);
        }
    }
    found
}

/// The picture in the middle of a square of this many pixels.
fn picture(strikes: &BitmapStrikes<'_>, glyph: GlyphId, cell: usize) -> Option<ColorImage> {
    let bitmap = strikes.glyph_for_size(Size::new(cell as f32), glyph)?;
    let BitmapData::Png(png) = bitmap.data else {
        return None;
    };
    let mut pixels = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    // Scaled with the color times the alpha, or the edges get dark.
    for pixel in pixels.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for part in 0..3 {
            pixel[part] = (u16::from(pixel[part]) * alpha / 255) as u8;
        }
    }
    let side = cell as u32;
    let longest = pixels.width().max(pixels.height()).max(1);
    let width = (pixels.width() * side / longest).max(1);
    let height = (pixels.height() * side / longest).max(1);
    let small = image::imageops::resize(
        &pixels,
        width,
        height,
        image::imageops::FilterType::Triangle,
    );
    let mut square = image::RgbaImage::new(side, side);
    let at = |free: u32| i64::from(free / 2);
    image::imageops::replace(&mut square, &small, at(side - width), at(side - height));
    Some(ColorImage::from_rgba_premultiplied([cell, cell], &square))
}
