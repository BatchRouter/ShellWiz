use std::{collections::HashMap, mem::discriminant, path::PathBuf};

use eframe::egui::{
    self, Context, Event, FullOutput, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Ui,
    UiBuilder, pos2, vec2,
};

use crate::{
    Action, View,
    catalog::{Entry, Kind},
    model::{Appearance, Model, Panel, SearchStyle, StartMark},
    sunset::NativeIcon,
    surfaces::Surfaces,
};

fn test_context() -> Context {
    let context = Context::default();
    wiz_ui::configure_product_local(&context, wiz_ui::Product::CoreWiz);
    context.enable_accesskit();
    context
}

struct Launcher {
    tasks: Vec<crate::tasks::Task>,
    context: Context,
    surfaces: Surfaces,
    apps: Vec<Entry>,
    pinned: bool,
    shared: bool,
    task_icons: HashMap<isize, NativeIcon>,
    app_icons: HashMap<PathBuf, NativeIcon>,
}

impl Launcher {
    fn new() -> Self {
        let context = test_context();
        Self {
            tasks: vec![],
            context,
            surfaces: Surfaces::default(),
            // Catalog order differs from exact-match search order.
            apps: ["Notepad++", "Notepad"]
                .into_iter()
                .map(|label| Entry {
                    label: label.to_owned(),
                    path: PathBuf::from(format!("{label}.exe")),
                    kind: Kind::App,
                })
                .collect(),
            pinned: false,
            shared: false,
            task_icons: HashMap::new(),
            app_icons: HashMap::new(),
        }
    }

    fn frame(
        &mut self,
        modifiers: Modifiers,
        events: impl IntoIterator<Item = Event>,
    ) -> (Option<Action>, FullOutput) {
        self.frame_at(
            vec2(crate::MENU_W, crate::MENU_H),
            Panel::Start,
            modifiers,
            events,
            |surfaces, ui, view| surfaces.menu(ui, view),
        )
    }

    fn taskbar_frame(
        &mut self,
        width: f32,
        panel: Panel,
        events: impl IntoIterator<Item = Event>,
    ) -> (Option<Action>, FullOutput) {
        self.frame_at(
            vec2(width, crate::BAR_H),
            panel,
            Modifiers::NONE,
            events,
            |surfaces, ui, view| {
                surfaces.bar_with_indicators(ui, view, 88.0, None, |_, _| {
                    "Battery 80%\nWi-Fi connected\nVolume 45%".to_owned()
                })
            },
        )
    }

    fn frame_at(
        &mut self,
        size: egui::Vec2,
        panel: Panel,
        modifiers: Modifiers,
        events: impl IntoIterator<Item = Event>,
        mut draw: impl FnMut(&mut Surfaces, &mut Ui, &View<'_>) -> Option<Action>,
    ) -> (Option<Action>, FullOutput) {
        let view = View {
            taskbar_pins: None,
            apps: &self.apps,
            places: &[],
            pins: if self.pinned {
                self.apps.as_slice()
            } else {
                &[]
            },
            files: &[],
            tasks: &self.tasks,
            active: 0,
            icons: &self.task_icons,
            app_icons: &self.app_icons,
            shortcut_ids: &HashMap::new(),
            hotkey: "Ctrl+Alt+Space",
            clock: "13:45",
            date: "Mon, 14 Dec",
            panel,
            session: false,
            shared: self.shared,
            status: None,
            searching: false,
            file_search: false,
            appearance: Default::default(),
        };
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        let mut action = None;
        let output = self.context.run_ui(
            RawInput {
                screen_rect: Some(bounds),
                modifiers,
                events: events.into_iter().collect(),
                ..RawInput::default()
            },
            |ui| {
                egui::Frame::NONE.show(ui, |ui| {
                    let mut menu =
                        ui.new_child(UiBuilder::new().id_salt("launcher").max_rect(bounds));
                    menu.set_clip_rect(bounds);
                    action = draw(&mut self.surfaces, &mut menu, &view).or_else(|| action.take());
                });
            },
        );
        (action, output)
    }

    fn type_text(&mut self, text: &str) -> FullOutput {
        let (action, output) = self.frame(Modifiers::NONE, [Event::Text(text.to_owned())]);
        assert!(action.is_none(), "Typing triggered {action:?}");
        output
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) -> Option<Action> {
        self.frame(
            modifiers,
            [true, false].map(|pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }),
        )
        .0
    }
}

