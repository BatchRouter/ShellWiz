//! Mouse, touchpad, keyboard and touch gestures.

use super::*;

pub(super) const POINTING: &[Card] = &[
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

pub(super) const TYPING: &[Card] = &[card(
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

/// What a corner can do. Anything else is a command.
pub const CORNERS: &[(&str, &str)] = &[
    ("expo", "Show all workspaces"),
    ("scale", "Show all windows"),
    ("desktop", "Show the desktop"),
];

pub(super) const GESTURE_PAGE: &[Card] = &[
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
