//! Every choice, page by page. The names on the left are ours, the schema and
//! key are where Cinnamon keeps the value.
use super::{
    Action, Card, INTERNET, Kind, MODE, Need, Number, Row, TIMER, always, forget_recent_files,
    has_battery, has_lid, no_battery, preview_night_light, saves_sleep, touch, touchpad,
    touchscreen,
};
use Kind::{Choice, Corner, Font, Gesture, Sound, Switch, Time, Together};

const CINNAMON: &str = "org.cinnamon";
const INTERFACE: &str = "org.cinnamon.desktop.interface";
const MOUSE: &str = "org.cinnamon.desktop.peripherals.mouse";
const TOUCHPAD: &str = "org.cinnamon.desktop.peripherals.touchpad";
const KEYBOARD: &str = "org.cinnamon.desktop.peripherals.keyboard";
const WINDOWS: &str = "org.cinnamon.desktop.wm.preferences";
const MUFFIN: &str = "org.cinnamon.muffin";
const COLOR: &str = "org.cinnamon.settings-daemon.plugins.color";
const POWER: &str = "org.cinnamon.settings-daemon.plugins.power";
const FONTS: &str = "org.cinnamon.settings-daemon.plugins.xsettings";
const SESSION: &str = "org.cinnamon.SessionManager";
const SOUNDS: &str = "org.cinnamon.sounds";
const VOLUME: &str = "org.cinnamon.desktop.sound";
const HELPERS: &str = "org.cinnamon.desktop.a11y.applications";
const HELP_KEYS: &str = "org.cinnamon.desktop.a11y.keyboard";
const HELP_MOUSE: &str = "org.cinnamon.desktop.a11y.mouse";
const ZOOM: &str = "org.cinnamon.desktop.a11y.magnifier";
const SCREEN_KEYS: &str = "org.cinnamon.keyboard";
const TOUCHES: &str = "org.cinnamon.gestures";
const PRIVACY: &str = "org.cinnamon.desktop.privacy";
const LAUNCHER: &str = "org.cinnamon.launcher";

const ON: &[&str] = &["true"];

const fn row(title: &'static str, schema: &'static str, key: &'static str, kind: Kind) -> Row {
    Row {
        title,
        detail: "",
        schema,
        key,
        kind,
        needs: None,
    }
}

const fn action(title: &'static str, action: &'static Action) -> Row {
    row(title, "", "", Kind::Button(action))
}

impl Row {
    const fn detail(mut self, detail: &'static str) -> Self {
        self.detail = detail;
        self
    }

    const fn needs(
        mut self,
        schema: &'static str,
        key: &'static str,
        values: &'static [&'static str],
    ) -> Self {
        self.needs = Some(Need {
            schema,
            key,
            values,
        });
        self
    }

    /// For rows that depend on a switch in the same place.
    const fn when(self, key: &'static str) -> Self {
        let schema = self.schema;
        self.needs(schema, key, ON)
    }
}

const fn number(min: f64, max: f64, step: f64, unit: &'static str) -> Kind {
    scaled(min, max, step, 1., unit)
}

const fn scaled(min: f64, max: f64, step: f64, factor: f64, unit: &'static str) -> Kind {
    Kind::Number(Number {
        min,
        max,
        step,
        factor,
        unit,
    })
}

const SPEED: Kind = scaled(-1., 1., 0.1, 10., "");

const fn card(title: &'static str, rows: &'static [Row]) -> Card {
    Card {
        title,
        note: "",
        rows,
        more: &[],
        only: always,
    }
}

impl Card {
    const fn more(mut self, more: &'static [Row]) -> Self {
        self.more = more;
        self
    }

    const fn only(mut self, only: fn() -> bool) -> Self {
        self.only = only;
        self
    }

    const fn note(mut self, note: &'static str) -> Self {
        self.note = note;
        self
    }
}

pub fn cards(id: &str) -> &'static [Card] {
    match id {
        "access" => ACCESS,
        "clock" => CLOCK,
        "display" => DISPLAY,
        "fonts" => FONT_PAGE,
        "gestures" => GESTURE_PAGE,
        "keyboard" => TYPING,
        "mouse" => POINTING,
        "multitasking" => WINDOW_PAGE,
        "notifications" => SIGNS,
        "power" => POWER_PAGE,
        "privacy" => PRIVACY_PAGE,
        "shell" => SHELL,
        "sound" => SOUND_PAGE,
        "themes" => LOOKS,
        _ => &[],
    }
}