#[test]
fn right_click_over_an_app_beats_the_bar_background_and_hover_only_targets_groups() {
    for count in [1, 2] {
        let mut launcher = Launcher::new();
        launcher.shared = true;
        launcher.tasks = (1..=count)
            .map(|id| crate::tasks::Task {
                id,
                pid: id as u32,
                title: format!("Document {id}"),
                app: "Editor".into(),
                package: None,
                sunset_id: None,
                icon: None,
                minimized: false,
            })
            .collect();
        let (_, output) = launcher.taskbar_frame(1080., Panel::Closed, []);
        let pos = button_center(&output, "Editor");
        launcher.taskbar_frame(1080., Panel::Closed, [Event::PointerMoved(pos)]);
        assert_eq!(launcher.surfaces.hovered_group.is_some(), count > 1);
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        assert!(
            launcher
                .taskbar_frame(1080., Panel::Closed, [click(true)])
                .0
                .is_none()
        );
        let (action, _) = launcher.taskbar_frame(1080., Panel::Closed, [click(false)]);
        assert!(
            matches!(action,Some(Action::TaskMenu(key, x, None)) if key=="editor" && (x - pos.x).abs() < 1.)
        );
    }
}

#[test]
fn desktop_tray_splits_network_and_mixer_and_retains_quick_settings() {
    let mut launcher = Launcher::new();
    let mut frame = |events: Vec<Event>| {
        launcher.frame_at(
            vec2(1080., crate::BAR_H),
            Panel::Closed,
            Modifiers::NONE,
            events,
            |surfaces, ui, view| {
                surfaces
                    .bar_with_indicators(ui, view, 64., None, |_, _| "Network and sound".to_owned())
            },
        )
    };
    for (name, expected) in [
        ("Tray apps and services", Action::TrayApps),
        ("Network", Action::Network),
        ("Audio mixer", Action::Mixer),
    ] {
        let (_, output) = frame(vec![]);
        let pos = button_center(&output, name);
        for button in [PointerButton::Primary, PointerButton::Secondary] {
            frame(vec![Event::PointerMoved(pos)]);
            let click = |pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            assert!(frame(vec![click(true)]).0.is_none());
            let got = frame(vec![click(false)]).0.expect("Missing status action");
            let wanted = if button == PointerButton::Primary {
                &expected
            } else if matches!(expected, Action::TrayApps) {
                &Action::Shortcuts
            } else {
                &Action::Quick
            };
            assert_eq!(discriminant(&got), discriminant(wanted));
        }
    }
}

#[test]
fn arrow_flyout_switches_views_and_preserves_shortcuts_and_native_tray() {
    for height in [352., 546.] {
        let ctx = test_context();
        let mut flyout = crate::tray_apps::Flyout::default();
        let area = Rect::from_min_size(Pos2::ZERO, vec2(412., height));
        let mut frame = |events: Vec<Event>| {
            let mut action = None;
            let output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(area),
                    events,
                    ..Default::default()
                },
                |ui| {
                    action = flyout.show(ui, true, true, true);
                },
            );
            (action, output)
        };
        let mut click = |name| {
            let bounds = button_bounds(&frame(vec![]).1, name);
            assert!(area.contains_rect(bounds), "{name} outside the tray");
            let pos = bounds.center();
            frame(vec![Event::PointerMoved(pos)]);
            frame(vec![pointer_button(pos, true)]);
            frame(vec![pointer_button(pos, false)]).0
        };
        assert!(click("Windows Security").is_none());
        assert!(click("Services").is_none());
        assert!(click("Refresh").is_none());
        assert!(matches!(
            click("Desktop shortcuts"),
            Some(Action::Shortcuts)
        ));
        assert!(click("Tray apps").is_none());
        assert!(click("Windows Security").is_none());
        if cfg!(windows) {
            assert!(matches!(click("Windows tray"), Some(Action::WindowsTray)));
        }
        assert!(matches!(click("Close"), Some(Action::Dismiss)));
    }
}

