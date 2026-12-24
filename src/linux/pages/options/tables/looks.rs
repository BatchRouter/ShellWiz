//! Date and time, display, fonts, themes and notifications.

use super::*;

pub(super) const CLOCK: &[Card] = &[card(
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

pub(super) const DISPLAY: &[Card] = &[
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

pub(super) const FONT_PAGE: &[Card] = &[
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

pub(super) const LOOKS: &[Card] = &[card(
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

pub(super) const SIGNS: &[Card] = &[card(
    "On the screen",
    &[row(
        "Show changes of volume and brightness",
        CINNAMON,
        "show-media-keys-osd",
        Switch,
    )],
)];
