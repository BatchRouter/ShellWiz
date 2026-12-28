//! The pages that change how the desktop looks, clicked through.
use super::*;
struct Personalization {
    context: Context,
    model: Model,
    /// Kept between frames, as the window does. Without it a page would start
    /// reading again in every frame.
    views: crate::settings::Views,
}

impl Personalization {
    fn new() -> Self {
        let context = test_context();
        let mut model = Model::new(&context, true, true, true);
        model.panel = Panel::Settings;
        model.loaded = true;
        model.file_search = true;
        Self {
            context,
            model,
            views: Default::default(),
        }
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
                let action = crate::desktop::settings(&mut pane, &mut self.model, &mut self.views);
                assert!(action.is_none(), "Personalization triggered {action:?}");
            },
        )
    }

    /// Waits until the page has read what it shows. The answer can move what is
    /// below it, and not between finding a control and clicking it.
    fn settle(&mut self) {
        let start = std::time::Instant::now();
        while self.busy() {
            assert!(start.elapsed().as_secs() < 20, "the page still loads");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    fn busy(&mut self) -> bool {
        let update = self.frame([]).platform_output.accesskit_update;
        let nodes = update.expect("a tree for screen readers").nodes;
        nodes
            .iter()
            .any(|(_, node)| node.role() == egui::accesskit::Role::ProgressIndicator)
    }

    fn click(&mut self, label: &str) {
        self.settle();
        let mut position = button_center(&self.frame([]), label);
        // Scroll to controls outside the visible part of a long page.
        let outside = !(130.0..340.0).contains(&position.y);
        // The buttons at the bottom stay where they are.
        let fixed = ["Reset appearance", "Restore pins"].contains(&label);
        if position.x > 180.0 && outside && !fixed {
            self.scroll(250.0 - position.y);
            position = button_center(&self.frame([]), label);
        }
        self.frame([Event::PointerMoved(position)]);
        self.frame([pointer_button(position, true)]);
        self.frame([pointer_button(position, false)]);
    }

    fn scroll(&mut self, way: f32) {
        self.frame([Event::PointerMoved(pos2(400.0, 250.0))]);
        self.frame([Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            phase: egui::TouchPhase::Move,
            delta: vec2(0.0, way),
            modifiers: Modifiers::NONE,
        }]);
        for _ in 0..30 {
            self.frame([]);
        }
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
    settings.click("Alignment: Left");
    assert!(settings.model.appearance.left);
    settings.click("Alignment: Center");
    assert!(!settings.model.appearance.left);

    for (label, mode) in [
        ("Taskbar search: Icon", SearchStyle::Icon),
        ("Taskbar search: Hidden", SearchStyle::Hidden),
        ("Taskbar search: Box", SearchStyle::Box),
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
fn choosing_the_launcher_hides_the_start_button_until_it_is_wanted() {
    let mut settings = Personalization::new();
    settings.open("Taskbar");
    settings.click("Open apps from: Launcher in the middle");
    let look = settings.model.appearance;
    assert!(look.launcher == crate::model::Launcher::Middle && !look.start_button);
    settings.click("Show the Start button");
    assert!(settings.model.appearance.start_button);
    settings.click("Show the Start button");
    settings.click("Open apps from: Start at the taskbar");
    let look = settings.model.appearance;
    let found = (look.launcher, look.start_button);
    assert_eq!(found, (crate::model::Launcher::Start, true));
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
    settings.click("Alignment: Left");
    settings.click("Taskbar search: Hidden");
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
fn settings_borders_can_be_found_toggled_and_reset_in_a_local_preview() {
    let mut settings = Personalization::new();
    assert!(wiz_ui::theme::settings_borders(&settings.context));
    let frame = wiz_ui::theme::look(&settings.context).frame;
    settings.click("Search settings");
    settings.frame([Event::Text("settings borders".into())]);
    settings.click("Show settings borders");
    assert!(!wiz_ui::theme::settings_borders(&settings.context));
    assert_eq!(wiz_ui::theme::look(&settings.context).frame, frame);
    assert!(wiz_ui::theme::settings_borders(&test_context()));
    settings.click("Reset appearance");
    assert!(wiz_ui::theme::settings_borders(&settings.context));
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
fn settings_home_tiles_follow_the_border_choice_and_keep_focus_visible() {
    let context = test_context();
    let frame = |event| {
        context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 460.))),
                events: vec![event],
                ..RawInput::default()
            },
            |ui| {
                assert!(crate::machine::home(ui).is_none());
            },
        )
    };
    let idle = frame(Event::PointerGone);
    let tile = button_bounds(&idle, "Open Taskbar");
    let colors = wiz_ui::palette(&context);
    let painted = |frame: &FullOutput, fill, stroke| {
        frame.shapes.iter().any(|part| {
            matches!(&part.shape, egui::Shape::Rect(rect)
                if rect.rect == tile && rect.fill == fill && rect.stroke == stroke)
        })
    };
    let line = egui::Stroke::new(1.0_f32, colors.line);
    assert!(painted(&idle, colors.surface, line));
    let hover = Event::PointerMoved(tile.center());
    assert!(painted(&frame(hover.clone()), colors.hover, line));

    wiz_ui::theme::apply_settings_borders(&context, false);
    // Move to another row. PointerGone retains the last interaction
    // position for the rest of the pass.
    let flat = frame(Event::PointerMoved(tile.center() + vec2(0., 85.)));
    assert_eq!(button_bounds(&flat, "Open Taskbar"), tile);
    let tile_is_painted = flat
        .shapes
        .iter()
        .any(|part| matches!(&part.shape, egui::Shape::Rect(rect) if rect.rect == tile));
    assert!(!tile_is_painted);
    assert!(painted(&frame(hover), colors.hover, egui::Stroke::NONE));
    frame(Event::PointerGone);
    let focus = frame(Event::Key {
        key: Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    let accent = egui::Stroke::new(1.0_f32, colors.accent);
    assert!(painted(&focus, colors.hover, accent));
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

#[cfg(windows)]
#[test]
fn window_styling_is_opt_in_and_reset_removes_both_layers() {
    let mut settings = Personalization::new();
    settings.model.session = false;
    settings.open("Window styling");
    assert!(!settings.model.window_style.current.borders);
    assert!(!settings.model.window_style.current.captions);
    settings.click("Show Wiz window outlines");
    assert!(settings.model.window_style.current.borders);
    assert!(!settings.model.window_style.current.captions);
    settings.click("Use Wiz title bars");
    assert!(settings.model.window_style.current.captions);
    settings.click("Reset window styling");
    assert_eq!(settings.model.window_style.current, Default::default());
}
