//! The options of the taskbar, Start, the panels and the desktop.
//!
//! A new option is one line in `options!`, with its type and what it is until
//! somebody changes it.
use crate::surfaces::wheel::MiddleClick;
use serde::{Deserialize, Deserializer, Serialize};

macro_rules! options {
    ($(#[$about:meta])* $name:ident { $($(#[$note:meta])* $option:ident: $kind:ty = $first:expr,)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
        pub struct $name {
            $($(#[$note])* pub $option: $kind,)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($option: $first,)* }
            }
        }

        impl $name {
            /// These options with what somebody changed from `before` to
            /// `after`. Several programs can change different ones at a time.
            pub(super) fn with_changes(self, before: Self, after: Self) -> Self {
                Self {
                    $($option: if before.$option == after.$option {
                        self.$option
                    } else {
                        after.$option
                    },)*
                }
            }
        }

        impl<'de> Deserialize<'de> for $name {
            /// An option that is missing or has an unknown value is as it was
            /// at first, and all others keep what was saved.
            fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
                let saved = serde_json::Value::deserialize(source)?;
                let first = Self::default();
                Ok(Self {
                    $($option: saved
                        .get(stringify!($option))
                        .and_then(|value| <$kind>::deserialize(value).ok())
                        .unwrap_or(first.$option),)*
                })
            }
        }
    };
}

options! {
    Appearance {
        left: bool = false,
        /// Where apps are found: at the taskbar or in the middle.
        launcher: Launcher = Launcher::Start,
        /// The Win key opens Start and the launcher without it as well.
        start_button: bool = true,
        start_mark: StartMark = StartMark::Tiles,
        search: SearchStyle = SearchStyle::Box,
        show_pins: bool = true,
        sunset_icons: bool = true,
        replace_taskbar: bool = true,
        show_date: bool = true,
        clock_12h: bool = false,
        desktop_clock: bool = true,
        desktop_shortcuts: bool = true,
        storage: bool = true,
        /// Widgets for the processor, memory and network.
        desktop_system: bool = true,
        desktop_calendar: bool = false,
        /// Draws the desktop on systems that have one of their own.
        own_desktop: bool = true,
        desktop_files: bool = true,
        /// The person's own picture instead of a Wiz wallpaper.
        own_picture: bool = true,
        /// What the middle button does on an app of the taskbar.
        middle_click: MiddleClick = MiddleClick::Open,
        /// The wheel over an app changes its windows.
        scroll_windows: bool = true,
    }
}

/// What the Win key opens.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Launcher {
    #[default]
    Start,
    /// A search field in the middle of the screen.
    Middle,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum StartMark {
    #[default]
    Tiles,
    Spark,
    Wiz,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SearchStyle {
    #[default]
    Box,
    Icon,
    Hidden,
}

impl Appearance {
    // All wallpaper state travels in one small window message. Collapsing
    // repeated updates cannot leave the other process with a stale checkbox.
    pub fn wallpaper_message(self, theme: usize) -> usize {
        0x100
            | theme.min(2)
            | (usize::from(self.desktop_clock) << 2)
            | (usize::from(self.desktop_shortcuts) << 3)
            | (usize::from(self.storage) << 4)
            | (usize::from(self.clock_12h) << 5)
            | (usize::from(self.sunset_icons) << 6)
            | self.more_bits()
    }
    /// Windows does not draw these yet, and its messages have no room for them.
    fn more_bits(self) -> usize {
        if cfg!(windows) {
            return 0;
        }
        (usize::from(self.desktop_files) << 9)
            | (usize::from(self.own_picture) << 10)
            | (usize::from(self.desktop_system) << 11)
            | (usize::from(self.desktop_calendar) << 12)
    }
    pub fn apply_wallpaper_message(&mut self, value: usize) -> usize {
        self.desktop_clock = value & 4 != 0;
        self.desktop_shortcuts = value & 8 != 0;
        self.storage = value & 16 != 0;
        self.clock_12h = value & 32 != 0;
        self.sunset_icons = value & 64 != 0;
        if cfg!(not(windows)) {
            self.desktop_files = value & 0x200 != 0;
            self.own_picture = value & 0x400 != 0;
            self.desktop_system = value & 0x800 != 0;
            self.desktop_calendar = value & 0x1000 != 0;
        }
        (value & 3).min(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Appearance {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn one_unknown_value_does_not_cost_the_others() {
        let found = read(r#"{"left":true,"search":"Hologram","show_date":"maybe","new":[1]}"#);
        let wanted = Appearance {
            left: true,
            ..Appearance::default()
        };
        assert_eq!(found, wanted);
        for text in ["{}", "[]", "3", "null"] {
            assert_eq!(read(text), Appearance::default(), "{text}");
        }
    }

    #[test]
    fn what_is_saved_comes_back() {
        let look = Appearance {
            search: SearchStyle::Hidden,
            start_mark: StartMark::Spark,
            launcher: Launcher::Middle,
            start_button: false,
            desktop_calendar: true,
            middle_click: MiddleClick::Close,
            scroll_windows: false,
            ..Appearance::default()
        };
        assert_eq!(read(&serde_json::to_string(&look).unwrap()), look);
    }
}
