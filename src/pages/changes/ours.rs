//! Our own options: what Settings calls them, and how a file holds them.
use crate::{
    art,
    model::{Appearance, Model},
};
use serde_json::{Map, Value, json};

/// Names of the two options that are not in `Appearance`.
pub const PAINTING: &str = "painting";
/// The new lock screen, which nobody turns on by accident.
pub const LOCK: &str = "own_lock";
pub const FILE_RESULTS: &str = "file_results";

const CORNERS: &str = "Screen corners";

pub struct Own {
    /// The name in the file.
    pub field: &'static str,
    pub page: &'static str,
    /// The name of the option on its page.
    pub title: &'static str,
    /// What the page calls the place where it is, for showing it.
    pub place: &'static str,
    /// Stored values and what to call them. Switches need none.
    names: &'static [(&'static str, &'static str)],
}

const fn own(field: &'static str, page: &'static str, title: &'static str) -> Own {
    Own {
        field,
        page,
        title,
        place: title,
        names: &[],
    }
}

impl Own {
    const fn names(mut self, names: &'static [(&'static str, &'static str)]) -> Self {
        self.names = names;
        self
    }

    const fn at(mut self, place: &'static str) -> Self {
        self.place = place;
        self
    }

    pub fn words(&self, value: &Value) -> String {
        let stored = value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned);
        if self.field == PAINTING {
            let painting = value.as_u64().and_then(|at| art::THEMES.get(at as usize));
            return painting.map_or(stored, |name| (*name).to_owned());
        }
        if let Some((_, name)) = self.names.iter().find(|(value, _)| *value == stored) {
            return (*name).to_owned();
        }
        match value {
            Value::Bool(true) => "On".into(),
            Value::Bool(false) => "Off".into(),
            _ if self.field.starts_with("light_") => format!("{stored:0>2}:00"),
            _ if ["corner_", "swipe_", "edge_"]
                .iter()
                .any(|start| self.field.starts_with(start)) =>
            {
                let mut all = crate::commands::ALL.iter();
                let command = all.find(|command| command.id == stored);
                command.map_or("Nothing", |command| command.title).into()
            }
            _ if self.field == "second_zone" => match stored.rsplit('/').next() {
                Some("") | None => "None".into(),
                Some(city) => city.replace('_', " "),
            },
            _ => stored,
        }
    }
}

