//! Mouse, keyboard and accessibility preferences, kept by the desktop in GSettings.
use crate::control::{self, Desktop};

#[derive(Clone, Copy)]
pub(super) enum Preference {
    PointerSpeed,
    PrimaryButton,
    DoubleClickTime,
    NaturalScroll,
    WheelLines,
    WheelChars,
    SnapToDefault,
    RepeatDelay,
    RepeatRate,
    AccessKeys,
    CursorBlink,
    CaretWidth,
    Animations,
    FontSmoothing,
    NotificationTime,
}

/// How a shared value is written in GSettings.
#[derive(Clone, Copy)]
enum Kind {
    Number,
    Switch,
    /// -1.0 to 1.0, shown as 0 to 20.
    Speed,
    Smoothing,
}

impl Preference {
    /// `None` when the desktop has no such setting.
    fn key(self, desktop: Desktop) -> Option<(&'static str, &'static str, Kind)> {
        use Preference::*;
        let cinnamon = match desktop {
            Desktop::Cinnamon => true,
            Desktop::Gnome => false,
            Desktop::Kde | Desktop::Other => return None,
        };
        let pick = |first, second| if cinnamon { first } else { second };
        let mouse = pick(
            "org.cinnamon.desktop.peripherals.mouse",
            "org.gnome.desktop.peripherals.mouse",
        );
        let keyboard = pick(
            "org.cinnamon.desktop.peripherals.keyboard",
            "org.gnome.desktop.peripherals.keyboard",
        );
        let interface = pick(
            "org.cinnamon.desktop.interface",
            "org.gnome.desktop.interface",
        );
        Some(match self {
            PointerSpeed => (mouse, "speed", Kind::Speed),
            PrimaryButton => (mouse, "left-handed", Kind::Switch),
            DoubleClickTime => (mouse, "double-click", Kind::Number),
            NaturalScroll => (mouse, "natural-scroll", Kind::Switch),
            RepeatDelay => (keyboard, "delay", Kind::Number),
            RepeatRate => (keyboard, "repeat-interval", Kind::Number),
            CursorBlink => (interface, "cursor-blink", Kind::Switch),
            Animations => (interface, "enable-animations", Kind::Switch),
            FontSmoothing if cinnamon => (
                "org.cinnamon.settings-daemon.plugins.xsettings",
                "antialiasing",
                Kind::Smoothing,
            ),
            FontSmoothing => (interface, "font-antialiasing", Kind::Smoothing),
            NotificationTime if cinnamon => (
                "org.cinnamon.desktop.notifications",
                "notification-duration",
                Kind::Number,
            ),
            NotificationTime | WheelLines | WheelChars | SnapToDefault | AccessKeys
            | CaretWidth => return None,
        })
    }

    fn here(self) -> Option<(&'static str, &'static str, Kind)> {
        self.key(control::desktop())
            .filter(|(schema, key, _)| control::has_key(schema, key))
    }

    pub(super) fn available(self) -> bool {
        self.here().is_some()
    }

    pub(super) fn read(self) -> Result<u32, String> {
        let (schema, key, kind) = self.here().ok_or("This desktop does not have it.")?;
        kind.decode(&control::get(schema, key)?)
            .ok_or_else(|| "The desktop returned an unexpected value.".into())
    }

    pub(super) fn write(self, value: u32) -> Result<(), String> {
        let (schema, key, kind) = self.here().ok_or("This desktop does not have it.")?;
        control::set(schema, key, &kind.encode(value))
    }
}

impl Kind {
    fn decode(self, text: &str) -> Option<u32> {
        match self {
            Self::Number => text.parse().ok(),
            Self::Switch => text.parse::<bool>().ok().map(u32::from),
            Self::Speed => text
                .parse::<f64>()
                .ok()
                .map(|speed| ((speed.clamp(-1.0, 1.0) + 1.0) * 10.0).round() as u32),
            Self::Smoothing => Some(u32::from(text != "none")),
        }
    }

    fn encode(self, value: u32) -> String {
        match self {
            Self::Number => value.to_string(),
            Self::Switch => (value != 0).to_string(),
            Self::Speed => format!("{:.1}", f64::from(value.min(20)) / 10.0 - 1.0),
            // Grayscale suits any panel layout. Subpixel order stays as it was.
            Self::Smoothing => if value == 0 { "none" } else { "grayscale" }.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_round_trip_through_their_gsettings_text() {
        for value in 0..=20 {
            assert_eq!(Kind::Speed.decode(&Kind::Speed.encode(value)), Some(value));
        }
        assert_eq!(Kind::Speed.decode("0.0"), Some(10));
        assert_eq!(Kind::Speed.encode(5), "-0.5");
        assert_eq!(Kind::Switch.decode("true"), Some(1));
        assert_eq!(Kind::Switch.encode(0), "false");
        assert_eq!(Kind::Smoothing.decode("rgba"), Some(1));
        assert_eq!(Kind::Smoothing.encode(0), "none");
        assert_eq!(Kind::Number.decode("soon"), None);
    }

    #[test]
    fn only_settings_the_desktop_has_are_offered() {
        let has = |preference: Preference, desktop| preference.key(desktop).is_some();
        assert!(has(Preference::NotificationTime, Desktop::Cinnamon));
        assert!(!has(Preference::NotificationTime, Desktop::Gnome));
        assert!(!has(Preference::WheelLines, Desktop::Cinnamon));
        assert!(!has(Preference::PointerSpeed, Desktop::Kde));
    }
}