#[test]
fn flyout_links_go_to_the_matching_settings_page() {
    for (panel, name, id) in [
        (Panel::Mixer, "Sound settings", "sound"),
        (Panel::Network, "Network settings", "network"),
    ] {
        let ctx = test_context();
        let mut center = crate::settings::Center::default();
        let mut frame = |events: Vec<Event>| {
            let mut action = None;
            let output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(412., 576.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    action = center.flyout(ui, panel, true);
                },
            );
            (action, output)
        };
        let pos = button_center(&frame(vec![]).1, name);
        frame(vec![Event::PointerMoved(pos)]);
        frame(vec![pointer_button(pos, true)]);
        assert!(
            matches!(frame(vec![pointer_button(pos,false)]).0,Some(Action::SettingsPage(page)) if page==id)
        );
    }
}

#[test]
fn compact_taskbar_controls_dispatch_their_own_pointer_actions() {
    let mut launcher = Launcher::new();
    launcher.pinned = true;
    for (width, panel, shared) in [
        (650.0, Panel::Closed, true),
        (440.0, Panel::Notifications, false),
    ] {
        launcher.shared = shared;
        for (label, expected) in [
            ("Start", Action::Toggle),
            ("Tray apps and services", Action::TrayApps),
            ("Network", Action::Network),
            ("Audio mixer", Action::Mixer),
            ("Quick settings", Action::Quick),
            ("Calendar", Action::Calendar),
            ("Notifications", Action::Notifications),
            ("Show desktop", Action::MinimizeAll),
        ] {
            let (_, output) = launcher.taskbar_frame(width, panel, []);
            let bounds = button_bounds(&output, label);
            assert!(
                Rect::from_min_size(Pos2::ZERO, vec2(width, crate::BAR_H)).contains_rect(bounds)
            );
            if matches!(expected, Action::MinimizeAll) {
                assert_eq!(bounds.right(), width);
                assert_eq!(bounds.height(), crate::BAR_H);
                assert_eq!(bounds.width(), 12.0);
            }
            let point = bounds.center();
            launcher.taskbar_frame(width, panel, [Event::PointerMoved(point)]);
            assert!(
                launcher
                    .taskbar_frame(width, panel, [pointer_button(point, true)])
                    .0
                    .is_none()
            );
            let action = launcher
                .taskbar_frame(width, panel, [pointer_button(point, false)])
                .0;
            assert_eq!(
                action.as_ref().map(discriminant),
                Some(discriminant(&expected)),
                "Unexpected action for {label} at {width} points: {action:?}"
            );
        }
    }
}

#[test]
fn desktop_shortcuts_resolve_apps_and_expose_native_tools_only_when_shared() {
    let mut launcher = Launcher::new();
    for (session, shared, width, height, manager) in [
        (true, false, 356., 212., "Task Manager"),
        (false, true, 356., 252., "TaskWiz"),
        (false, false, 300., 290., "Task Manager"),
    ] {
        launcher.apps = ["FileWiz", "Task Manager"]
            .into_iter()
            .chain(shared.then_some("TaskWiz"))
            .map(|label| Entry {
                label: label.to_owned(),
                path: PathBuf::from(format!("{label}.exe")),
                kind: Kind::App,
            })
            .collect();
        let size = vec2(width, height);
        let mut frame = |events: Vec<Event>| {
            launcher.frame_at(
                size,
                Panel::Shortcuts,
                Modifiers::NONE,
                events,
                |_, ui, view| {
                    crate::desktop::shortcuts(
                        ui,
                        &View {
                            session,
                            shared,
                            ..*view
                        },
                    )
                },
            )
        };
        let exit = if session {
            "Return to Windows"
        } else {
            "Exit taskbar"
        };
        let mut actions = vec![
            ("FileWiz", None),
            (manager, None),
            ("KeyWiz", Some(Action::KeyWiz)),
            ("Snap layouts", Some(Action::SnapLayouts)),
            ("Settings", Some(Action::Settings)),
            (exit, Some(Action::Exit)),
        ];
        let (_, output) = frame(vec![]);
        if shared && cfg!(windows) {
            actions.push(("Windows tray", Some(Action::WindowsTray)));
            actions.push(("Snap settings", Some(Action::Multitasking)));
            assert!(find_button_bounds(&output, "Task Manager").is_none());
        } else {
            assert!(find_button_bounds(&output, "Windows tray").is_none());
            assert!(find_button_bounds(&output, "Snap settings").is_none());
        }
        let surface = Rect::from_min_size(Pos2::ZERO, size);
        for (label, expected) in actions {
            let bounds = button_bounds(&frame(vec![]).1, label);
            assert!(
                surface.contains_rect(bounds),
                "{label} is outside the shortcuts panel"
            );
            let position = bounds.center();
            frame(vec![Event::PointerMoved(position)]);
            assert!(frame(vec![pointer_button(position, true)]).0.is_none());
            let action = frame(vec![pointer_button(position, false)]).0;
            if let Some(expected) = expected {
                assert_eq!(
                    action.as_ref().map(discriminant),
                    Some(discriminant(&expected)),
                    "Unexpected action for {label}: {action:?}"
                );
            } else {
                assert_launch(action, label);
            }
        }
    }
}