const POINTING: &[Card] = &[
    card(
        "Pointer",
        &[
            row("Speed", MOUSE, "speed", SPEED),
            row(
                "Acceleration",
                MOUSE,
                "accel-profile",
                Choice(&[
                    ("default", "Automatic"),
                    ("adaptive", "Faster when you move fast"),
                    ("flat", "Same at every speed"),
                ]),
            ),
            row(
                "Size",
                INTERFACE,
                "cursor-size",
                number(16., 64., 4., " px"),
            ),
            row(
                "Show where it is when Ctrl is pressed",
                MOUSE,
                "locate-pointer",
                Switch,
            ),
        ],
    ),
    card(
        "Buttons",
        &[
            row(
                "Main button",
                MOUSE,
                "left-handed",
                Choice(&[("false", "Left"), ("true", "Right")]),
            ),
            row(
                "Double-click time",
                MOUSE,
                "double-click",
                number(100., 1000., 50., " ms"),
            ),
            row(
                "Try a double click",
                MOUSE,
                "double-click",
                Kind::DoubleClick,
            ),
            row(
                "Middle click pastes the selected text",
                INTERFACE,
                "gtk-enable-primary-paste",
                Switch,
            ),
        ],
    )
    .more(&[
        row(
            "Left and right together work as the middle button",
            MOUSE,
            "middle-click-emulation",
            Switch,
        ),
        row(
            "Distance before dragging starts",
            MOUSE,
            "drag-threshold",
            number(1., 40., 1., " px"),
        ),
    ]),
    card(
        "Wheel",
        &[row(
            "Reverse the direction",
            MOUSE,
            "natural-scroll",
            Switch,
        )],
    ),
    card(
        "Touchpad",
        &[
            row(
                "Touchpad",
                TOUCHPAD,
                "send-events",
                Choice(&[
                    ("enabled", "On"),
                    (
                        "disabled-on-external-mouse",
                        "Off while a mouse is connected",
                    ),
                    ("disabled", "Off"),
                ]),
            ),
            pad("Speed", "speed", SPEED),
            pad("Tap to click", "tap-to-click", Switch),
            pad("Pause while typing", "disable-while-typing", Switch),
            pad(
                "Scrolling",
                "two-finger-scrolling-enabled",
                Together(&[
                    (
                        "Two fingers",
                        &[
                            ("two-finger-scrolling-enabled", "true"),
                            ("edge-scrolling-enabled", "false"),
                        ],
                    ),
                    (
                        "Along the edge",
                        &[
                            ("two-finger-scrolling-enabled", "false"),
                            ("edge-scrolling-enabled", "true"),
                        ],
                    ),
                    (
                        "Off",
                        &[
                            ("two-finger-scrolling-enabled", "false"),
                            ("edge-scrolling-enabled", "false"),
                        ],
                    ),
                ]),
            ),
            pad("Content follows the fingers", "natural-scroll", Switch),
        ],
    )
    .more(&[
        pad(
            "Right click",
            "click-method",
            Choice(&[
                ("default", "Automatic"),
                ("areas", "Press the right corner"),
                ("fingers", "Press with two fingers"),
                ("none", "Off"),
            ]),
        ),
        pad("Tap and hold to drag", "tap-and-drag", Switch),
        pad(
            "Left and right together work as the middle button",
            "middle-click-emulation",
            Switch,
        ),
    ])
    .only(touchpad),
];

const fn pad(title: &'static str, key: &'static str, kind: Kind) -> Row {
    row(title, TOUCHPAD, key, kind).needs(
        TOUCHPAD,
        "send-events",
        &["enabled", "disabled-on-external-mouse"],
    )
}

const TYPING: &[Card] = &[card(
    "Typing",
    &[
        row("Repeat a key while it is held", KEYBOARD, "repeat", Switch),
        row(
            "Wait before repeating",
            KEYBOARD,
            "delay",
            number(100., 2000., 50., " ms"),
        )
        .when("repeat"),
        row(
            "Time between repeats",
            KEYBOARD,
            "repeat-interval",
            number(10., 500., 5., " ms"),
        )
        .when("repeat"),
        row("Blink the text cursor", INTERFACE, "cursor-blink", Switch),
        row(
            "Blinking time",
            INTERFACE,
            "cursor-blink-time",
            number(100., 2500., 100., " ms"),
        )
        .when("cursor-blink"),
    ],
)
.more(&[row(
    "Remember Num Lock until the next sign-in",
    KEYBOARD,
    "remember-numlock-state",
    Switch,
)])];

const TEXT_SIZE: Row = row(
    "Text size",
    INTERFACE,
    "text-scaling-factor",
    scaled(0.5, 3., 0.05, 100., " %"),
);

