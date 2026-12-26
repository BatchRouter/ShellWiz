//! The options of the taskbar, Start, the panels and the desktop.
//!
//! A new option is one line in `options!`, with its type and what it is until
//! somebody changes it.
use crate::clock::{DateStyle, Word};
use crate::commands::Starts;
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
        bar_size: BarSize = BarSize::Normal,
        /// The edge of the screen that the taskbar is on.
        bar_position: BarPosition = BarPosition::Bottom,
        bar_shape: BarShape = BarShape::Full,
        /// The taskbar leaves the screen until the pointer asks for it.
        hide_bar: HideBar = HideBar::Never,
        /// Whether the windows of one app share a button.
        group_windows: Grouping = Grouping::Always,
        /// Offers the other windows for the free side of the screen.
        snap_assist: bool = true,
        /// The edges of the screen give a dragged window a part of it.
        snap_edges: bool = true,
        /// So close to another window, a dragged one sticks to it.
        stick_within: u8 = 10,
        new_windows: NewWindows = NewWindows::Middle,
        /// The command that the pointer starts in a corner of the screen.
        corner_top_left: Starts = Starts::NOTHING,
        corner_top_right: Starts = Starts::NOTHING,
        corner_bottom_left: Starts = Starts::NOTHING,
        corner_bottom_right: Starts = Starts::NOTHING,
        corner_wait: CornerWait = CornerWait::Short,
        /// Also while an app fills the screen.
        corners_full_screen: bool = false,
        /// Fingers that go sideways over the touchpad change the workspace.
        swipe_workspaces: bool = true,
        /// What the other swipes with three and four fingers start.
        swipe_3_up: Starts = Starts::named("overview"),
        swipe_3_down: Starts = Starts::named("show-desktop"),
        swipe_4_up: Starts = Starts::NOTHING,
        swipe_4_down: Starts = Starts::NOTHING,
        swipe_4_left: Starts = Starts::NOTHING,
        swipe_4_right: Starts = Starts::NOTHING,
        /// What a finger starts that is drawn in from an edge of a touch screen.
        edge_left: Starts = Starts::named("overview"),
        edge_right_up: Starts = Starts::named("notifications"),
        edge_right_down: Starts = Starts::named("quick"),
        edge_bottom: Starts = Starts::named("start"),
        /// From the top, a maximized or full-screen window shows its bar.
        edge_top: bool = true,
        /// A small bar says what a key changed, such as the volume.
        key_bar: bool = true,
        /// Locks with our own lock screen, where our window manager runs.
        own_lock: bool = false,
        /// The song that plays, on our own lock screen.
        lock_song: bool = true,
        /// What our own lock screen says about notifications.
        lock_notes: LockNotes = LockNotes::Apps,
        /// Search puts first what was chosen for a word before.
        learn_from_use: bool = true,
        /// A tray sign while a drive can be removed.
        drive_sign: bool = true,
        /// A tray sign while the microphone, camera or screen is in use.
        use_sign: bool = true,
        /// Week numbers in the calendar of the taskbar.
        calendar_weeks: bool = false,
        /// The clocks of other cities below the calendar.
        calendar_cities: bool = false,
        /// Seconds in the clock of the taskbar.
        clock_seconds: bool = false,
        show_weekday: bool = true,
        week_number: bool = false,
        /// A second clock beside the first one.
        second_zone: Word = Word::NONE,
        date_style: DateStyle = DateStyle::Short,
        /// The pattern of the date, for a style of one's own.
        date_own: Word = Word::NONE,
        /// What the taskbar writes beside its battery.
        battery_text: BatteryText = BatteryText::None,
        /// Counts and progress that apps report, on their icons.
        icon_counts: bool = true,
        /// Small meters on the taskbar.
        meter_processor: bool = false,
        meter_memory: bool = false,
        meter_graphics: bool = false,
        meter_network: bool = false,
        /// Apps installed lately and files used last, in Start. Off, nothing
        /// of it is read or kept.
        show_recent: bool = true,
        /// How much room Start takes. The launcher has its own size.
        start_size: StartSize = StartSize::Normal,
        /// Keeps the bytes of each network and day.
        count_data: bool = true,
        icon_size: IconSize = IconSize::Normal,
        /// The order the desktop icons are kept in.
        icon_sort: IconSort = IconSort::ByHand,
        /// Files of one kind share one desktop icon.
        icon_stacks: bool = false,
        /// Resting on a preview shows only that window.
        peek: bool = true,
        /// A taskbar shows only the windows of its own display.
        bar_own_windows: bool = false,
        /// Keeps what was copied lately. Off, nothing of it is read.
        clipboard_history: bool = false,
        /// Targets large enough for a finger.
        touch: TouchTargets = TouchTargets::Automatic,
        /// The keys on the screen open when a finger touches a text field.
        keys_on_touch: bool = false,
        /// A button for them on the taskbar.
        keys_button: bool = false,
        /// They are small and can be moved, instead of along the lower edge.
        keys_floating: bool = false,
        brightness: Brightness = Brightness::Dark,
        /// The hours between which it is light, for `Brightness::Day`.
        light_from: u8 = 7,
        light_until: u8 = 19,
        /// The accent color comes from the picture on the desktop.
        accent_from_picture: bool = false,
        /// The picture on the desktop shines through the taskbar and panels.
        see_through: bool = true,
        /// How large the text of the desktop is.
        text_size: TextSize = TextSize::Normal,
        /// How much room is between things.
        room: Room = Room::Normal,
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum TextSize {
    Small,
    #[default]
    Normal,
    Large,
    Largest,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Room {
    Compact,
    #[default]
    Normal,
    Roomy,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum TouchTargets {
    /// While the last input came from a finger.
    #[default]
    Automatic,
    Always,
    Never,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum IconSize {
    Small,
    #[default]
    Normal,
    Large,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum IconSort {
    /// Where the person put them.
    #[default]
    ByHand,
    Name,
    Kind,
    /// The newest first.
    Changed,
    /// The largest first.
    Size,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Brightness {
    #[default]
    Dark,
    Light,
    /// Light by day.
    Day,
    /// As Windows has it for its apps. Dark on other systems.
    System,
}

/// Where a new window opens.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum NewWindows {
    #[default]
    Middle,
    /// Where it covers the least of the others.
    Room,
    Pointer,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum StartSize {
    /// Search and pinned apps only.
    Compact,
    #[default]
    Normal,
    /// Covers the display.
    Full,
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
pub enum BatteryText {
    #[default]
    None,
    Percent,
    /// Until the battery is empty or full.
    TimeLeft,
}

/// How high the taskbar is.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum BarSize {
    Compact,
    #[default]
    Normal,
    Large,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum BarPosition {
    #[default]
    Bottom,
    Top,
    /// On the left and the right the taskbar is a column.
    Left,
    Right,
}

impl BarPosition {
    pub fn from_number(number: usize) -> Self {
        match number {
            1 => Self::Top,
            2 => Self::Left,
            3 => Self::Right,
            _ => Self::Bottom,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum BarShape {
    #[default]
    Full,
    /// Only as long as what is on it.
    Floating,
}

/// How long the pointer rests in a corner before it does something.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum CornerWait {
    None,
    #[default]
    Short,
    Long,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum HideBar {
    #[default]
    Never,
    Always,
    /// Only while a window is maximized or in the bar's place.
    Covered,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Grouping {
    #[default]
    Always,
    WhenFull,
    /// Every window has a button with its name.
    Never,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum LockNotes {
    Nothing,
    /// Which apps sent something, and how much.
    #[default]
    Apps,
    /// Everybody who passes by can read it.
    Text,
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
            // The desktop keeps its widgets above the bar.
            | ((self.bar_size as usize) << 13)
            | ((self.bar_position as usize) << 15)
            | ((self.bar_shape as usize) << 17)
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
            self.bar_size = match value >> 13 & 3 {
                0 => BarSize::Compact,
                2 => BarSize::Large,
                _ => BarSize::Normal,
            };
            self.bar_position = BarPosition::from_number(value >> 15 & 3);
            self.bar_shape = if value & 1 << 17 != 0 {
                BarShape::Floating
            } else {
                BarShape::Full
            };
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
            bar_size: BarSize::Large,
            hide_bar: HideBar::Covered,
            bar_position: BarPosition::Left,
            bar_shape: BarShape::Floating,
            group_windows: Grouping::Never,
            ..Appearance::default()
        };
        assert_eq!(read(&serde_json::to_string(&look).unwrap()), look);
    }

    #[test]
    #[cfg(not(windows))]
    fn the_desktop_hears_where_the_bar_is() {
        for number in 0..4 {
            let sent = Appearance {
                bar_position: BarPosition::from_number(number),
                bar_shape: BarShape::Floating,
                ..Appearance::default()
            };
            let mut got = Appearance::default();
            got.apply_wallpaper_message(sent.wallpaper_message(0));
            assert_eq!(got, sent);
        }
    }

    #[test]
    #[cfg(not(windows))]
    fn the_desktop_hears_how_high_the_bar_is() {
        for bar_size in [BarSize::Compact, BarSize::Normal, BarSize::Large] {
            let sent = Appearance {
                bar_size,
                ..Appearance::default()
            };
            let mut got = Appearance::default();
            got.apply_wallpaper_message(sent.wallpaper_message(0));
            assert_eq!(got.bar_size, bar_size);
        }
    }
}