fn assert_launch(action: Option<Action>, expected: &str) {
    assert!(
        matches!(&action, Some(Action::Launch(entry)) if entry.label == expected),
        "Expected to launch {expected}, got {action:?}"
    );
}

#[test]
fn filtering_excludes_other_results_and_restores_keyboard_search() {
    let mut launcher = Launcher::new();
    launcher.frame(Modifiers::NONE, []);
    let out = launcher.type_text("notepad");
    let windows = button_center(&out, "Windows");
    assert!(find_button_bounds(&out, "Files").is_none());
    launcher.frame(Modifiers::NONE, [Event::PointerMoved(windows)]);
    launcher.frame(Modifiers::NONE, [pointer_button(windows, true)]);
    launcher.frame(Modifiers::NONE, [pointer_button(windows, false)]);
    let (_, filtered) = launcher.frame(Modifiers::NONE, []);
    assert!(find_button_bounds(&filtered, "Notepad").is_none());
    assert!(launcher.surfaces.file_query().is_empty());
    assert!(launcher.key(Key::Enter, Modifiers::NONE).is_none());
    launcher.key(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT);
    launcher.frame(Modifiers::NONE, []);
    assert_launch(launcher.key(Key::Enter, Modifiers::NONE), "Notepad");
    assert!(launcher.surfaces.back_from_search());
    assert!(launcher.surfaces.query.is_empty());
    assert!(!launcher.surfaces.back_from_search());
    launcher.frame(Modifiers::NONE, []);
    launcher.type_text("notepad++");
    assert_eq!(launcher.surfaces.file_query(), "notepad++");
    assert_launch(launcher.key(Key::Enter, Modifiers::NONE), "Notepad++");
}

#[test]
fn back_from_all_apps_returns_to_pins_before_dismissal() {
    let mut launcher = Launcher::new();
    let (_, output) = launcher.frame(Modifiers::NONE, []);
    let all = button_center(&output, "All apps");
    launcher.frame(Modifiers::NONE, [Event::PointerMoved(all)]);
    launcher.frame(Modifiers::NONE, [pointer_button(all, true)]);
    launcher.frame(Modifiers::NONE, [pointer_button(all, false)]);
    launcher.frame(Modifiers::NONE, []);
    launcher.type_text("notepad");
    assert!(launcher.surfaces.back_from_search());
    let (_, apps) = launcher.frame(Modifiers::NONE, []);
    assert!(find_button_bounds(&apps, "Back").is_some());
    assert!(launcher.surfaces.back_from_search());
    let (_, pinned) = launcher.frame(Modifiers::NONE, []);
    assert!(find_button_bounds(&pinned, "All apps").is_some());
    assert!(!launcher.surfaces.back_from_search());
}

#[test]
fn typing_and_enter_launch_the_highest_ranked_match() {
    let mut launcher = Launcher::new();
    launcher.frame(Modifiers::NONE, []);
    launcher.type_text("notepad");
    assert_eq!(launcher.surfaces.query, "notepad");
    assert_launch(launcher.key(Key::Enter, Modifiers::NONE), "Notepad");
}

#[test]
fn arrow_keys_move_between_matching_apps() {
    let mut launcher = Launcher::new();
    launcher.frame(Modifiers::NONE, []);
    launcher.type_text("notepad");
    assert!(launcher.key(Key::ArrowDown, Modifiers::NONE).is_none());
    assert_launch(launcher.key(Key::Enter, Modifiers::NONE), "Notepad++");

    launcher.surfaces.reset();
    launcher.frame(Modifiers::NONE, []);
    launcher.type_text("notepad");
    assert!(launcher.key(Key::ArrowDown, Modifiers::NONE).is_none());
    assert!(launcher.key(Key::ArrowUp, Modifiers::NONE).is_none());
    assert_launch(launcher.key(Key::Enter, Modifiers::NONE), "Notepad");
}

