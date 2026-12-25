//! Artwork for tray icons.
use super::uia::{Item, Picture};
use crate::themed_icon::themed_icon;
use eframe::egui::ColorImage;

/// The tile draws 23 points, which is 46 pixels on a sharp screen.
const WANTED: i32 = 46;
const MAX_EDGE: i32 = 512;

#[derive(Clone, Default)]
pub(super) struct Artwork {
    pub image: Option<ColorImage>,
    pub sunset_id: Option<&'static str>,
}

pub(super) fn icons(items: &[Item]) -> Vec<Artwork> {
    items
        .iter()
        .map(|item| Artwork {
            image: image(&item.picture),
            sunset_id: wiz_icons::identity::app(&item.id),
        })
        .collect()
}

/// A named icon wins over sent pixels, as the specification asks.
fn image(picture: &Picture) -> Option<ColorImage> {
    themed_icon(&picture.name, picture.theme.as_deref()).or_else(|| pixmap(&picture.pixmaps))
}

/// Pixmaps are ARGB bytes in network order. Takes the smallest one that is sharp
/// enough, or else the largest.
fn pixmap(sizes: &[(i32, i32, Vec<u8>)]) -> Option<ColorImage> {
    let usable = sizes.iter().filter(|(width, height, data)| {
        (1..=MAX_EDGE).contains(width)
            && (1..=MAX_EDGE).contains(height)
            && data.len() == (*width as usize) * (*height as usize) * 4
    });
    let (width, height, data) = usable.min_by_key(|(width, _, _)| {
        if *width >= WANTED {
            *width
        } else {
            MAX_EDGE * 2 - *width
        }
    })?;
    let rgba = data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[a, r, g, b]| [r, g, b, a])
        .collect::<Vec<_>>();
    Some(crate::themed_icon::scaled(image::RgbaImage::from_raw(
        *width as u32,
        *height as u32,
        rgba,
    )?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    fn square(edge: i32, argb: [u8; 4]) -> (i32, i32, Vec<u8>) {
        (edge, edge, argb.repeat((edge * edge) as usize))
    }

    #[test]
    fn argb_becomes_rgba() {
        let image = pixmap(&[square(1, [128, 255, 0, 10])]).unwrap();
        assert_eq!(
            image.pixels[0],
            Color32::from_rgba_unmultiplied(255, 0, 10, 128)
        );
    }

    #[test]
    fn the_nearest_sharp_size_wins() {
        let sizes = [
            square(16, [255; 4]),
            square(48, [255; 4]),
            square(128, [255; 4]),
        ];
        assert_eq!(pixmap(&sizes).unwrap().size, [48, 48]);
        assert_eq!(pixmap(&sizes[..1]).unwrap().size, [16, 16]);
    }

    #[test]
    fn broken_pixmaps_are_ignored() {
        assert!(pixmap(&[(4, 4, vec![0; 3]), (-1, 1, Vec::new()), (0, 0, Vec::new())]).is_none());
    }
}
