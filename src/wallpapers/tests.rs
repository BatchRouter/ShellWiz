use super::*;
use shellwiz_pictures::{FIRST_ACCENT, LEFT_DARK, LEFT_LIGHT, luma};

const SHAPES: [(usize, usize); 4] = [(320, 180), (320, 200), (420, 180), (180, 320)];

fn tint(light: bool) -> Tint {
    Tint {
        accent: FIRST_ACCENT,
        light,
        contrast: false,
    }
}

/// The brightness that all but one in a hundred pixels of the left fifth stay
/// under.
fn left_brightness(pixels: &[u8], width: usize) -> f32 {
    let mut all: Vec<f32> = pixels
        .chunks_exact(width * 3)
        .flat_map(|row| row[..width / 5 * 3].as_chunks::<3>().0.iter())
        .map(|p| luma([p[0].into(), p[1].into(), p[2].into()]))
        .collect();
    all.sort_unstable_by(f32::total_cmp);
    all[all.len() * 99 / 100]
}

#[test]
fn every_picture_fills_every_shape() {
    for kind in Kind::ALL {
        for (width, height) in SHAPES {
            for light in [false, true] {
                let picture = draw(kind, tint(light), width as u32, height as u32);
                assert_eq!(picture.size, [width, height], "{kind:?}");
                assert!(picture.pixels.iter().all(|p| p.a() == 255), "{kind:?}");
                // Something is drawn, not one flat color.
                assert!(
                    picture.pixels.iter().any(|p| *p != picture.pixels[0]),
                    "{kind:?}"
                );
            }
        }
    }
}

#[test]
fn white_names_can_be_read_on_the_left() {
    // Bright accents are the hardest.
    for accent in [FIRST_ACCENT, [255, 214, 80], [155, 220, 145]] {
        for kind in Kind::ALL {
            for (width, height) in SHAPES {
                for (light, most) in [(false, LEFT_DARK), (true, LEFT_LIGHT)] {
                    let tint = Tint {
                        accent,
                        ..tint(light)
                    };
                    let pixels = render(kind, tint, width, height);
                    let found = left_brightness(&pixels, width);
                    assert!(
                        found <= most + 4.,
                        "{kind:?} {width}x{height} light {light}: {found}"
                    );
                }
            }
        }
    }
    // What the limit of the dark one means for white text.
    let [r, g, b] = [LEFT_DARK as u8; 3];
    let gray = Color32::from_rgb(r, g, b);
    assert!(wiz_ui::palette::contrast(Color32::WHITE, gray) >= 4.5);
}

#[test]
fn the_same_is_drawn_again() {
    for kind in Kind::ALL {
        let one = render(kind, tint(false), 260, 400);
        assert_eq!(one, render(kind, tint(false), 260, 400), "{kind:?}");
        assert_ne!(one, render(kind, tint(true), 260, 400), "{kind:?}");
    }
}

#[test]
fn colors_follow_the_accent_and_high_contrast_is_calmer() {
    let spread = |pixels: &[u8]| {
        let all: Vec<f32> = pixels
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| luma([p[0].into(), p[1].into(), p[2].into()]))
            .collect();
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        all.iter().map(|v| (v - mean).abs()).sum::<f32>() / all.len() as f32
    };
    for kind in Kind::ALL {
        let first = render(kind, tint(false), 320, 200);
        let coral = Tint {
            accent: [255, 169, 126],
            ..tint(false)
        };
        assert_ne!(first, render(kind, coral, 320, 200), "{kind:?}");
        let calm = Tint {
            contrast: true,
            ..tint(false)
        };
        let calm = render(kind, calm, 320, 200);
        assert!(spread(&calm) < spread(&first), "{kind:?}");
    }
}

#[test]
fn circles_stay_round() {
    // The moon over the dunes, above the horizon, is the brightest there is.
    for (width, height) in [(640, 360), (900, 380), (360, 640)] {
        let pixels = render(Kind::Dunes, tint(false), width, height);
        let sky = &pixels[..width * (height * 2 / 5) * 3];
        let moon = |p: &[u8]| {
            let mut columns = (usize::MAX, 0);
            let mut rows = (usize::MAX, 0);
            for (at, c) in p.as_chunks::<3>().0.iter().enumerate() {
                if c[1] > 170 {
                    let (x, y) = (at % width, at / width);
                    columns = (columns.0.min(x), columns.1.max(x));
                    rows = (rows.0.min(y), rows.1.max(y));
                }
            }
            (columns.1 - columns.0, rows.1 - rows.0)
        };
        let (wide, high) = moon(sky);
        assert!(
            wide > 10 && wide.abs_diff(high) <= 2,
            "{width}x{height}: {wide} {high}"
        );
    }
}

#[test]
fn an_unknown_name_is_silk() {
    for kind in Kind::ALL {
        assert_eq!(Kind::read(kind.name()), kind);
        assert_eq!(Kind::read(&kind.name().to_lowercase()), kind);
    }
    assert_eq!(Kind::read("reef"), Kind::Silk);
    assert_eq!(Kind::read(""), Kind::Silk);
}

#[test]
fn the_colors_are_those_of_the_look() {
    let own = Color32::from_rgb(1, 2, 3);
    let look = wiz_ui::Look {
        light: true,
        contrast: true,
        accent: Some(own),
        ..wiz_ui::Look::default()
    };
    let found = tint_of(look, Some(wiz_ui::Product::GrepWiz));
    assert_eq!(
        (found.accent, found.light, found.contrast),
        ([1, 2, 3], true, true)
    );
    let theme = tint_of(wiz_ui::Look::default(), Some(wiz_ui::Product::GrepWiz));
    let [r, g, b, _] = wiz_ui::Product::GrepWiz.palette().accent.to_array();
    assert_eq!(theme.accent, [r, g, b]);
}

#[test]
fn the_dark_silk_is_the_painting_from_the_start() {
    let silk = draw(Kind::Silk, tint(false), 400, 250);
    assert_eq!(silk.pixels, painting(400, 250, |color| color).pixels);
}

#[test]
fn equal_displays_share_one_drawing() {
    let screens = [
        Screen(0, 0, 64, 36),
        Screen(64, 0, 64, 36),
        Screen(128, 0, 36, 64),
    ];
    let drawn = draw_screens(Kind::Paper, tint(false), &screens);
    assert_eq!(drawn.len(), 3);
    assert_eq!(drawn[0].1.pixels, drawn[1].1.pixels);
    assert_eq!(drawn[2].1.size, [36, 64]);
}

/// `cargo test -- --ignored contact_sheet` writes all twenty into
/// `target/`.
#[test]
#[ignore = "writes pictures"]
fn contact_sheet() {
    const TILE: (u32, u32) = (640, 360);
    let mut sheet = image::RgbImage::new(TILE.0 * 4, TILE.1 * 5);
    for (at, kind) in Kind::ALL.into_iter().enumerate() {
        for light in [false, true] {
            let pixels = render(kind, tint(light), TILE.0 as usize, TILE.1 as usize);
            let tile = image::RgbImage::from_raw(TILE.0, TILE.1, pixels).unwrap();
            let x = (at as u32 % 2 * 2 + u32::from(light)) * TILE.0;
            image::imageops::replace(&mut sheet, &tile, x.into(), (at as u32 / 2 * TILE.1).into());
        }
    }
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    std::fs::create_dir_all(&folder).unwrap();
    sheet.save(folder.join("our-pictures.png")).unwrap();
}