#[test]
fn ctrl_enter_pins_the_selected_app() {
    let mut launcher = Launcher::new();
    launcher.frame(Modifiers::NONE, []);
    launcher.type_text("notepad");
    assert!(launcher.key(Key::ArrowDown, Modifiers::NONE).is_none());
    let action = launcher.key(Key::Enter, Modifiers::CTRL);
    assert!(
        matches!(&action, Some(Action::Pin(entry)) if entry.label == "Notepad++"),
        "Expected to pin Notepad++, got {action:?}"
    );
}

#[test]
fn reopening_clears_the_previous_query_and_focuses_search() {
    let mut launcher = Launcher::new();
    launcher.frame(Modifiers::NONE, []);
    launcher.type_text("old query");
    assert_eq!(launcher.surfaces.query, "old query");
    launcher.context.memory_mut(|memory| {
        let focused = memory.focused().expect("launcher has a focused widget");
        memory.surrender_focus(focused);
    });

    launcher.surfaces.reset();
    assert!(launcher.surfaces.query.is_empty());
    launcher.frame(Modifiers::NONE, []);
    launcher.type_text("notepad++");
    assert_eq!(launcher.surfaces.query, "notepad++");
    assert_launch(launcher.key(Key::Enter, Modifiers::NONE), "Notepad++");
}

#[test]
fn clicking_a_rendered_result_launches_that_app() {
    let mut launcher = Launcher::new();
    launcher.frame(Modifiers::NONE, []);
    let output = launcher.type_text("notepad");
    let position = button_center(&output, "Notepad++");
    launcher.frame(Modifiers::NONE, [Event::PointerMoved(position)]);
    assert!(
        launcher
            .frame(Modifiers::NONE, [pointer_button(position, true)])
            .0
            .is_none()
    );
    assert_launch(
        launcher
            .frame(Modifiers::NONE, [pointer_button(position, false)])
            .0,
        "Notepad++",
    );
}

#[test]
fn dragging_a_start_pin_to_another_tile_requests_its_new_position() {
    let mut launcher = Launcher::new();
    launcher.pinned = true;
    let (_, output) = launcher.frame(Modifiers::NONE, []);
    let source = button_center(&output, "Notepad++");
    let target = button_center(&output, "Notepad");
    launcher.frame(Modifiers::NONE, [Event::PointerMoved(source)]);
    assert!(
        launcher
            .frame(Modifiers::NONE, [pointer_button(source, true)])
            .0
            .is_none()
    );
    assert!(
        launcher
            .frame(Modifiers::NONE, [Event::PointerMoved(target)])
            .0
            .is_none()
    );
    let action = launcher
        .frame(Modifiers::NONE, [pointer_button(target, false)])
        .0;
    assert!(
        matches!(&action, Some(Action::MovePin(0, 1))),
        "Expected a pin reorder, got {action:?}"
    );
}

struct Personalization {
    context: Context,
    model: Model,
}

impl Personalization {
    fn new() -> Self {
        let context = test_context();
        let mut model = Model::new(&context, true, true, true);
        model.panel = Panel::Settings;
        model.loaded = true;
        model.file_search = true;
        Self { context, model }
    }

