use super::*;
use eframe::egui::{RawInput, vec2};
use wiz_ui::Product;

fn plain(color: [u8; 3]) -> Vec<u8> {
    color.repeat(WIDTH * HEIGHT)
}

#[test]
fn text_stays_readable_on_every_picture() {
    let pictures = [[0; 3], [255; 3], [255, 0, 0], [0, 255, 0], [250, 240, 40]];
    for light in [false, true] {
        for accent in [None, Some(Color32::from_rgb(255, 170, 0))] {
            let look = Look {
                light,
                accent,
                ..Look::default()
            };
            let palette = look.palette(Product::ShellWiz);
            for panel in [palette.bg, palette.panel] {
                for picture in pictures {
                    let mixed = mix(
                        &plain(picture),
                        panel,
                        [palette.muted, palette.accent],
                        light,
                    );
                    for ink in [palette.text, palette.muted, palette.accent] {
                        let least = contrast(ink, panel).min(READABLE);
                        let found = contrast(ink, mixed.pixels[0]);
                        assert!(found >= least, "{found} {light} {picture:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_colorful_picture_can_be_seen() {
    let palette = Product::ShellWiz.palette();
    let mixed = mix(
        &plain([30, 60, 160]),
        palette.panel,
        [palette.muted, palette.accent],
        false,
    );
    assert!(mixed.pixels[0].b() > palette.panel.b() + 20);
}

/// The place in the picture that a panel shows.
fn seen(displays: Vec<Soft>, corner: Pos2, rect: Rect) -> Option<Rect> {
    let mut behind = Behind {
        displays,
        corner,
        scale: 1.,
        ..Behind::default()
    };
    let ctx = Context::default();
    let mut found = None;
    let _ = ctx.run_ui(RawInput::default(), |ui| {
        found = behind.part(ui.ctx(), rect, Color32::BLACK);
    });
    found.map(|(_, part)| part)
}

#[test]
fn a_panel_shows_what_is_behind_it() {
    let display = |left: f32| Soft {
        area: Rect::from_min_size(pos2(left, 0.), vec2(1000., 500.)),
        colors: plain([9; 3]),
    };
    let both = || vec![display(-1000.), display(0.)];
    let rect = Rect::from_min_size(pos2(250., 50.), vec2(500., 100.));
    let part = seen(both(), pos2(0., 300.), rect).unwrap();
    assert_eq!(part, Rect::from_min_max(pos2(0.25, 0.7), pos2(0.75, 0.9)));
    // The same window on the display at the left.
    assert_eq!(seen(both(), pos2(-1000., 300.), rect), Some(part));
    // A display that nothing is known about.
    assert_eq!(seen(both(), pos2(5000., 0.), rect), None);
}
