//! The panel, sounds and how windows behave.

use super::*;

pub(super) const SHELL: &[Card] = &[card(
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

/// What our own window manager does of this. The edges of the screen and where
/// windows open are options of ours.
const OWN_WINDOWS: &[&str] = &[
    "mouse-button-modifier",
    "action-double-click-titlebar",
    "action-middle-click-titlebar",
    "action-right-click-titlebar",
    "focus-mode",
    "auto-raise",
    "num-workspaces",
];

/// Whether a row makes a difference in our own session.
pub fn works_here(page: &str, row: &Row) -> bool {
    // Night light has a card of its own here, and nobody reads these settings.
    let night = page == "display" && row.key.starts_with("night-light");
    !night && (page != "multitasking" || OWN_WINDOWS.contains(&row.key))
}

pub(super) const SOUND_PAGE: &[Card] = &[card(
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

pub(super) const WINDOW_PAGE: &[Card] = &[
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
            )
            .drawn(Scene::Placement),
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
            )
            .drawn(Scene::Buttons),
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
            )
            .drawn(Scene::Switcher),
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
    // Only while one of them does something. See `Page::idle`.
    card(
        "Corners of this desktop",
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
    .note(
        "These come from the desktop itself. Turn them off to use only the screen corners above.",
    ),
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
