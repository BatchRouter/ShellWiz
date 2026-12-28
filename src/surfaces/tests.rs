use super::*;
use super::{
    bar_layout::{taskbar_clock_width, taskbar_layout, taskbar_right},
    entries::elide_path,
    search::{MatchRank, MenuItem, SearchQuery, matching, menu_groups, move_selection},
};

#[test]
fn arrow_navigation_starts_and_wraps_at_either_end() {
    assert_eq!(move_selection(None, 4, 0, false), None);
    assert_eq!(move_selection(None, 4, 0, true), Some(0));
    assert_eq!(move_selection(None, 4, 1, false), Some(0));
    assert_eq!(move_selection(None, 4, -1, false), Some(3));
    assert_eq!(move_selection(Some(0), 4, -1, true), Some(3));
    assert_eq!(move_selection(Some(3), 4, 1, true), Some(0));
    assert_eq!(move_selection(Some(7), 2, 0, true), Some(1));
    assert_eq!(move_selection(Some(0), 0, 1, true), None);
}

#[test]
fn search_ranks_apps_and_excludes_files_from_the_previous_query() {
    fn entry(label: &str, kind: Kind) -> Entry {
        Entry {
            label: label.to_owned(),
            path: label.into(),
            kind,
        }
    }
    let apps = [
        entry("Toolkit App", Kind::App),
        entry("App Catalog", Kind::App),
        entry("App", Kind::App),
    ];
    let places = [entry("Applications", Kind::Folder)];
    let files = [entry("App.txt", Kind::File)];
    let tasks = [Task {
        id: 1,
        pid: 1,
        title: "App panel".to_owned(),
        app: "Toolkit".to_owned(),
        package: None,
        sunset_id: None,
        icon: None,
        minimized: false,
    }];
    let data = View {
        taskbar_pins: None,
        apps: &apps,
        places: &places,
        pins: &[],
        files: &files,
        tasks: &tasks,
        active: 0,
        icons: &std::collections::HashMap::new(),
        app_icons: &std::collections::HashMap::new(),
        shortcut_ids: &std::collections::HashMap::new(),
        hotkey: "",
        clock: "",
        date: "",
        panel: Panel::Start,
        session: false,
        shared: false,
        status: None,
        searching: false,
        file_search: true,
        appearance: Appearance::default(),
    };
    let groups = menu_groups(&data, false, "APP", false, Scope::All);
    let headings: Vec<_> = groups.iter().map(|group| group.label).collect();
    assert_eq!(
        headings,
        ["Apps", "Open windows", "Settings and actions", "Places"]
    );
    let order: Vec<_> = groups[0]
        .items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Entry(entry) => Some(entry.label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["App", "App Catalog", "Toolkit App"]);
    let groups = menu_groups(&data, false, "APP", true, Scope::All);
    assert_eq!(
        groups.last().map(|group| group.label),
        Some("Files and folders")
    );
    assert_eq!(
        menu_groups(&data, true, "", true, Scope::All)[0].label,
        "All apps"
    );
    for (scope, label) in [
        (Scope::Apps, "Apps"),
        (Scope::Places, "Places"),
        (Scope::Windows, "Open windows"),
        (Scope::Files, "Files and folders"),
    ] {
        let groups = menu_groups(&data, false, "APP", true, scope);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].label, label);
    }
    assert!(menu_groups(&data, false, "APP", false, Scope::Files).is_empty());
}

#[test]
fn app_matching_accepts_initials_and_one_edit_without_outranking_exact_names() {
    for initials in ["vsc", "vs code", "visual sc"] {
        assert_eq!(
            SearchQuery::new(initials).rank("Visual Studio Code", true),
            Some(MatchRank::Initials)
        );
    }
    for typo in ["sapcewiz", "spacewz", "spocewiz", "spacewiiz"] {
        assert_eq!(
            SearchQuery::new(typo).rank("SpaceWiz", true),
            Some(MatchRank::Typo)
        );
    }
    assert_eq!(
        SearchQuery::new("spacewiz").rank("SpaceWiz", true),
        Some(MatchRank::Exact)
    );
    assert_eq!(
        SearchQuery::new("space").rank("SpaceWiz", true),
        Some(MatchRank::Prefix)
    );
    assert_eq!(SearchQuery::new("spacwz").rank("SpaceWiz", true), None);
    assert_eq!(SearchQuery::new("wzi").rank("Wiz", true), None);
}