const ACCESS: &[Card] = &[
    card(
        "Seeing",
        &[
            TEXT_SIZE,
            row(
                "Read the screen aloud",
                HELPERS,
                "screen-reader-enabled",
                Switch,
            ),
            row(
                "Magnify the screen",
                HELPERS,
                "screen-magnifier-enabled",
                Switch,
            ),
            zoom("Magnification", "mag-factor", number(1., 15., 0.5, " ×")),
            row("Animations in apps", INTERFACE, "enable-animations", Switch),
        ],
    )
    .more(&[
        zoom(
            "Follow the pointer",
            "mouse-tracking",
            Choice(&[
                ("proportional", "Smoothly"),
                ("centered", "Keep it in the middle"),
                ("push", "Only at the edges"),
                ("none", "No"),
            ]),
        ),
        zoom("Magnify only around the pointer", "lens-mode", Switch),
        zoom(
            "Shape of that area",
            "lens-shape",
            Choice(&[
                ("square", "Square"),
                ("horizontal", "Wide strip"),
                ("vertical", "Tall strip"),
            ]),
        )
        .when("lens-mode"),
        zoom(
            "Part of the screen",
            "screen-position",
            Choice(&[
                ("full-screen", "All of it"),
                ("top-half", "Top half"),
                ("bottom-half", "Bottom half"),
                ("left-half", "Left half"),
                ("right-half", "Right half"),
            ]),
        )
        .needs(ZOOM, "lens-mode", &["false"]),
        zoom(
            "Keep moving past the screen edges",
            "scroll-at-edges",
            Switch,
        ),
        row(
            "Key for magnifying with the wheel",
            WINDOWS,
            "mouse-button-zoom-modifier",
            Choice(&[
                ("", "Off"),
                ("<Alt>", "Alt"),
                ("<Super>", "Super"),
                ("<Control>", "Ctrl"),
                ("<Shift>", "Shift"),
            ]),
        ),
    ]),
    card(
        "Typing",
        &[
            row(
                "On-screen keyboard",
                HELPERS,
                "screen-keyboard-enabled",
                Switch,
            ),
            row("Sticky keys", HELP_KEYS, "stickykeys-enable", Switch)
                .detail("Press the keys of a shortcut one after the other."),
            row("Slow keys", HELP_KEYS, "slowkeys-enable", Switch)
                .detail("A key counts only when it is held for a moment."),
            row("Bounce keys", HELP_KEYS, "bouncekeys-enable", Switch)
                .detail("Fast repeated presses of a key count once."),
            row(
                "Show when Caps Lock or Num Lock changes",
                HELP_KEYS,
                "togglekeys-enable-osd",
                Switch,
            ),
        ],
    )
    .more(&[
        row(
            "On-screen keyboard appears",
            SCREEN_KEYS,
            "activation-mode",
            Choice(&[
                ("accessible", "When a text field is chosen"),
                ("on-demand", "When it is asked for"),
            ]),
        )
        .needs(HELPERS, "screen-keyboard-enabled", ON),
        row(
            "Its place",
            SCREEN_KEYS,
            "keyboard-position",
            Choice(&[("bottom", "Bottom"), ("top", "Top")]),
        )
        .needs(HELPERS, "screen-keyboard-enabled", ON),
        row(
            "Its size",
            SCREEN_KEYS,
            "keyboard-size",
            Choice(&[
                ("3", "A third of the screen"),
                ("4", "A quarter of the screen"),
            ]),
        )
        .needs(HELPERS, "screen-keyboard-enabled", ON),
        row(
            "Two keys at once turn sticky keys off",
            HELP_KEYS,
            "stickykeys-two-key-off",
            Switch,
        )
        .when("stickykeys-enable"),
        row(
            "Sound for each sticky key",
            HELP_KEYS,
            "stickykeys-modifier-beep",
            Switch,
        )
        .when("stickykeys-enable"),
        row(
            "Slow keys: hold for",
            HELP_KEYS,
            "slowkeys-delay",
            number(0., 500., 10., " ms"),
        )
        .when("slowkeys-enable"),
        row(
            "Slow keys: sound when pressed",
            HELP_KEYS,
            "slowkeys-beep-press",
            Switch,
        )
        .when("slowkeys-enable"),
        row(
            "Slow keys: sound when it counts",
            HELP_KEYS,
            "slowkeys-beep-accept",
            Switch,
        )
        .when("slowkeys-enable"),
        row(
            "Slow keys: sound when it does not count",
            HELP_KEYS,
            "slowkeys-beep-reject",
            Switch,
        )
        .when("slowkeys-enable"),
        row(
            "Bounce keys: ignore repeats for",
            HELP_KEYS,
            "bouncekeys-delay",
            number(0., 900., 10., " ms"),
        )
        .when("bouncekeys-enable"),
        row(
            "Bounce keys: sound when it does not count",
            HELP_KEYS,
            "bouncekeys-beep-reject",
            Switch,
        )
        .when("bouncekeys-enable"),
        row(
            "Sound when Caps Lock or Num Lock changes",
            HELP_KEYS,
            "togglekeys-enable-beep",
            Switch,
        ),
        row(
            "Sound for on",
            HELP_KEYS,
            "togglekeys-sound-on",
            Sound(None),
        )
        .when("togglekeys-enable-beep"),
        row(
            "Sound for off",
            HELP_KEYS,
            "togglekeys-sound-off",
            Sound(None),
        )
        .when("togglekeys-enable-beep"),
    ]),
    card(
        "Pointing",
        &[
            row(
                "Move the pointer with the number keys",
                HELP_KEYS,
                "mousekeys-enable",
                Switch,
            ),
            row(
                "Hold the button for a right click",
                HELP_MOUSE,
                "secondary-click-enabled",
                Switch,
            ),
            row(
                "Click by keeping the pointer still",
                HELP_MOUSE,
                "dwell-click-enabled",
                Switch,
            ),
        ],
    )
    .more(&[
        row(
            "Number keys: wait before moving",
            HELP_KEYS,
            "mousekeys-init-delay",
            number(10., 2000., 10., " ms"),
        )
        .when("mousekeys-enable"),
        row(
            "Number keys: time to full speed",
            HELP_KEYS,
            "mousekeys-accel-time",
            number(10., 2000., 10., " ms"),
        )
        .when("mousekeys-enable"),
        row(
            "Number keys: full speed",
            HELP_KEYS,
            "mousekeys-max-speed",
            number(1., 500., 1., ""),
        )
        .when("mousekeys-enable"),
        row(
            "Right click: hold for",
            HELP_MOUSE,
            "secondary-click-time",
            number(0.5, 3., 0.1, " s"),
        )
        .when("secondary-click-enabled"),
        row(
            "Keeping still: wait for",
            HELP_MOUSE,
            "dwell-time",
            number(0.2, 3., 0.1, " s"),
        )
        .when("dwell-click-enabled"),
        row(
            "Keeping still: movement that is ignored",
            HELP_MOUSE,
            "dwell-threshold",
            number(1., 30., 1., " px"),
        )
        .when("dwell-click-enabled"),
    ]),
    card(
        "Alerts",
        &[
            row("Flash the screen", WINDOWS, "visual-bell", Switch),
            row("Play a sound", WINDOWS, "audible-bell", Switch),
        ],
    )
    .more(&[
        row(
            "What flashes",
            WINDOWS,
            "visual-bell-type",
            Choice(&[
                ("fullscreen-flash", "The whole screen"),
                ("frame-flash", "The window's title bar"),
            ]),
        )
        .when("visual-bell"),
        row("Alert sound", WINDOWS, "bell-sound", Sound(None)).when("audible-bell"),
    ]),
];

