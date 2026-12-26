use super::{
    Section,
    power::{self, Source, Timeout},
    preferences::Preference,
};

#[derive(Clone, Copy)]
pub(super) enum Backend {
    Windows(Preference),
    Timeout(Source, Timeout),
    Mode(Source),
}

#[derive(Clone, Copy)]
pub(super) enum Editor {
    Slider(u32, u32, &'static str),
    Choices(&'static [(u32, &'static str)]),
    Wheel,
}

#[derive(Clone, Copy)]
pub(super) struct Spec {
    pub(super) title: &'static str,
    pub(super) detail: &'static str,
    pub(super) editor: Editor,
    pub(super) backend: Backend,
}

pub(super) struct Group {
    pub(super) title: &'static str,
    pub(super) settings: Vec<Spec>,
}

const OFF_ON: &[(u32, &str)] = &[(0, "Off"), (1, "On")];
const LEFT_RIGHT: &[(u32, &str)] = &[(0, "Left"), (1, "Right")];
const REPEAT_DELAY: &[(u32, &str)] =
    &[(0, "250 ms"), (1, "500 ms"), (2, "750 ms"), (3, "1 second")];
const TIMEOUTS: &[(u32, &str)] = &[
    (60, "1 minute"),
    (120, "2 minutes"),
    (180, "3 minutes"),
    (300, "5 minutes"),
    (600, "10 minutes"),
    (900, "15 minutes"),
    (1200, "20 minutes"),
    (1800, "30 minutes"),
    (2700, "45 minutes"),
    (3600, "1 hour"),
    (7200, "2 hours"),
    (10_800, "3 hours"),
    (14_400, "4 hours"),
    (18_000, "5 hours"),
    (0, "Never"),
];
/// The numbers are those of `POWERBUTTON_ACTION_INDEX` in the headers.
const ACTIONS: &[(u32, &str)] = &[
    (0, "Do nothing"),
    (1, "Sleep"),
    (2, "Hibernate"),
    (3, "Shut down"),
    (4, "Turn off the screen"),
];
const POWER_MODES: &[(u32, &str)] = &[
    (0, "Best power efficiency"),
    (1, "Balanced"),
    (2, "Best performance"),
];

impl Spec {
    const fn windows(
        title: &'static str,
        detail: &'static str,
        editor: Editor,
        setting: Preference,
    ) -> Self {
        Self {
            title,
            detail,
            editor,
            backend: Backend::Windows(setting),
        }
    }

    pub(super) fn value_label(self, value: u32) -> String {
        match self.editor {
            Editor::Slider(_, _, unit) => format!("{value}{unit}"),
            Editor::Wheel if value == u32::MAX => "One page at a time".into(),
            Editor::Wheel => format!("{value} lines"),
            Editor::Choices(options) => options
                .iter()
                .find(|(candidate, _)| *candidate == value)
                .map_or_else(|| self.custom_label(value), |(_, label)| (*label).into()),
        }
    }

    fn custom_label(self, value: u32) -> String {
        match self.backend {
            Backend::Timeout(_, Timeout::Lid | Timeout::Button) => {
                format!("Windows value {value}")
            }
            Backend::Timeout(..) if value.is_multiple_of(60) => format!("{} minutes", value / 60),
            Backend::Timeout(..) => format!("{value} seconds"),
            Backend::Mode(..) => "Custom power mode".into(),
            Backend::Windows(..) => format!("Windows value {value}"),
        }
    }
}

impl Group {
    fn new(title: &'static str, settings: impl Into<Vec<Spec>>) -> Self {
        Self {
            title,
            settings: settings.into(),
        }
    }

