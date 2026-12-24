use super::{
    Section,
    power::{Source, Timeout},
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
#[cfg(target_os = "linux")]
pub(super) const WITHOUT_PERFORMANCE: &[(u32, &str)] =
    &[(0, "Best power efficiency"), (1, "Balanced")];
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
            Backend::Timeout(..) if value.is_multiple_of(60) => format!("{} minutes", value / 60),
            Backend::Timeout(..) => format!("{value} seconds"),
            Backend::Mode(..) => "Custom power mode".into(),
            Backend::Windows(..) => format!("{} value {value}", shellwiz::OS),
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

    fn power(title: &'static str, source: Source) -> Self {
        Self::new(
            title,
            [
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
            ],
        )
    }
}

pub(super) fn settings(section: Section, has_battery: bool) -> Vec<Group> {
    #[cfg_attr(windows, allow(unused_mut))]
    let mut groups = windows_settings(section, has_battery);
    #[cfg(target_os = "linux")]
    linux(&mut groups);
    groups
}

/// Linux desktops keep some of these in other units, and have a few of their own.
#[cfg(target_os = "linux")]
fn linux(groups: &mut [Group]) {
    use Editor::{Choices, Slider};
    use Preference::*;

    const DIRECTION: &[(u32, &str)] = &[(0, "Standard"), (1, "Natural")];
    let gnome = crate::control::desktop() == crate::control::Desktop::Gnome;
    for group in groups {
        for spec in &mut group.settings {
            match spec.backend {
                Backend::Windows(PointerSpeed) => {
                    spec.detail = "How far the mouse pointer travels. 10 is the standard speed.";
                    spec.editor = Slider(0, 20, "");
                }
                Backend::Windows(RepeatDelay) => spec.editor = Slider(100, 2000, " ms"),
                Backend::Windows(RepeatRate) => {
                    spec.title = "Repeat interval";
                    spec.detail = "Time between repeats of a held key. Lower values repeat faster.";
                    spec.editor = Slider(10, 500, " ms");
                }
                Backend::Windows(Animations) => {
                    spec.detail = "Allow animations in apps that follow the desktop setting.";
                }
                Backend::Windows(FontSmoothing) => {
                    spec.detail = "Soften text edges in apps that follow the desktop setting.";
                }
                Backend::Windows(NotificationTime) => {
                    spec.detail = "How long notifications stay visible.";
                    spec.editor = Slider(1, 60, " s");
                }
                Backend::Timeout(_, Timeout::Screen) if gnome => {
                    spec.detail = "Idle time before the screen turns off, on any power source.";
                }
                Backend::Timeout(_, Timeout::Sleep) => {
                    spec.detail = "Time before the computer sleeps when it is idle.";
                }
                Backend::Mode(_) => {
                    spec.detail = "One mode for the whole computer, plugged in or not.";
                }
                _ => {}
            }
        }
        match group.title {
            "Scrolling" => group.settings.push(Spec::windows(
                "Scroll direction",
                "Natural reverses the wheel, as on a touchscreen.",
                Choices(DIRECTION),
                NaturalScroll,
            )),
            "Text and motion" => group.settings.insert(
                0,
                Spec::windows(
                    "Text cursor blinking",
                    "Blink the insertion cursor in text fields.",
                    Choices(OFF_ON),
                    CursorBlink,
                ),
            ),
            _ => {}
        }
    }
}

fn windows_settings(section: Section, has_battery: bool) -> Vec<Group> {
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
            let mut cards = vec![Group::power("Plugged in", Source::PluggedIn)];
            if has_battery {
                cards.push(Group::power("On battery", Source::Battery));
            }
            cards
        }
    }
}
