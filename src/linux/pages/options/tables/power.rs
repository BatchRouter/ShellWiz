//! Power and privacy.

use super::*;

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

pub(super) const POWER_PAGE: &[Card] = &[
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

pub(super) const PRIVACY_PAGE: &[Card] = &[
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