pub const OWN: &[Own] = &[
    own("brightness", "themes", "Brightness")
        .names(&[("Day", "Light by day"), ("System", "Same as Windows apps")]),
    own("light_from", "themes", "Light from"),
    own("light_until", "themes", "Dark from"),
    own(
        "accent_from_picture",
        "themes",
        "Color from the desktop picture",
    ),
    own("see_through", "themes", "See-through panels"),
    own("text_size", "themes", "Text size").names(&[("Largest", "Very large")]),
    own("room", "themes", "Room between things"),
    own("left", "taskbar", "Alignment").names(&[("false", "Center"), ("true", "Left")]),
    own("launcher", "taskbar", "Open apps from").names(&[
        ("Start", "Start at the taskbar"),
        ("Middle", "Launcher in the middle"),
    ]),
    own("start_button", "taskbar", "Start button"),
    own("start_mark", "taskbar", "Start button picture").at("Start button"),
    own("search", "taskbar", "Taskbar search"),
    own("show_pins", "taskbar", "Show pinned apps"),
    own("bar_size", "taskbar", "Bar height"),
    own("bar_position", "taskbar", "Position"),
    own("bar_shape", "taskbar", "Shape").names(&[("Full", "Full width")]),
    own("hide_bar", "taskbar", "Hide the taskbar").names(&[("Covered", "When a window covers it")]),
    own("group_windows", "taskbar", "Group windows").names(&[("WhenFull", "When the bar is full")]),
    own("battery_text", "taskbar", "Battery text")
        .names(&[("None", "No text"), ("TimeLeft", "Time left")]),
    own("middle_click", "taskbar", "Middle click")
        .names(&[("Open", "Open a new window"), ("Close", "Close the window")]),
    own("scroll_windows", "taskbar", "Scroll on an app"),
    own("icon_counts", "taskbar", "Counts and progress on app icons"),
    own("peek", "taskbar", "Peek at windows"),
    own("bar_own_windows", "taskbar", "Show windows on").names(&[
        ("false", "Every bar"),
        ("true", "Only the bar of their display"),
    ]),
    own("meter_processor", "taskbar", "Processor meter"),
    own("meter_memory", "taskbar", "Memory meter"),
    own("meter_graphics", "taskbar", "Graphics meter"),
    own("meter_network", "taskbar", "Network meter"),
    own("show_recent", "taskbar", "Show recent apps and files"),
    own("start_size", "taskbar", "Start size").names(&[("Full", "Full screen")]),
    own("count_data", "network", "Count data used"),
    own("clipboard_history", "privacy", "Clipboard history"),
    own("touch", "mouse", "Larger targets"),
    own(
        "keys_on_touch",
        "mouse",
        "Open the keyboard at a touched text field",
    ),
    own("keys_button", "mouse", "Keyboard button on the taskbar"),
    own("keys_floating", "mouse", "Small movable keyboard"),
    own("drive_sign", "taskbar", "Sign for removable drives"),
    own(
        "use_sign",
        "taskbar",
        "Sign for microphone, camera and screen",
    ),
    own("sunset_icons", "icons", "Icon style")
        .names(&[("true", "Wiz Sunset"), ("false", "System defaults")]),
    own("show_date", "clock", "Show date"),
    own("clock_12h", "clock", "Time format").names(&[("true", "12 hours"), ("false", "24 hours")]),
    own("clock_seconds", "clock", "Show seconds"),
    own("show_weekday", "clock", "Show the weekday"),
    own("week_number", "clock", "Show the week number"),
    own("second_zone", "clock", "Second clock"),
    own("date_style", "clock", "How the date looks").names(&[
        ("Short", "Day and month"),
        ("Year", "With the year"),
        ("DaySlash", "Day/month/year"),
        ("MonthSlash", "Month/day/year"),
        ("Dots", "Day.month.year"),
        ("YearFirst", "Year-month-day"),
        ("Own", "My own"),
    ]),
    own("date_own", "clock", "My own date"),
    own("calendar_weeks", "clock", "Week numbers in the calendar"),
    own("calendar_cities", "clock", "Other cities in the calendar"),
    own("own_desktop", "desktop", "Show them on the desktop"),
    own("own_picture", "desktop", "Behind the icons")
        .names(&[("true", "Your picture"), ("false", "A painting")]),
    own(PAINTING, "desktop", "Painting"),
    own("desktop_files", "desktop", "Files, drives and Trash"),
    own("desktop_shortcuts", "desktop", "Folder shortcuts"),
    own("icon_size", "desktop", "Icon size"),
    own("icon_sort", "desktop", "Sort icons")
        .names(&[("ByHand", "By hand"), ("Changed", "Date changed")]),
    own("icon_stacks", "desktop", "Stack by kind"),
    own("desktop_clock", "desktop", "Clock"),
    own("desktop_system", "desktop", "System load"),
    own("storage", "desktop", "Storage space"),
    own("desktop_calendar", "desktop", "Calendar"),
    own(
        "snap_assist",
        "multitasking",
        "Offer the other windows for the free side",
    ),
    own(
        "key_bar",
        "notifications",
        "Show a small bar for special keys",
    ),
    own(
        "snap_edges",
        "multitasking",
        "Snap windows at the screen edges",
    ),
    own(
        "stick_within",
        "multitasking",
        "Windows stick to each other",
    ),
    own("new_windows", "multitasking", "New windows open").names(&[
        ("Middle", "In the middle"),
        ("Room", "Where there is room"),
        ("Pointer", "At the pointer"),
    ]),
    own("corner_top_left", "multitasking", "Top left corner").at(CORNERS),
    own("corner_top_right", "multitasking", "Top right corner").at(CORNERS),
    own("corner_bottom_left", "multitasking", "Bottom left corner").at(CORNERS),
    own("corner_bottom_right", "multitasking", "Bottom right corner").at(CORNERS),
    own("corner_wait", "multitasking", "Rest in the corner")
        .at(CORNERS)
        .names(&[
            ("None", "Not at all"),
            ("Short", "A moment"),
            ("Long", "Longer"),
        ]),
    own(
        "corners_full_screen",
        "multitasking",
        "Screen corners while an app fills the screen",
    )
    .at(CORNERS),
    own("swipe_workspaces", "gestures", "Change the workspace"),
    own("swipe_3_up", "gestures", "Three fingers up"),
    own("swipe_3_down", "gestures", "Three fingers down"),
    own("swipe_4_up", "gestures", "Four fingers up"),
    own("swipe_4_down", "gestures", "Four fingers down"),
    own("swipe_4_left", "gestures", "Four fingers left"),
    own("swipe_4_right", "gestures", "Four fingers right"),
    own("edge_left", "gestures", "From the left edge"),
    own("edge_right_up", "gestures", "From the right, upper half"),
    own("edge_right_down", "gestures", "From the right, lower half"),
    own("edge_bottom", "gestures", "From the bottom edge"),
    own("edge_top", "gestures", "From the top edge"),
    own(LOCK, "lock_screen", "Lock with the new lock screen"),
    own("lock_song", "lock_screen", "Show the music that plays"),
    own("lock_notes", "lock_screen", "Notifications while locked")
        .names(&[("Apps", "Only the app"), ("Text", "App and text")]),
    own("learn_from_use", "privacy", "Learn from what I choose"),
    own(FILE_RESULTS, "shortcuts", "File results in search"),
];