const fn zoom(title: &'static str, key: &'static str, kind: Kind) -> Row {
    row(title, ZOOM, key, kind).needs(HELPERS, "screen-magnifier-enabled", ON)
}

const CLOCK: &[Card] = &[card(
    "Calendar",
    &[row(
        "The week starts on",
        INTERFACE,
        "first-day-of-week",
        Choice(&[
            ("7", "As in your region"),
            ("1", "Monday"),
            ("0", "Sunday"),
            ("6", "Saturday"),
        ]),
    )],
)];

const DISPLAY: &[Card] = &[
    card(
        "Night light",
        &[
            row(
                "Warmer colors at night",
                COLOR,
                "night-light-enabled",
                Switch,
            ),
            row(
                "Warmth",
                COLOR,
                "night-light-temperature",
                number(1700., 6500., 100., " K"),
            )
            .detail("Lower is warmer.")
            .when("night-light-enabled"),
            row(
                "When",
                COLOR,
                "night-light-schedule-mode",
                Choice(&[
                    ("auto", "Sunset to sunrise"),
                    ("manual", "At set times"),
                    ("always", "Always"),
                ]),
            )
            .when("night-light-enabled"),
            row("From", COLOR, "night-light-schedule-from", Time).needs(
                COLOR,
                "night-light-schedule-mode",
                &["manual"],
            ),
            row("To", COLOR, "night-light-schedule-to", Time).needs(
                COLOR,
                "night-light-schedule-mode",
                &["manual"],
            ),
            action(
                "See how it looks",
                &Action {
                    label: "Show for ten seconds",
                    ask: "",
                    run: preview_night_light,
                },
            ),
        ],
    ),
    card(
        "Scaling",
        &[
            row(
                "Allow sizes between 100 % and 200 %",
                MUFFIN,
                "experimental-features",
                Choice(&[
                    ("@as []", "No"),
                    (
                        "['scale-monitor-framebuffer', 'x11-randr-fractional-scaling']",
                        "Yes",
                    ),
                ]),
            )
            .detail("Experimental. It can cost some speed."),
            row(
                "How they are made",
                "org.cinnamon.muffin.x11",
                "fractional-scale-mode",
                Choice(&[
                    ("scale-ui-down", "Sharper, uses more power"),
                    ("scale-up", "Faster, a little softer"),
                ]),
            )
            .needs(
                MUFFIN,
                "experimental-features",
                &["['scale-monitor-framebuffer', 'x11-randr-fractional-scaling']"],
            ),
        ],
    ),
    card(
        "Turning the screen",
        &[row(
            "Keep the picture from turning with the computer",
            "org.cinnamon.settings-daemon.peripherals.touchscreen",
            "orientation-lock",
            Switch,
        )],
    )
    .only(touchscreen),
];

const FONT_PAGE: &[Card] = &[
    card(
        "Text",
        &[
            TEXT_SIZE,
            row("Menus and buttons", INTERFACE, "font-name", Font),
            row("Title bars", WINDOWS, "titlebar-font", Font),
            row(
                "Documents",
                "org.gnome.desktop.interface",
                "document-font-name",
                Font,
            ),
            row(
                "Fixed width",
                "org.gnome.desktop.interface",
                "monospace-font-name",
                Font,
            )
            .detail("For code and terminals."),
        ],
    ),
    card(
        "Sharpness",
        &[
            row(
                "Smooth edges",
                FONTS,
                "antialiasing",
                Choice(&[
                    ("rgba", "For flat screens"),
                    ("grayscale", "Without color"),
                    ("none", "Off"),
                ]),
            ),
            row(
                "Fit letters to the pixels",
                FONTS,
                "hinting",
                Choice(&[
                    ("none", "No"),
                    ("slight", "A little"),
                    ("medium", "More"),
                    ("full", "Fully"),
                ]),
            ),
        ],
    )
    .more(&[row(
        "Order of the screen's colors",
        FONTS,
        "rgba-order",
        Choice(&[
            ("rgb", "Red, green, blue"),
            ("bgr", "Blue, green, red"),
            ("vrgb", "Red on top"),
            ("vbgr", "Blue on top"),
            ("rgba", "Automatic"),
        ]),
    )
    .needs(FONTS, "antialiasing", &["rgba"])]),
];

const LOOKS: &[Card] = &[card(
    "Menus and scroll bars",
    &[
        row("Icons in menus", FONTS, "menus-have-icons", Switch),
        row("Icons on buttons", FONTS, "buttons-have-icons", Switch),
        row(
            "Hide scroll bars until they are used",
            INTERFACE,
            "gtk-overlay-scrollbars",
            Switch,
        ),
    ],
)];

const SIGNS: &[Card] = &[card(
    "On the screen",
    &[row(
        "Show changes of volume and brightness",
        CINNAMON,
        "show-media-keys-osd",
        Switch,
    )],
)];