    fn frame(&mut self, events: impl IntoIterator<Item = Event>) -> FullOutput {
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(616.0, 460.0));
        self.context.run_ui(
            RawInput {
                screen_rect: Some(bounds),
                events: events.into_iter().collect(),
                ..RawInput::default()
            },
            |ui| {
                let mut pane = crate::region(ui, bounds, "personalization");
                let action = crate::desktop::options(&mut pane, &mut self.model);
                assert!(action.is_none(), "Personalization triggered {action:?}");
            },
        )
    }

    fn click(&mut self, label: &str) {
        let mut position = button_center(&self.frame([]), label);
        // Scroll to controls below the visible part of a long page.
        if position.x > 180.0 && (380.0..5000.0).contains(&position.y) && self.scrolls(position) {
            position = button_center(&self.frame([]), label);
        }
        self.frame([Event::PointerMoved(position)]);
        self.frame([pointer_button(position, true)]);
        self.frame([pointer_button(position, false)]);
    }

    fn scrolls(&mut self, position: Pos2) -> bool {
        // The buttons at the bottom stay where they are.
        if position.y < 460.0 && position.y > 415.0 {
            return false;
        }
        self.frame([Event::PointerMoved(pos2(400.0, 250.0))]);
        self.frame([Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            phase: egui::TouchPhase::Move,
            delta: vec2(0.0, 250.0 - position.y),
            modifiers: Modifiers::NONE,
        }]);
        for _ in 0..30 {
            self.frame([]);
        }
        true
    }

    /// Finds a page by searching, because the sidebar is longer than the window.
    fn open(&mut self, page: &str) {
        if find_button_bounds(&self.frame([]), "Clear search").is_some() {
            self.click("Clear search");
        }
        self.click("Search settings");
        self.frame([Event::Text(page.into())]);
        self.click(page);
        self.click("Clear search");
    }
}

#[cfg(windows)]
#[test]
fn taskbar_replacement_is_a_distinct_account_setting() {
    let mut settings = Personalization::new();
    settings.model.shared = true;
    settings.model.session = false;
    settings.model.shell_mode = crate::replacement::Status::Active;
    settings.model.signin = Some(shellwiz::signin::SignInStatus {
        install: Err("Test installation".into()),
        policy: Ok(shellwiz::signin::PolicyState::Unset),
    });
    settings.open(if cfg!(windows) {
        "Windows shell"
    } else {
        "Desktop shell"
    });
    let frame = settings.frame([]);
    assert!(find_button_bounds(&frame, "Exit taskbar").is_some());
    assert!(find_button_bounds(&frame, "Copy installed path").is_none());
    settings.click("Replace Windows taskbar");
    assert!(!settings.model.appearance.replace_taskbar);
    settings.click("Reset appearance");
    assert!(!settings.model.appearance.replace_taskbar);
    settings.click("Replace Windows taskbar");
    assert!(settings.model.appearance.replace_taskbar);
}

#[test]
fn personalization_can_restore_native_icons() {
    let mut settings = Personalization::new();
    assert!(settings.model.appearance.sunset_icons);
    settings.open("Icons");
    settings.click(if cfg!(windows) {
        "Windows defaults"
    } else {
        "System defaults"
    });
    assert!(!settings.model.appearance.sunset_icons);
    settings.click("Wiz Sunset");
    assert!(settings.model.appearance.sunset_icons);
}

#[test]
fn compact_personalization_updates_start_alignment_and_search_mode() {
    let mut settings = Personalization::new();
    settings.open("Taskbar");
    settings.click("Left");
    assert!(settings.model.appearance.left);
    settings.click("Center");
    assert!(!settings.model.appearance.left);

    for (label, mode) in [
        ("Icon", SearchStyle::Icon),
        ("Hidden", SearchStyle::Hidden),
        ("Box", SearchStyle::Box),
    ] {
        settings.click(label);
        assert_eq!(settings.model.appearance.search, mode);
    }

    for (label, mark) in [
        ("Spark", StartMark::Spark),
        ("Wiz", StartMark::Wiz),
        ("Tiles", StartMark::Tiles),
    ] {
        settings.click(label);
        assert_eq!(settings.model.appearance.start_mark, mark);
    }
}

#[test]
fn compact_personalization_updates_taskbar_and_desktop_toggles() {
    let mut settings = Personalization::new();
    settings.open("Taskbar");
    settings.click("Show pinned apps");
    assert!(!settings.model.appearance.show_pins);
    settings.open("Date & time");
    settings.click("Show date");
    assert!(!settings.model.appearance.show_date);
    settings.click("12 hours");
    assert!(settings.model.appearance.clock_12h);
    settings.click("24 hours");
    assert!(!settings.model.appearance.clock_12h);

    settings.open("Desktop");
    settings.click("Clock");
    assert!(!settings.model.appearance.desktop_clock);
    settings.click("Folder shortcuts");
    assert!(!settings.model.appearance.desktop_shortcuts);
    settings.click("Storage space");
    assert!(!settings.model.appearance.storage);
    settings.click("Search settings");
    settings.frame([Event::Text("hotkey".into())]);
    settings.click("SearchWiz file results");
    assert!(!settings.model.indexed);
    settings.click("SearchWiz file results");
    assert!(settings.model.indexed);
}