#[test]
fn explorer_queries_find_filewiz() {
    let apps = [Entry {
        label: "FileWiz".into(),
        path: r"C:\Windows\explorer.exe".into(),
        kind: Kind::App,
    }];
    for text in [
        "FileWiz",
        "Files",
        "file explorer",
        "windows explorer",
        "explorer.exe",
    ] {
        assert_eq!(
            matching("Apps", &apps, &[], &SearchQuery::new(text))
                .items
                .len(),
            1
        );
    }
}

#[test]
fn ranking_prefers_pinned_apps_for_equal_wiz_matches() {
    let apps = ["FindWiz", "SearchWiz", "SpaceWiz"].map(|label| Entry {
        label: label.into(),
        path: format!("{label}.exe").into(),
        kind: Kind::App,
    });
    let pins = [apps[1].clone(), apps[2].clone()];
    let group = matching("Apps", &apps, &pins, &SearchQuery::new("wiz"));
    let labels: Vec<_> = group
        .items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Entry(entry) => Some(entry.label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(labels, ["SearchWiz", "SpaceWiz", "FindWiz"]);
}

#[test]
fn shortened_file_location_keeps_the_drive_and_nearest_folders() {
    let directory = r"C:\Users\Example\Documents\ShellWiz";
    assert_eq!(
        elide_path(directory, |text| text.chars().count() <= 24),
        r"C:\…\Documents\ShellWiz"
    );
    assert_eq!(
        elide_path(directory, |text| text.chars().count() <= 48),
        directory
    );
}

#[test]
fn taskbar_appearance_compacts_the_strip_and_supports_all_search_styles() {
    let surface = at(0.0, 0.0, 650.0, 48.0);
    let appearance = Appearance {
        left: false,
        search: SearchStyle::Box,
        ..Appearance::default()
    };
    let centered = taskbar_layout(surface, 420.0, appearance, 3);
    assert!(centered.start.unwrap().left() > 8.0);
    assert_eq!(centered.search.unwrap().width(), 104.0);

    let left = Appearance {
        left: true,
        ..appearance
    };
    let boxed = taskbar_layout(surface, 420.0, left, 6);
    assert_eq!(boxed.start.unwrap().left(), 8.0);
    assert!(boxed.apps.right() <= 420.0);
    let icon = taskbar_layout(
        surface,
        420.0,
        Appearance {
            search: SearchStyle::Icon,
            ..left
        },
        6,
    );
    assert_eq!(icon.search.unwrap().width(), 37.0);
    let hidden = taskbar_layout(
        surface,
        420.0,
        Appearance {
            search: SearchStyle::Hidden,
            ..left
        },
        6,
    );
    assert!(hidden.search.is_none());
    assert_eq!(hidden.apps.left(), hidden.start.unwrap().right() + 4.0);

    let no_button = Appearance {
        start_button: false,
        ..left
    };
    let layout = taskbar_layout(surface, 420.0, no_button, 6);
    assert!(layout.start.is_none());
    assert_eq!(layout.search.unwrap().left(), 8.0);
    let bare = Appearance {
        search: SearchStyle::Hidden,
        ..no_button
    };
    let layout = taskbar_layout(surface, 420.0, bare, 6);
    assert_eq!(layout.apps.left(), 8.0);
    assert!(layout.start.is_none() && layout.search.is_none());
}

#[test]
fn compact_centered_strip_uses_spare_space_before_scrolling() {
    let surface = at(0., 0., 820., 48.);
    let layout = taskbar_layout(surface, 607., Appearance::default(), 6);
    assert!(layout.apps.width() >= 6. * TASK_PITCH);
    assert_eq!(layout.apps.right(), 607.);
    assert!(layout.start.unwrap().left() >= 8.);
    let sparse = taskbar_layout(surface, 607., Appearance::default(), 2);
    assert_eq!(
        (sparse.start.unwrap().left() + sparse.apps.right()) * 0.5,
        surface.center().x
    );
}

#[test]
fn taskbar_tray_keeps_full_clock_width_and_distinct_hit_targets() {
    let context = egui::Context::default();
    wiz_ui::configure_product_local(&context, Product::CoreWiz);
    let _ = context.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.painter();
        let time = "11:59 AM";
        let date = "Wed, 30 Sep";
        let clock_width = taskbar_clock_width(painter, time, Some(date));
        let time_width = painter
            .layout_no_wrap(
                time.to_owned(),
                fonts::font(ui.ctx(), 14.0, fonts::LABEL),
                colors().text,
            )
            .size()
            .x;
        let date_width = painter
            .layout_no_wrap(
                date.to_owned(),
                fonts::font(ui.ctx(), 10.5, fonts::REGULAR),
                colors().text,
            )
            .size()
            .x;
        assert!(clock_width >= time_width.max(date_width) + 18.0);

        for width in [440.0, 650.0] {
            let surface = at(0.0, 0.0, width, 48.0);
            let right = taskbar_right(Default::default(), surface, clock_width, 88.0);
            let controls = [
                right.shortcuts,
                right.status,
                right.clock,
                right.notifications,
                right.desktop,
            ];
            assert!(controls.iter().all(|rect| surface.contains_rect(*rect)));
            assert!(
                controls
                    .windows(2)
                    .all(|pair| pair[0].right() < pair[1].left())
            );
            let left = taskbar_layout(
                surface,
                right.shortcuts.left() - 8.0,
                Appearance::default(),
                6,
            );
            assert!(left.start.unwrap().right() < right.shortcuts.left());
            assert!(left.apps.right() < right.shortcuts.left());
        }
    });
}