const TIMES: Kind = Choice(&[
    ("60", "1 minute"),
    ("120", "2 minutes"),
    ("180", "3 minutes"),
    ("300", "5 minutes"),
    ("600", "10 minutes"),
    ("900", "15 minutes"),
    ("1200", "20 minutes"),
    ("1800", "30 minutes"),
    ("2700", "45 minutes"),
    ("3600", "1 hour"),
    ("7200", "2 hours"),
    ("10800", "3 hours"),
    ("14400", "4 hours"),
    ("0", "Never"),
]);

const LID: Kind = Choice(&[
    ("suspend", "Sleep"),
    ("hibernate", "Hibernate"),
    ("shutdown", "Shut down"),
    ("blank", "Lock the screen"),
    ("nothing", "Do nothing"),
]);

const POWER_BUTTON: Kind = Choice(&[
    ("interactive", "Ask"),
    ("suspend", "Sleep"),
    ("hibernate", "Hibernate"),
    ("shutdown", "Shut down"),
    ("blank", "Lock the screen"),
    ("nothing", "Do nothing"),
]);

const SCREEN_OFF: &str = "Turn off the screen after";
const SLEEP: &str = "Sleep after";

const PLUGGED_IN: &[Row] = &[
    row(SCREEN_OFF, TIMER, "screen-ac", TIMES),
    row(SLEEP, TIMER, "sleep-ac", TIMES),
];

const POWER_PAGE: &[Card] = &[
    card(
        "Power mode",
        &[row(
            "Use the computer's power for",
            MODE,
            "active",
            Choice(&[
                ("power-saver", "Long battery life"),
                ("balanced", "Balance"),
                ("performance", "Speed"),
            ]),
        )],
    ),
    card("Screen and sleep", PLUGGED_IN).only(no_battery),
    card("Plugged in", PLUGGED_IN).only(has_battery),
    card(
        "On battery",
        &[
            row(SCREEN_OFF, TIMER, "screen-battery", TIMES),
            row(SLEEP, TIMER, "sleep-battery", TIMES),
            row(
                "Dim the screen when idle",
                POWER,
                "idle-dim-battery",
                Switch,
            ),
            row(
                "Dim after",
                POWER,
                "idle-dim-time",
                Choice(&[
                    ("30", "30 seconds"),
                    ("60", "1 minute"),
                    ("90", "90 seconds"),
                    ("120", "2 minutes"),
                    ("300", "5 minutes"),
                    ("600", "10 minutes"),
                ]),
            )
            .when("idle-dim-battery"),
            row(
                "Dim to",
                POWER,
                "idle-brightness",
                Choice(&[
                    ("5", "5 %"),
                    ("10", "10 %"),
                    ("30", "30 %"),
                    ("50", "50 %"),
                    ("75", "75 %"),
                ]),
            )
            .when("idle-dim-battery"),
            row(
                "When it is almost empty",
                POWER,
                "critical-battery-action",
                Choice(&[
                    ("suspend", "Sleep"),
                    ("hibernate", "Hibernate"),
                    ("shutdown", "Shut down"),
                    ("nothing", "Do nothing"),
                ]),
            ),
        ],
    )
    .only(has_battery),
    card(
        "Closing the lid",
        &[
            row("Plugged in", POWER, "lid-close-ac-action", LID),
            row("On battery", POWER, "lid-close-battery-action", LID),
            row(
                "Also with another screen connected",
                POWER,
                "lid-close-suspend-with-external-monitor",
                Switch,
            ),
        ],
    )
    .only(has_lid),
    card(
        "Power button",
        &[row(
            "When it is pressed",
            POWER,
            "button-power",
            POWER_BUTTON,
        )],
    ),
    card(
        "Kind of sleep",
        &[row(
            "While sleeping",
            SESSION,
            "prefer-hybrid-sleep",
            Together(&[
                (
                    "Keep everything in memory",
                    &[
                        ("prefer-hybrid-sleep", "false"),
                        ("suspend-then-hibernate", "false"),
                    ],
                ),
                (
                    "Also save it to the disk",
                    &[
                        ("prefer-hybrid-sleep", "true"),
                        ("suspend-then-hibernate", "false"),
                    ],
                ),
                (
                    "Hibernate after a while",
                    &[
                        ("prefer-hybrid-sleep", "false"),
                        ("suspend-then-hibernate", "true"),
                    ],
                ),
            ]),
        )],
    )
    .only(saves_sleep),
    card(
        "Signing out and shutting down",
        &[
            row("Ask first", SESSION, "logout-prompt", Switch),
            row(
                "Go ahead without an answer",
                SESSION,
                "quit-delay-toggle",
                Switch,
            )
            .when("logout-prompt"),
            row(
                "Wait for",
                SESSION,
                "quit-time-delay",
                Choice(&[
                    ("10", "10 seconds"),
                    ("30", "30 seconds"),
                    ("60", "1 minute"),
                    ("120", "2 minutes"),
                    ("300", "5 minutes"),
                ]),
            )
            .when("quit-delay-toggle"),
        ],
    ),
    card(
        "Low battery notices",
        &[
            row(
                "Keyboards",
                POWER,
                "power-notifications-for-keyboard",
                Switch,
            ),
            row("Mice", POWER, "power-notifications-for-mouse", Switch),
            row(
                "Other devices",
                POWER,
                "power-notifications-for-other-devices",
                Switch,
            ),
        ],
    ),
];