#[test]
fn compact_personalization_resets_appearance_and_pins_separately() {
    let mut settings = Personalization::new();
    settings.model.apps.push(Entry {
        label: "Notepad".into(),
        path: "notepad.exe".into(),
        kind: Kind::App,
    });
    settings.open("Desktop");
    settings.click("Dusk");
    assert_eq!(settings.model.theme, 1);
    settings.open("Taskbar");
    settings.click("Left");
    settings.click("Hidden");
    settings.open("Date & time");
    settings.click("Show date");
    settings.open("Desktop");
    settings.click("Clock");
    settings.click("Search settings");
    settings.frame([Event::Text("shortcuts keywiz".into())]);
    settings.click("SearchWiz file results");

    settings.click("Restore pins");
    assert_eq!(settings.model.pins, settings.model.apps);
    assert_eq!(settings.model.appearance.search, SearchStyle::Hidden);
    assert_eq!(settings.model.theme, 1);

    settings.click("Reset appearance");
    assert_eq!(settings.model.appearance, Appearance::default());
    assert_eq!(settings.model.theme, 0);
    assert_eq!(settings.model.pins, settings.model.apps);
    assert!(!settings.model.indexed);
}

#[test]
fn theme_settings_change_the_shell_and_reset_without_persisting_a_test_profile() {
    let mut settings = Personalization::new();
    for (name, product) in [
        ("Rose", wiz_ui::Product::WatchWiz),
        ("Mint", wiz_ui::Product::SpaceWiz),
        ("Amber", wiz_ui::Product::CopyWiz),
    ] {
        settings.click(name);
        assert_eq!(wiz_ui::theme::selected(&settings.context), Some(product));
        assert_eq!(wiz_ui::palette(&settings.context), product.palette());
    }
    settings.click("Use each app’s original colors");
    assert_eq!(wiz_ui::theme::selected(&settings.context), None);
    settings.click("Reset appearance");
    assert_eq!(
        wiz_ui::theme::selected(&settings.context),
        Some(wiz_ui::Product::CoreWiz)
    );
}

#[test]
fn settings_search_reaches_shortcut_controls_and_recovers_from_an_empty_result() {
    let mut settings = Personalization::new();
    // Linux lists the desktop's shortcuts itself and has no KeyWiz card there.
    let control = if cfg!(not(target_os = "linux")) {
        "Open KeyWiz"
    } else {
        "SearchWiz file results"
    };
    settings.click("Search settings");
    let output = settings.frame([Event::Text("hotkey".into())]);
    assert!(find_button_bounds(&output, control).is_some());
    let empty = settings.frame([Event::Text("xyz".into())]);
    assert!(find_button_bounds(&empty, control).is_none());
    settings.click("Clear search");
    settings.open("Themes");
    assert!(find_button_bounds(&settings.frame([]), "Sky").is_some());
}

#[test]
fn settings_home_routes_to_taskbar_and_filters_system_pages() {
    let mut settings = Personalization::new();
    settings.click("Home");
    settings.click("Open Taskbar");
    assert!(find_button_bounds(&settings.frame([]), "Show pinned apps").is_some());
    settings.click("Search settings");
    let filtered = settings.frame([Event::Text("visual effects".into())]);
    assert!(find_button_bounds(&filtered, "Accessibility").is_some());
    assert!(find_button_bounds(&filtered, "Show pinned apps").is_none());
}

fn button_center(output: &FullOutput, label: &str) -> Pos2 {
    button_bounds(output, label).center()
}

fn button_bounds(output: &FullOutput, label: &str) -> Rect {
    find_button_bounds(output, label).unwrap_or_else(|| panic!("{label} has no accessible bounds"))
}

fn find_button_bounds(output: &FullOutput, label: &str) -> Option<Rect> {
    let update = output.platform_output.accesskit_update.as_ref()?;
    let bounds = update.nodes.iter().find_map(|(_, node)| {
        (node.label() == Some(label))
            .then(|| node.bounds())
            .flatten()
    })?;
    Some(Rect::from_min_max(
        pos2(bounds.x0 as f32, bounds.y0 as f32),
        pos2(bounds.x1 as f32, bounds.y1 as f32),
    ))
}

fn pointer_button(position: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: position,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}
