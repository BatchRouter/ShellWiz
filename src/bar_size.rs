//! The height of the taskbar and the sizes that follow from it.
//!
//! The bar is drawn from the options, but its window, its clicks and the room
//! it keeps free only need one number. It is remembered here each frame.
use crate::model::BarSize;

/// What a bar of one size measures, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measures {
    pub height: f32,
    /// The height of the button of an app.
    pub button: f32,
    /// From one icon of the bar to the next.
    pub pitch: f32,
    pub icon: f32,
    pub search: f32,
    pub start_mark: f32,
}

impl BarSize {
    pub const fn measures(self) -> Measures {
        let (height, button, pitch, icon, search, start_mark) = match self {
            Self::Compact => (40.0, 34.0, 38.0, 22.0, 28.0, 21.0),
            Self::Normal => (48.0, 38.0, 42.0, 26.0, 32.0, 23.0),
            Self::Large => (56.0, 46.0, 50.0, 32.0, 36.0, 27.0),
        };
        Measures {
            height,
            button,
            pitch,
            icon,
            search,
            start_mark,
        }
    }
}

// Tests run side by side, and each one has its own bar.
#[cfg(test)]
thread_local! {
    static NOW: std::cell::Cell<BarSize> = const { std::cell::Cell::new(BarSize::Normal) };
}
#[cfg(not(test))]
static NOW: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);

pub fn choose(size: BarSize) {
    #[cfg(test)]
    NOW.set(size);
    #[cfg(not(test))]
    NOW.store(size as u8, std::sync::atomic::Ordering::Relaxed);
}

pub fn chosen() -> BarSize {
    #[cfg(test)]
    return NOW.get();
    #[cfg(not(test))]
    match NOW.load(std::sync::atomic::Ordering::Relaxed) {
        0 => BarSize::Compact,
        2 => BarSize::Large,
        _ => BarSize::Normal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_holds_its_icon_and_its_mark() {
        for size in [BarSize::Compact, BarSize::Normal, BarSize::Large] {
            let m = size.measures();
            // The icon sits two points high, above the line of an open app.
            assert!(m.button / 2.0 - 2.0 - m.icon / 2.0 >= 2.0, "{size:?}");
            assert!(m.icon < m.pitch - 2.0 && m.button + 3.0 <= m.height);
            assert!(m.search < m.height);
        }
        let heights = [BarSize::Compact, BarSize::Normal, BarSize::Large];
        assert_eq!(
            heights.map(|size| size.measures().height),
            [40.0, 48.0, 56.0]
        );
    }
}