/// All of our options, by the names in a file.
#[derive(Clone, PartialEq)]
pub struct Values {
    pub look: Appearance,
    pub painting: usize,
    pub file_results: bool,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            look: Appearance::default(),
            painting: 0,
            file_results: true,
        }
    }
}

impl Values {
    pub fn of(model: &Model) -> Self {
        Self {
            look: model.appearance,
            painting: model.theme,
            file_results: model.indexed,
        }
    }

    pub fn put(self, model: &mut Model) {
        model.appearance = self.look;
        model.theme = self.painting;
        model.indexed = self.file_results;
    }

    pub fn map(&self) -> Map<String, Value> {
        let mut map = match serde_json::to_value(self.look) {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        };
        map.insert(PAINTING.into(), json!(self.painting));
        map.insert(FILE_RESULTS.into(), json!(self.file_results));
        map.retain(|field, _| OWN.iter().any(|own| own.field == field));
        map
    }

    /// Takes one value from a file. False when the option cannot hold it.
    /// `zones` are the time zones this computer knows.
    pub fn set(&mut self, field: &str, value: &Value, zones: &[String]) -> bool {
        if !OWN.iter().any(|own| own.field == field) {
            return false;
        }
        match field {
            PAINTING => value
                .as_u64()
                .and_then(|at| usize::try_from(at).ok())
                .filter(|at| *at < art::THEMES.len())
                .map(|at| self.painting = at)
                .is_some(),
            FILE_RESULTS => value.as_bool().map(|on| self.file_results = on).is_some(),
            _ => {
                // A zone name ends up in the name of a file.
                if field == "second_zone"
                    && !value.as_str().is_some_and(|zone| {
                        zone.is_empty() || zones.iter().any(|known| known == zone)
                    })
                {
                    return false;
                }
                let Ok(Value::Object(mut map)) = serde_json::to_value(self.look) else {
                    return false;
                };
                map.insert(field.to_owned(), value.clone());
                // A value the option cannot hold comes back as something else.
                let Ok(look) = serde_json::from_value::<Appearance>(Value::Object(map)) else {
                    return false;
                };
                let taken =
                    serde_json::to_value(look).is_ok_and(|taken| taken.get(field) == Some(value));
                if taken {
                    self.look = look;
                }
                taken
            }
        }
    }

    /// The options that are not as they came.
    pub fn changed(&self) -> Vec<(&'static Own, Value, Value)> {
        let (now, first) = (self.map(), Self::default().map());
        OWN.iter()
            .filter_map(|own| {
                let (now, first) = (now.get(own.field)?, first.get(own.field)?);
                (now != first).then(|| (own, now.clone(), first.clone()))
            })
            .collect()
    }
}
