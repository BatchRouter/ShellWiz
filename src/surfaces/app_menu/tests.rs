use super::*;
use crate::model::{Appearance, Panel};
use eframe::egui::{Context, Event, RawInput};

fn task(id: isize, pid: u32) -> Task {
    Task {
        id,
        pid,
        title: format!("Editor document {id}"),
        app: "Editor".into(),
        package: None,
        sunset_id: None,
        icon: None,
        minimized: true,
    }
}

fn context() -> Context {
    let ctx = Context::default();
    wiz_ui::configure_product_local(&ctx, wiz_ui::Product::ShellWiz);
    ctx
}

fn frame(ctx: &Context, menu: &mut AppMenu, tasks: &[Task], key: Option<Key>) -> Option<Action> {
    let bounds = at(0.0, 0.0, 440.0, 490.0);
    let bar = at(0.0, 442.0, 440.0, 48.0);
    let icons = HashMap::new();
    let app_icons = HashMap::new();
    let view = View {
        appearance: Appearance::default(),
        apps: &[],
        places: &[],
        pins: &[],
        taskbar_pins: None,
        files: &[],
        tasks,
        active: 0,
        icons: &icons,
        app_icons: &app_icons,
        shortcut_ids: &HashMap::new(),
        hotkey: "",
        clock: "",
        date: "",
        panel: Panel::TaskMenu,
        session: false,
        shared: true,
        status: None,
        searching: false,
        file_search: false,
    };
    // Keep the headless test independent of the desktop window census.
    for task in tasks {
        menu.executable.insert(window_id(task), None);
    }
    let rect = menu.rect(bar, bounds, &view);
    let mut action = None;
    let _ = ctx.run_ui(
        RawInput {
            screen_rect: Some(bounds),
            events: key
                .into_iter()
                .flat_map(|key| {
                    [true, false].map(|pressed| Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    })
                })
                .collect(),
            ..RawInput::default()
        },
        |ui| {
            let mut pane = crate::region(ui, rect, "test_app_menu");
            action = menu.show(&mut pane, &view).or_else(|| action.take());
        },
    );
    action
}

#[test]
fn keyboard_selects_the_exact_group_window_and_focuses_switch() {
    let ctx = context();
    let tasks = [task(1, 21), task(2, 22)];
    let mut menu = AppMenu::new("editor".into(), 210.0, None);
    assert!(frame(&ctx, &mut menu, &tasks, None).is_none());
    assert!(frame(&ctx, &mut menu, &tasks, Some(Key::Enter)).is_none());
    assert!(menu.chooser == Some(Chooser::Window));
    assert!(frame(&ctx, &mut menu, &tasks, None).is_none());
    assert!(frame(&ctx, &mut menu, &tasks, Some(Key::End)).is_none());
    assert!(frame(&ctx, &mut menu, &tasks, Some(Key::Enter)).is_none());
    assert_eq!(menu.selected, Some((2, 22)));
    let reordered = [tasks[1].clone(), tasks[0].clone()];
    assert!(frame(&ctx, &mut menu, &reordered, None).is_none());
    assert!(matches!(
        frame(&ctx, &mut menu, &reordered, Some(Key::Enter)),
        Some(Action::WindowOp(Op::Activate, 2, 22))
    ));
    let recycled = [task(2, 77), tasks[0].clone()];
    assert!(frame(&ctx, &mut menu, &recycled, Some(Key::Enter)).is_none());
    assert_eq!(menu.selected, Some((2, 22)));
}

#[test]
fn end_task_without_a_group_selection_opens_a_chooser() {
    let ctx = context();
    let tasks = [task(1, 21), task(2, 22)];
    let mut menu = AppMenu::new("editor".into(), 210.0, None);
    assert!(frame(&ctx, &mut menu, &tasks, None).is_none());
    assert!(frame(&ctx, &mut menu, &tasks, Some(Key::End)).is_none());
    assert!(frame(&ctx, &mut menu, &tasks, Some(Key::Enter)).is_none());
    assert!(menu.chooser == Some(Chooser::End));
    assert!(menu.confirmation.is_none());
    assert!(menu.selected.is_none());
}

#[test]
fn previews_remain_single_window_menus_even_in_multi_window_groups() {
    let ctx = context();
    let tasks = [task(1, 21), task(2, 22)];
    let mut menu = AppMenu::new("editor".into(), 10.0, Some((2, 22)));
    assert!(frame(&ctx, &mut menu, &tasks, None).is_none());
    assert_eq!(menu.opened_windows.as_deref(), Some(&[(2, 22)][..]));
    assert!(matches!(
        frame(&ctx, &mut menu, &tasks, Some(Key::Enter)),
        Some(Action::WindowOp(Op::Activate, 2, 22))
    ));
    assert!(frame(&ctx, &mut menu, &tasks[..1], Some(Key::Enter)).is_none());
}

#[test]
fn close_group_excludes_new_windows_and_reassigned_handles() {
    let mut menu = AppMenu::new("editor".into(), 210.0, None);
    let originals = [task(1, 21), task(2, 22), task(3, 23)];
    menu.capture(&originals.iter().collect::<Vec<_>>());
    let churn = [task(1, 99), task(2, 22), task(3, 23), task(4, 24)];
    let live = menu.live_windows(&churn.iter().collect::<Vec<_>>());
    assert!(matches!(
        menu.run_command(Command::CloseGroup, None, &live, None, None),
        Some(Action::CloseGroup(windows)) if windows == [(2, 22), (3, 23)]
    ));
}