const PRIVACY_PAGE: &[Card] = &[
    card(
        "Recent files",
        &[
            row(
                "Remember opened files",
                PRIVACY,
                "remember-recent-files",
                Switch,
            ),
            row(
                "Forget them after",
                PRIVACY,
                "recent-files-max-age",
                Choice(&[
                    ("1", "1 day"),
                    ("7", "7 days"),
                    ("30", "30 days"),
                    ("90", "90 days"),
                    ("365", "1 year"),
                    ("-1", "Never"),
                ]),
            )
            .when("remember-recent-files"),
            action(
                "The list as it is now",
                &Action {
                    label: "Forget all",
                    ask: "Apps will no longer show the files you opened. The files stay.",
                    run: forget_recent_files,
                },
            ),
        ],
    ),
    card(
        "Internet",
        &[row(
            "Check now and then if the connection works",
            INTERNET,
            "check",
            Switch,
        )
        .detail("Also finds sign-in pages of public networks. It asks a server of your system.")],
    ),
];

const SHELL: &[Card] = &[card(
    "Memory",
    &[
        row(
            "Restart the desktop when it uses too much memory",
            LAUNCHER,
            "memory-limit-enabled",
            Switch,
        )
        .detail("Open windows stay."),
        row(
            "Too much is",
            LAUNCHER,
            "memory-limit",
            number(1024., 16384., 256., " MB"),
        )
        .when("memory-limit-enabled"),
        row(
            "Check every",
            LAUNCHER,
            "check-frequency",
            Choice(&[
                ("60", "minute"),
                ("300", "5 minutes"),
                ("900", "15 minutes"),
                ("3600", "hour"),
            ]),
        )
        .when("memory-limit-enabled"),
    ],
)];

const SOUND_PAGE: &[Card] = &[card(
    "Sounds for",
    &[
        sound("Notifications", "notification-file", "notification-enabled"),
        row(
            "Changing the volume",
            VOLUME,
            "volume-sound-file",
            Sound(Some("volume-sound-enabled")),
        ),
        sound("Connecting a device", "plug-file", "plug-enabled"),
        sound("Removing a device", "unplug-file", "unplug-enabled"),
    ],
)
.more(&[
    sound("Signing in", "login-file", "login-enabled"),
    sound("Signing out", "logout-file", "logout-enabled"),
    sound("Switching workspace", "switch-file", "switch-enabled"),
    sound("Opening a window", "map-file", "map-enabled"),
    sound("Closing a window", "close-file", "close-enabled"),
    sound("Minimizing a window", "minimize-file", "minimize-enabled"),
    sound("Maximizing a window", "maximize-file", "maximize-enabled"),
    sound(
        "Restoring a window",
        "unmaximize-file",
        "unmaximize-enabled",
    ),
    sound("Snapping a window", "tile-file", "tile-enabled"),
])];

const fn sound(title: &'static str, file: &'static str, switch: &'static str) -> Row {
    row(title, SOUNDS, file, Sound(Some(switch)))
}

const TITLE_CLICK: Kind = Choice(&[
    ("none", "Nothing"),
    ("toggle-maximize", "Maximize or restore"),
    ("toggle-maximize-horizontally", "Full width"),
    ("toggle-maximize-vertically", "Full height"),
    ("minimize", "Minimize"),
    ("toggle-shade", "Roll up"),
    ("lower", "Move behind the others"),
    ("toggle-above", "Keep on top"),
    ("toggle-stuck", "Show on all workspaces"),
    ("menu", "Open the window menu"),
]);

const OPENING: Kind = Choice(&[
    ("traditional", "Zoom"),
    ("fly", "Fly"),
    ("move", "Move"),
    ("none", "None"),
]);