    fn power(title: &'static str, source: Source, lid: bool) -> Self {
        let action = |title, detail, value, choices| Spec {
            title,
            detail,
            editor: Editor::Choices(choices),
            backend: Backend::Timeout(source, value),
        };
        let mut rows = vec![
            Spec {
                title: "Turn off the screen after",
                detail: "Time before the display turns off when the computer is idle.",
                editor: Editor::Choices(TIMEOUTS),
                backend: Backend::Timeout(source, Timeout::Screen),
            },
            Spec {
                title: "Put the computer to sleep after",
                detail: "Time before Windows sleeps when the computer is idle.",
                editor: Editor::Choices(TIMEOUTS),
                backend: Backend::Timeout(source, Timeout::Sleep),
            },
            Spec {
                title: "Power mode",
                detail: "Adjust the balance between responsiveness and energy use.",
                editor: Editor::Choices(POWER_MODES),
                backend: Backend::Mode(source),
            },
        ];
        rows.push(action(
            "When the power button is pressed",
            "What the computer does then.",
            Timeout::Button,
            ACTIONS,
        ));
        if lid {
            rows.push(action(
                "When the lid is closed",
                "What the computer does then.",
                Timeout::Lid,
                // A closed lid turns off the screen anyway.
                &ACTIONS[..4],
            ));
        }
        Self::new(title, rows)
    }
}

pub(super) fn settings(section: Section, has_battery: bool) -> Vec<Group> {
    use Editor::{Choices, Slider, Wheel};
    use Preference::*;

    match section {
        Section::Mouse => vec![
            Group::new(
                "Pointer and buttons",
                [
                    Spec::windows(
                        "Pointer speed",
                        "How far the pointer travels when you move the mouse.",
                        Slider(1, 20, ""),
                        PointerSpeed,
                    ),
                    Spec::windows(
                        "Primary mouse button",
                        "Choose the button used to select and open items.",
                        Choices(LEFT_RIGHT),
                        PrimaryButton,
                    ),
                    Spec::windows(
                        "Double-click interval",
                        "Maximum time between clicks that count as a double-click.",
                        Slider(100, 1000, " ms"),
                        DoubleClickTime,
                    ),
                    Spec::windows(
                        "Snap to the default button",
                        "Move the pointer to the default action in supported dialogs.",
                        Choices(OFF_ON),
                        SnapToDefault,
                    ),
                ],
            ),
            Group::new(
                "Scrolling",
                [
                    Spec::windows(
                        "Vertical wheel",
                        "Choose how much to scroll for each wheel step.",
                        Wheel,
                        WheelLines,
                    ),
                    Spec::windows(
                        "Horizontal wheel",
                        "Number of characters scrolled per tilt or horizontal wheel step.",
                        Slider(0, 100, ""),
                        WheelChars,
                    ),
                ],
            ),
        ],
        Section::Keyboard => vec![
            Group::new(
                "Key repeat",
                [
                    Spec::windows(
                        "Repeat delay",
                        "How long to hold a key before it begins repeating.",
                        Choices(REPEAT_DELAY),
                        RepeatDelay,
                    ),
                    Spec::windows(
                        "Repeat speed",
                        "How quickly a held key repeats. Higher values repeat faster.",
                        Slider(0, 31, ""),
                        RepeatRate,
                    ),
                ],
            ),
            Group::new(
                "Keyboard navigation",
                [Spec::windows(
                    "Always underline access keys",
                    "Underline menu shortcut letters in apps that follow the Windows setting.",
                    Choices(OFF_ON),
                    AccessKeys,
                )],
            ),
        ],
        Section::Accessibility => vec![
            Group::new(
                "Text and motion",
                [
                    Spec::windows(
                        "Text cursor thickness",
                        "Width of the insertion cursor in supported text fields.",
                        Slider(1, 20, " px"),
                        CaretWidth,
                    ),
                    Spec::windows(
                        "Font smoothing",
                        "Soften text edges in apps that use Windows font smoothing.",
                        Choices(OFF_ON),
                        FontSmoothing,
                    ),
                    Spec::windows(
                        "Animation effects",
                        "Allow animations in the content area of apps that follow the Windows setting.",
                        Choices(OFF_ON),
                        Animations,
                    ),
                ],
            ),
            Group::new(
                "Notifications",
                [Spec::windows(
                    "Notification display time",
                    "How long Windows notification banners stay visible.",
                    Slider(5, 300, " s"),
                    NotificationTime,
                )],
            ),
        ],
        Section::Power => {
            let lid = power::has_lid();
            let mut cards = vec![Group::power("Plugged in", Source::PluggedIn, lid)];
            if has_battery {
                cards.push(Group::power("On battery", Source::Battery, lid));
            }
            cards
        }
    }
}