#[test]
fn taskbar_combines_app_aliases_and_cycles_through_windows() {
    let pins = [
        Entry {
            label: "ZipWiz".into(),
            path: "zipwiz-desktop.exe".into(),
            kind: Kind::App,
        },
        Entry {
            label: "FileWiz".into(),
            path: "explorer.exe".into(),
            kind: Kind::App,
        },
        Entry {
            label: "Notepad".into(),
            path: "notepad.exe".into(),
            kind: Kind::App,
        },
    ];
    let tasks = [
        Task {
            id: 1,
            pid: 1,
            title: "First archive".into(),
            app: "zipwiz-desktop".into(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        },
        Task {
            id: 2,
            pid: 1,
            title: "Second archive".into(),
            app: "ZipWiz".into(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: true,
        },
        Task {
            id: 3,
            pid: 1,
            title: "FileWiz".into(),
            app: "FileWiz".into(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        },
        Task {
            id: 4,
            pid: 1,
            title: "Files".into(),
            app: "Explorer".into(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        },
    ];
    let data = View {
        taskbar_pins: None,
        apps: &[],
        places: &[],
        pins: &pins,
        files: &[],
        tasks: &tasks,
        active: 0,
        icons: &std::collections::HashMap::new(),
        app_icons: &std::collections::HashMap::new(),
        shortcut_ids: &std::collections::HashMap::new(),
        hotkey: "",
        clock: "",
        date: "",
        panel: Panel::Closed,
        session: false,
        shared: false,
        status: None,
        searching: false,
        file_search: false,
        appearance: Appearance {
            show_pins: true,
            ..Appearance::default()
        },
    };
    let groups = bar_apps(&data);
    assert_eq!(groups.len(), 4);
    assert_eq!(groups[0].windows.len(), 2);
    assert_eq!(
        groups[0].window_to_activate(0).map(|window| window.id),
        Some(1)
    );
    assert_eq!(
        groups[0].window_to_activate(1).map(|window| window.id),
        Some(2)
    );
    assert_eq!(groups[1].windows[0].id, 3);
    assert_eq!(groups[2].pin.unwrap().label, "Notepad");
    assert_eq!(groups[3].windows[0].id, 4);

    let hidden_pins = View {
        appearance: Appearance {
            show_pins: false,
            ..data.appearance
        },
        ..data
    };
    let groups = bar_apps(&hidden_pins);
    assert_eq!(groups.len(), 3);
    assert!(groups.iter().all(|group| !group.windows.is_empty()));
    assert_eq!(groups[1].pin.unwrap().label, "FileWiz");
}

#[test]
fn search_finds_settings_and_actions_by_other_words() {
    let first = |text: &str| {
        search::settings_and_actions(&search::SearchQuery::new(text), &[], 6)
            .first()
            .map(|item| match item {
                MenuItem::Command(command) => command.id,
                MenuItem::Page(page) => page.id,
                _ => "",
            })
    };
    assert_eq!(first("mute"), Some("mute"));
    assert_eq!(first("Settings"), Some("settings"));
    assert_eq!(first("control panel"), Some("settings"));
    assert_eq!(first("wallpaper"), Some("desktop"));
    assert_eq!(first("themes"), Some("themes"));
    assert_eq!(first("s"), None);
    assert_eq!(first("zzzz"), None);
    #[cfg(not(windows))]
    assert_eq!(first("reboot"), Some("restart"));
}

#[cfg(not(windows))]
#[test]
fn ending_the_session_takes_more_than_typing_and_enter() {
    let ends = |id: &str| {
        let command = crate::commands::ALL.iter().find(|c| c.id == id).unwrap();
        MenuItem::Command(command).needs_a_choice()
    };
    assert!(ends("restart") && ends("shut-down") && ends("sign-out"));
    assert!(!ends("lock") && !ends("sleep") && !ends("mute"));
}

#[cfg(target_os = "linux")]
#[test]
fn search_finds_single_options() {
    let page = |id: &str| {
        let mut pages = crate::pages::ALL.iter();
        pages.find(|page| page.id == id).unwrap()
    };
    let choice = |id, card, title| crate::pages::Choice {
        page: page(id),
        place: crate::mark::Place { card, title },
        near: "",
    };
    let choices: &'static [_] = Box::leak(Box::new([
        choice("mouse", "Mouse", "Speed"),
        choice("mouse", "Touchpad", "Speed"),
        choice("display", "Night light", "Warmer colors at night"),
        choice("display", "Night light", "Warmth"),
    ]));
    let found = |text: &str| -> Vec<_> {
        search::settings_and_actions(&search::SearchQuery::new(text), choices, 6)
            .into_iter()
            .filter_map(|item| match item {
                MenuItem::Choice(choice) => Some((choice.place.card, choice.place.title)),
                _ => None,
            })
            .collect()
    };
    // The page of both has "touchpad" in its name, but the card says it better.
    assert_eq!(
        found("touchpad speed"),
        [("Touchpad", "Speed"), ("Mouse", "Speed")]
    );
    assert_eq!(
        found("night light"),
        [("Night light", "Warmer colors at night")]
    );
    assert_eq!(found("speed").len(), 2);
    assert_eq!(found("wamrth"), [("Night light", "Warmth")]);
    // A page that is asked for by its name also shows its options.
    assert_eq!(found("display").len(), 2);
    assert_eq!(found("disp").len(), 2);
    assert_eq!(found("resolution").len(), 0);
    // "Right" is one letter from "night", and there are better answers.
    let right = |item: &MenuItem| matches!(item, MenuItem::Command(c) if c.id == "snap-right");
    let night = search::SearchQuery::new("night");
    let answers = search::settings_and_actions(&night, choices, 6);
    assert!(!answers.iter().any(right));
}

pub(super) fn view<'a>(apps: &'a [Entry], tasks: &'a [Task], appearance: Appearance) -> View<'a> {
    View {
        taskbar_pins: None,
        apps,
        places: &[],
        pins: &[],
        files: &[],
        tasks,
        active: 2,
        icons: Box::leak(Box::default()),
        app_icons: Box::leak(Box::default()),
        shortcut_ids: Box::leak(Box::default()),
        hotkey: "",
        clock: "",
        date: "",
        panel: Panel::Start,
        session: false,
        shared: false,
        status: None,
        searching: false,
        file_search: false,
        appearance,
    }
}

pub(super) fn named(label: &str) -> Entry {
    Entry {
        label: label.to_owned(),
        path: format!("{label}.exe").into(),
        kind: Kind::App,
    }
}

/// Start with a search box, fed one frame at a time.
struct Menu {
    context: egui::Context,
    surfaces: Surfaces,
    apps: [Entry; 3],
    look: Appearance,
    time: f64,
}

impl Menu {
    fn new(length: f32) -> Self {
        Self::with(length, Appearance::default())
    }

    fn with(length: f32, look: Appearance) -> Self {
        let context = egui::Context::default();
        wiz_ui::configure_product_local(&context, Product::CoreWiz);
        context.enable_accesskit();
        context.global_style_mut(|style| style.animation_time = length);
        let mut menu = Self {
            context,
            surfaces: Surfaces::default(),
            apps: ["Nova", "Notes", "Notepad"].map(named),
            look,
            time: 0.0,
        };
        // The box takes the keys from the second frame on.
        menu.frame(1.0, []);
        menu.frame(1.0, []);
        menu
    }

    fn frame(
        &mut self,
        later: f64,
        events: impl IntoIterator<Item = egui::Event>,
    ) -> (Option<Action>, egui::FullOutput) {
        self.time += later;
        let data = view(&self.apps, &[], self.look);
        let size = match self.look.launcher {
            Launcher::Start => vec2(crate::MENU_W, crate::MENU_H),
            Launcher::Middle => vec2(LAUNCHER_W, self.surfaces.launcher_height),
        };
        let surfaces = &mut self.surfaces;
        let mut action = None;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(self.time),
            predicted_dt: 0.0,
            events: events.into_iter().collect(),
            ..Default::default()
        };
        let output = self.context.run_ui(input, |ui| {
            egui::Frame::NONE.show(ui, |ui| {
                action = surfaces.menu(ui, &data).or(action.take());
            });
        });
        (action, output)
    }

    fn text(&mut self, text: &str) -> egui::FullOutput {
        self.frame(1.0, [egui::Event::Text(text.to_owned())]).1
    }

    fn key(&mut self, key: Key) -> Option<Action> {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        self.frame(1.0, [event]).0
    }

    /// The top of the row with this name, as it is drawn now.
    fn row(output: &egui::FullOutput, name: &str) -> Rect {
        let update = output.platform_output.accesskit_update.as_ref().unwrap();
        let bounds = update
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(name))
            .and_then(|(_, node)| node.bounds())
            .expect("a row");
        Rect::from_min_max(
            pos2(bounds.x0 as f32, bounds.y0 as f32),
            pos2(bounds.x1 as f32, bounds.y1 as f32),
        )
    }
}