const WINDOW_PAGE: &[Card] = &[
    card(
        "Placing windows",
        &[
            row(
                "Snap windows at the screen edges",
                MUFFIN,
                "edge-tiling",
                Switch,
            ),
            row(
                "Fill the screen at the top edge",
                MUFFIN,
                "tile-maximize",
                Switch,
            )
            .when("edge-tiling"),
            row(
                "New windows open",
                MUFFIN,
                "placement-mode",
                Choice(&[
                    ("automatic", "Where there is room"),
                    ("center", "In the middle"),
                    ("pointer", "At the pointer"),
                    ("manual", "Where you put them"),
                ]),
            ),
            row(
                "Move a window from anywhere while holding",
                WINDOWS,
                "mouse-button-modifier",
                Choice(&[
                    ("", "Off"),
                    ("<Alt>", "Alt"),
                    ("<Super>", "Super"),
                    ("<Control>", "Ctrl"),
                ]),
            ),
        ],
    )
    .more(&[
        row(
            "Keep dialogs attached to their window",
            MUFFIN,
            "attach-modal-dialogs",
            Switch,
        ),
        row(
            "Width of the edge for resizing",
            MUFFIN,
            "draggable-border-width",
            number(2., 64., 1., " px"),
        ),
        row(
            "Faster full-screen apps",
            MUFFIN,
            "unredirect-fullscreen-windows",
            Switch,
        )
        .detail("Can help games. Turn it off if the picture tears."),
    ]),
    card(
        "Title bars",
        &[
            row(
                "Buttons",
                WINDOWS,
                "button-layout",
                Choice(&[
                    (":minimize,maximize,close", "All, on the right"),
                    ("close,maximize,minimize:", "All, on the left"),
                    (":close", "Only close, on the right"),
                    ("close:", "Only close, on the left"),
                    ("close:minimize,maximize", "Close on the left, others right"),
                ]),
            ),
            row(
                "Double click",
                WINDOWS,
                "action-double-click-titlebar",
                TITLE_CLICK,
            ),
        ],
    )
    .more(&[
        row(
            "Middle click",
            WINDOWS,
            "action-middle-click-titlebar",
            TITLE_CLICK,
        ),
        row(
            "Right click",
            WINDOWS,
            "action-right-click-titlebar",
            TITLE_CLICK,
        ),
        row(
            "Wheel",
            WINDOWS,
            "action-scroll-titlebar",
            Choice(&[
                ("none", "Nothing"),
                ("shade", "Roll up or down"),
                ("opacity", "Make see-through"),
            ]),
        ),
        row(
            "Least visible",
            WINDOWS,
            "min-window-opacity",
            number(5., 100., 5., " %"),
        )
        .needs(WINDOWS, "action-scroll-titlebar", &["opacity"]),
    ]),
    card(
        "Active window",
        &[
            row(
                "Choose a window by",
                WINDOWS,
                "focus-mode",
                Choice(&[
                    ("click", "Clicking it"),
                    ("sloppy", "Pointing at it"),
                    ("mouse", "Pointing at it, none on the desktop"),
                ]),
            ),
            row(
                "Bring it to the front by itself",
                WINDOWS,
                "auto-raise",
                Switch,
            )
            .needs(WINDOWS, "focus-mode", &["sloppy", "mouse"]),
        ],
    )
    .more(&[
        row(
            "New windows started from a terminal",
            WINDOWS,
            "focus-new-windows",
            Choice(&[("smart", "Become active"), ("strict", "Stay behind")]),
        ),
        row(
            "Bring windows that ask for attention here",
            MUFFIN,
            "bring-windows-to-current-workspace",
            Switch,
        )
        .detail("Instead of going to their workspace."),
    ]),
    card(
        "Switching with Alt and Tab",
        &[
            row(
                "Show",
                CINNAMON,
                "alttab-switcher-style",
                Choice(&[
                    ("icons", "Icons"),
                    ("icons+thumbnails", "Icons and small pictures"),
                    ("icons+preview", "Icons and the window"),
                    ("preview", "The window"),
                    ("coverflow", "A row of windows"),
                    ("timeline", "A stack of windows"),
                ]),
            ),
            row(
                "Windows of all workspaces",
                CINNAMON,
                "alttab-switcher-show-all-workspaces",
                Switch,
            ),
        ],
    )
    .more(&[
        row(
            "Minimized windows last",
            CINNAMON,
            "alttab-minimized-aware",
            Switch,
        ),
        row(
            "Only windows on this screen",
            CINNAMON,
            "alttab-switcher-show-current-monitor",
            Switch,
        ),
        row(
            "Always on the main screen",
            CINNAMON,
            "alttab-switcher-enforce-primary-monitor",
            Switch,
        ),
        row(
            "Move the pointer to the chosen window",
            CINNAMON,
            "alttab-switcher-warp-mouse-pointer",
            Switch,
        ),
        row(
            "Wait before it shows",
            CINNAMON,
            "alttab-switcher-delay",
            number(0., 1000., 50., " ms"),
        ),
    ]),
    card(
        "Workspaces",
        &[
            row(
                "How many",
                WINDOWS,
                "num-workspaces",
                number(1., 12., 1., ""),
            ),
            row(
                "Go from the last to the first",
                MUFFIN,
                "workspace-cycle",
                Switch,
            ),
            row(
                "Show the name when switching",
                CINNAMON,
                "workspace-osd-visible",
                Switch,
            ),
        ],
    )
    .more(&[
        row(
            "Only on the main screen",
            MUFFIN,
            "workspaces-only-on-primary",
            Switch,
        )
        .detail("Starts after the next sign-in."),
        row(
            "Overview as a grid",
            CINNAMON,
            "workspace-expo-view-as-grid",
            Switch,
        ),
        row(
            "Overview always on the main screen",
            CINNAMON,
            "workspace-expo-primary-monitor",
            Switch,
        ),
    ]),
    card(
        "Screen corners",
        &[
            row("Top left", CINNAMON, "hotcorner-layout", Corner(0)),
            row("Top right", CINNAMON, "hotcorner-layout", Corner(1)),
            row("Bottom left", CINNAMON, "hotcorner-layout", Corner(2)),
            row("Bottom right", CINNAMON, "hotcorner-layout", Corner(3)),
            row(
                "Also over full-screen apps",
                CINNAMON,
                "hotcorner-fullscreen",
                Switch,
            ),
        ],
    )
    .note("Move the pointer into a corner to start something."),
    card(
        "Effects",
        &[
            row(
                "Animate windows and the desktop",
                CINNAMON,
                "desktop-effects-workspace",
                Switch,
            ),
            effect("Speed", "window-effect-speed", EFFECT_SPEED),
        ],
    )
    .more(&[
        effect("Dialogs", "desktop-effects-on-dialogs", Switch),
        effect("Menus", "desktop-effects-on-menus", Switch),
        effect("Windows", "desktop-effects", Switch),
        window_effect("Opening", "desktop-effects-map", OPENING),
        window_effect(
            "Closing",
            "desktop-effects-close",
            Choice(&[("traditional", "Zoom"), ("fly", "Fly"), ("none", "None")]),
        ),
        window_effect(
            "Minimizing",
            "desktop-effects-minimize",
            Choice(&[
                ("traditional", "Zoom"),
                ("fly", "Fly"),
                ("fade", "Fade"),
                ("none", "None"),
            ]),
        ),
        window_effect(
            "Resizing and snapping",
            "desktop-effects-change-size",
            Switch,
        ),
        effect("When signing in", "startup-animation", Switch),
        effect("Soft edges on long lists", "enable-vfade", Switch),
    ]),
];

