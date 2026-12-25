//! Accessibility.

use super::*;

pub(super) const ACCESS: &[Card] = &[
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
