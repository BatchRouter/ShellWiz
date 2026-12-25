//! How much room Start takes with each size, and how big its tiles are.
use super::*;
use crate::model::StartSize;

const COMPACT: Vec2 = vec2(400.0, 470.0);
/// The content of a full screen is no larger than this.
const COLUMN: Vec2 = vec2(920.0, 820.0);
/// The smallest thing to hit with a finger.
const FINGER: f32 = 40.0;

/// The size in use. The launcher in the middle keeps its own.
pub(in crate::surfaces) fn of(look: Appearance) -> StartSize {
    match look.launcher {
        Launcher::Middle => StartSize::Normal,
        Launcher::Start => look.start_size,
    }
}

pub(in crate::surfaces) fn full(look: Appearance) -> bool {
    of(look) == StartSize::Full
}

/// Where Start is, above `bar` on a display of `bounds`. `normal` is where it
/// is in its usual size.
pub(crate) fn rect(look: Appearance, bounds: Rect, bar: Rect, normal: Rect) -> Rect {
    match of(look) {
        StartSize::Normal => normal,
        StartSize::Full => Rect::from_min_max(bounds.min, pos2(bounds.right(), bar.top())),
        StartSize::Compact => {
            let size = vec2(
                COMPACT.x.min(bounds.width() - 24.0),
                COMPACT.y.min(bar.top() - bounds.top() - 20.0),
            );
            let x = if look.left {
                bounds.left() + 12.0
            } else {
                (bounds.center().x - size.x / 2.0).round()
            };
            Rect::from_min_size(pos2(x, bar.top() - 10.0 - size.y), size)
        }
    }
}

/// The content in the middle of a full screen.
pub(super) fn column(whole: Rect) -> Rect {
    let size = vec2(
        COLUMN.x.min(whole.width() - 24.0),
        COLUMN.y.min(whole.height() - 24.0),
    );
    Rect::from_center_size(whole.center(), size.max(Vec2::ZERO))
}

/// A button's side, at least as large as a finger needs where it is touched.
pub(in crate::surfaces) fn hit(look: Appearance, usual: f32) -> f32 {
    if full(look) { usual.max(FINGER) } else { usual }
}

/// How many tiles stand side by side in this width, and how high they are.
pub(in crate::surfaces) fn tiles(look: Appearance, width: f32) -> (usize, f32) {
    let (pitch, most, height) = if full(look) {
        (128.0, 7.0, 124.0)
    } else {
        (78.0, 6.0, 82.0)
    };
    (((width + 7.0) / pitch).clamp(1.0, most) as usize, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_size_fits_a_small_and_a_large_display() {
        for screen in [vec2(1024.0, 600.0), vec2(2560.0, 1440.0)] {
            for high in [40.0, 48.0, 56.0] {
                let bounds = Rect::from_min_size(Pos2::ZERO, screen);
                let bar = Rect::from_min_max(pos2(0.0, screen.y - high), bounds.max);
                let normal = at(100.0, 10.0, 616.0, 400.0);
                let size = |start_size, left| {
                    let look = Appearance {
                        start_size,
                        left,
                        ..Appearance::default()
                    };
                    rect(look, bounds, bar, normal)
                };
                assert_eq!(size(StartSize::Normal, false), normal);
                let full = size(StartSize::Full, false);
                assert_eq!(full.min, bounds.min);
                assert_eq!(full.max, pos2(screen.x, bar.top()));
                assert!(full.contains_rect(column(full)));
                assert_eq!(column(full).center(), full.center());
                for left in [false, true] {
                    let compact = size(StartSize::Compact, left);
                    assert!(bounds.contains_rect(compact), "{compact:?}");
                    assert_eq!(compact.bottom(), bar.top() - 10.0);
                    assert!(compact.width() == COMPACT.x && compact.height() <= COMPACT.y);
                    let middle = (compact.center().x - screen.x / 2.0).abs() < 1.0;
                    assert_eq!(middle, !left);
                }
            }
        }
    }

    #[test]
    fn the_launcher_keeps_its_own_size() {
        let look = Appearance {
            launcher: Launcher::Middle,
            start_size: StartSize::Full,
            ..Appearance::default()
        };
        assert_eq!(of(look), StartSize::Normal);
        assert_eq!(hit(look, 28.0), 28.0);
        let full = Appearance {
            launcher: Launcher::Start,
            ..look
        };
        assert_eq!((hit(full, 28.0), hit(full, 44.0)), (40.0, 44.0));
        assert_eq!(tiles(full, 866.0), (6, 124.0));
        assert_eq!(tiles(Appearance::default(), 552.0), (6, 82.0));
    }
}