const EFFECT_SPEED: Kind = Choice(&[("0", "Slow"), ("1", "Normal"), ("2", "Fast")]);

const fn effect(title: &'static str, key: &'static str, kind: Kind) -> Row {
    row(title, CINNAMON, key, kind).when("desktop-effects-workspace")
}

const fn window_effect(title: &'static str, key: &'static str, kind: Kind) -> Row {
    row(title, CINNAMON, key, kind).when("desktop-effects")
}

/// What a corner can do. Anything else is a command.
pub const CORNERS: &[(&str, &str)] = &[
    ("expo", "Show all workspaces"),
    ("scale", "Show all windows"),
    ("desktop", "Show the desktop"),
];

const GESTURE_PAGE: &[Card] = &[
    card(
        "Fingers",
        &[
            row("Use finger movements", TOUCHES, "enabled", Switch),
            row(
                "Swipe distance",
                TOUCHES,
                "swipe-percent-threshold",
                number(20., 80., 5., " %"),
            )
            .when("enabled"),
            row(
                "Pinch distance",
                TOUCHES,
                "pinch-percent-threshold",
                number(20., 80., 5., " %"),
            )
            .when("enabled"),
        ],
    )
    .only(touch),
    card(
        "Three fingers",
        &[
            gesture("Swipe left", "swipe-left-3"),
            gesture("Swipe right", "swipe-right-3"),
            gesture("Swipe up", "swipe-up-3"),
            gesture("Swipe down", "swipe-down-3"),
            gesture("Pinch in", "pinch-in-3"),
            gesture("Pinch out", "pinch-out-3"),
        ],
    )
    .only(touch),
    card(
        "Four fingers",
        &[
            gesture("Swipe left", "swipe-left-4"),
            gesture("Swipe right", "swipe-right-4"),
            gesture("Swipe up", "swipe-up-4"),
            gesture("Swipe down", "swipe-down-4"),
            gesture("Pinch in", "pinch-in-4"),
            gesture("Pinch out", "pinch-out-4"),
        ],
    )
    .only(touch),
    card(
        "Two fingers",
        &[
            gesture("Pinch in", "pinch-in-2"),
            gesture("Pinch out", "pinch-out-2"),
        ],
    )
    .only(touch),
    card(
        "On the touchscreen",
        &[
            gesture("Tap with two fingers", "tap-2"),
            gesture("Tap with three fingers", "tap-3"),
            gesture("Tap with four fingers", "tap-4"),
            gesture("Tap with five fingers", "tap-5"),
        ],
    )
    .more(&[
        gesture("Two fingers left", "swipe-left-2"),
        gesture("Two fingers right", "swipe-right-2"),
        gesture("Two fingers up", "swipe-up-2"),
        gesture("Two fingers down", "swipe-down-2"),
        gesture("Five fingers left", "swipe-left-5"),
        gesture("Five fingers right", "swipe-right-5"),
        gesture("Five fingers up", "swipe-up-5"),
        gesture("Five fingers down", "swipe-down-5"),
        gesture("Five fingers together", "pinch-in-5"),
        gesture("Five fingers apart", "pinch-out-5"),
    ])
    .only(touchscreen),
];

const fn gesture(title: &'static str, key: &'static str) -> Row {
    row(title, TOUCHES, key, Gesture).when("enabled")
}

pub const GESTURES: &[(&str, &str)] = &[
    ("", "Nothing"),
    ("WORKSPACE_NEXT", "Next workspace"),
    ("WORKSPACE_PREVIOUS", "Previous workspace"),
    ("TOGGLE_EXPO", "Show all workspaces"),
    ("TOGGLE_OVERVIEW", "Show all windows"),
    ("TOGGLE_DESKTOP", "Show the desktop"),
    ("MINIMIZE", "Minimize the window"),
    ("MAXIMIZE", "Maximize the window"),
    ("CLOSE", "Close the window"),
    ("FULLSCREEN", "Full screen"),
    ("UNFULLSCREEN", "Leave full screen"),
    (
        "WINDOW_WORKSPACE_NEXT",
        "Move the window to the next workspace",
    ),
    (
        "WINDOW_WORKSPACE_PREVIOUS",
        "Move the window to the previous workspace",
    ),
    ("PUSH_TILE_LEFT", "Snap the window left"),
    ("PUSH_TILE_RIGHT", "Snap the window right"),
    ("PUSH_TILE_UP", "Snap the window up"),
    ("PUSH_TILE_DOWN", "Snap the window down"),
    ("VOLUME_UP", "Louder"),
    ("VOLUME_DOWN", "Quieter"),
    ("TOGGLE_MUTE", "Sound on or off"),
    ("MEDIA_PLAY_PAUSE", "Play or pause"),
    ("MEDIA_NEXT", "Next track"),
    ("MEDIA_PREVIOUS", "Previous track"),
    ("ZOOM_IN", "Magnify"),
    ("ZOOM_OUT", "Magnify less"),
    ("EXEC", "Run a command"),
];