pub(super) fn launched(action: Option<Action>) -> String {
    match action {
        Some(Action::Launch(entry)) => entry.label,
        other => format!("{other:?}"),
    }
}

#[test]
fn a_mark_the_person_moved_stays_on_its_entry() {
    let mut menu = Menu::new(wiz_ui::motion::LENGTH);
    menu.text("no");
    menu.key(Key::ArrowDown);
    menu.text("t");
    assert_eq!(menu.surfaces.selected, Some(0));
    assert_eq!(launched(menu.key(Key::Enter)), "Notes");
}

#[test]
fn a_mark_nobody_moved_follows_the_best_result() {
    let mut menu = Menu::new(wiz_ui::motion::LENGTH);
    menu.text("no");
    menu.frame(1.0, []);
    menu.text("t");
    assert_eq!(launched(menu.key(Key::Enter)), "Notes");
}

#[test]
fn a_pointed_at_row_keeps_the_mark() {
    let mut menu = Menu::new(0.0);
    menu.text("no");
    let row = Menu::row(&menu.frame(1.0, []).1, "Notepad").center();
    menu.frame(1.0, [egui::Event::PointerMoved(row)]);
    menu.frame(1.0, []);
    assert_eq!(menu.surfaces.selected, Some(2));
    menu.text("t");
    assert_eq!(launched(menu.key(Key::Enter)), "Notepad");
}

#[test]
fn a_click_counts_for_the_row_that_is_seen_while_it_glides() {
    let mut menu = Menu::new(wiz_ui::motion::LENGTH);
    menu.text("no");
    let before = Menu::row(&menu.frame(1.0, []).1, "Notes").top();
    menu.text("t");
    let seen = Menu::row(&menu.frame(0.02, []).1, "Notes");
    let end = before - 48.0;
    assert!(seen.top() < before && seen.top() > end, "{seen:?} {before}");
    let click = |pressed| egui::Event::PointerButton {
        pos: seen.center(),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    menu.frame(
        0.005,
        [egui::Event::PointerMoved(seen.center()), click(true)],
    );
    let action = menu.frame(0.005, [click(false)]).0;
    assert_eq!(launched(action), "Notes");
}

#[test]
fn rows_are_at_once_in_place_when_animations_are_off() {
    let mut menu = Menu::new(0.0);
    menu.text("no");
    let before = Menu::row(&menu.frame(1.0, []).1, "Notes").top();
    menu.text("t");
    let after = Menu::row(&menu.frame(0.001, []).1, "Notes").top();
    assert_eq!(before - after, 48.0);
}

fn launcher() -> Menu {
    let look = Appearance {
        launcher: Launcher::Middle,
        start_button: false,
        ..Appearance::default()
    };
    Menu::with(0.0, look)
}

#[test]
fn the_launcher_is_as_tall_as_what_it_shows() {
    let mut menu = launcher();
    let mut height = |text: &str| {
        menu.surfaces.query.clear();
        menu.text(text);
        // It is measured in one picture and right in the next.
        menu.frame(1.0, []);
        let found = menu.surfaces.launcher_height;
        menu.frame(1.0, []);
        assert_eq!(menu.surfaces.launcher_height, found, "{text}");
        found
    };
    // The last one also finds settings.
    let (none, two, many) = (height("qqqq"), height("e"), height("not"));
    assert!(none.max(two) < many && none != two, "{none} {two} {many}");
    assert!(many <= LAUNCHER_H);
    // The next time it opens as tall as it was.
    menu.surfaces.reset();
    assert_eq!(menu.surfaces.launcher_height, many);
}

#[test]
fn the_launcher_opens_what_is_marked() {
    let mut menu = launcher();
    menu.text("not");
    menu.key(Key::ArrowDown);
    assert_eq!(launched(menu.key(Key::Enter)), "Notepad");
    menu.text("e");
    menu.frame(1.0, []);
    let last = Menu::row(&menu.frame(1.0, []).1, "Notes");
    assert!(last.bottom() < menu.surfaces.launcher_height - 40.0);
}

#[test]
fn an_action_and_a_page_of_the_same_name_are_two_results() {
    let mut menu = launcher();
    menu.text("notifications");
    let output = menu.frame(1.0, []).1;
    let texts: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text()),
            _ => None,
        })
        .collect();
    let named = texts.iter().filter(|text| **text == "Notifications");
    // Windows keeps its own page for them.
    let results = if cfg!(target_os = "linux") { 2 } else { 1 };
    assert_eq!(named.count(), results, "{texts:?}");
    // The toolkit writes over the picture when two of them share an ID.
    let clash = texts.iter().find(|text| text.contains("use of widget ID"));
    assert_eq!(clash, None);
}

#[test]
fn start_pops_up_file_commands_at_the_pointer_and_runs_the_requested_row() {
    let mut menu = Menu::new(0.0);
    menu.apps[0] = Entry {
        label: "Nova".into(),
        path: std::env::temp_dir().join("Nova"),
        kind: Kind::Folder,
    };
    let folder = menu.apps[0].clone();
    menu.text("nova");
    let at = Menu::row(&menu.frame(1.0, []).1, "Nova").center();
    let pointer = |pos, button, pressed| egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    menu.frame(
        1.0,
        [
            egui::Event::PointerMoved(at),
            pointer(at, egui::PointerButton::Secondary, true),
        ],
    );
    menu.frame(0.02, [pointer(at, egui::PointerButton::Secondary, false)]);
    let popup = menu.frame(1.0, []).1;
    let open = Menu::row(&popup, "Open").center();
    assert!(!menu.surfaces.work.asking());
    menu.frame(
        1.0,
        [
            egui::Event::PointerMoved(open),
            pointer(open, egui::PointerButton::Primary, true),
        ],
    );
    let result = menu
        .frame(0.02, [pointer(open, egui::PointerButton::Primary, false)])
        .0;
    assert!(matches!(result, Some(Action::Launch(entry)) if entry == folder));
}
