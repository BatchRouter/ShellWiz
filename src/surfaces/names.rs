//! A button for every window, with its name, and the numbers on the apps.
use super::*;
use crate::{model::Grouping, tasks::ops::Op};

/// The widest button with a name.
pub(super) const NAMED: f32 = 160.0;
/// Narrower than this, names say little, and "when full" groups instead.
const READABLE: f32 = 100.0;
/// So much next to the icon is needed for a name to be worth it.
const NAME_ROOM: f32 = 40.0;

/// The buttons of the bar and how wide each one is. `room` is what the row of
/// apps may take, and `pitch` the width of a button with just an icon. In a
/// column, `narrow`, no button has its name.
pub(super) fn buttons<'a>(
    apps: &[BarApp<'a>],
    grouping: Grouping,
    room: f32,
    pitch: f32,
    narrow: bool,
) -> (Vec<BarApp<'a>>, Vec<f32>) {
    let windows: usize = apps.iter().map(|app| app.windows.len()).sum();
    let alone = apps.iter().filter(|app| app.windows.is_empty()).count();
    let each = (room - alone as f32 * pitch) / windows.max(1) as f32;
    let named = match grouping {
        Grouping::Always => false,
        Grouping::WhenFull => each >= if narrow { pitch } else { READABLE },
        Grouping::Never => true,
    };
    let widest = if narrow { pitch } else { NAMED.max(pitch) };
    let width = each.clamp(pitch, widest).floor();
    let mut found = (Vec::new(), Vec::new());
    for app in apps {
        let button = |only: Option<&'a Task>| BarApp {
            key: app.key.clone(),
            pin: app.pin,
            windows: app.windows.clone(),
            only,
            number: None,
        };
        if named && !app.windows.is_empty() {
            for window in &app.windows {
                found.0.push(button(Some(window)));
                found.1.push(width);
            }
        } else {
            found.0.push(button(None));
            found.1.push(pitch);
        }
    }
    found
}

/// The width of each app with all its buttons, in the order of the bar.
pub(super) fn app_widths(buttons: &[BarApp<'_>], widths: &[f32]) -> Vec<f32> {
    let mut found: Vec<f32> = Vec::new();
    let mut last = None;
    for (button, width) in buttons.iter().zip(widths) {
        match found.last_mut() {
            Some(sum) if last == Some(&button.key) => *sum += width,
            _ => found.push(*width),
        }
        last = Some(&button.key);
    }
    found
}

/// The first button of each of the first ten apps gets its number, unless the
/// desktop has that key. `ours` has a bit for each place that is ours.
pub(super) fn number(buttons: &mut [BarApp<'_>], ours: u16) {
    let mut last = String::new();
    let mut place = 0;
    for button in buttons {
        if button.key != last {
            last.clone_from(&button.key);
            place += 1;
            let ours = place <= 10 && ours & (1 << (place - 1)) != 0;
            button.number = ours.then_some((place % 10) as u8);
        }
    }
}

/// Super and a number starts the app, or shows its next window. It never
/// puts a window away.
pub(super) fn chosen(app: &BarApp<'_>, active: isize) -> Option<Action> {
    app.window_to_activate(active)
        .map(|window| Action::WindowOp(Op::Activate, window.id, window.pid))
        .or_else(|| app.pin.map(|entry| Action::Launch(entry.clone())))
}

/// Where the icon of a button goes, and whether a name fits beside it. It
/// leaves room for the line at the screen edge, toward `out`.
pub(super) fn icon_place(rect: Rect, icon: f32, named: bool, out: Vec2) -> (Pos2, bool) {
    let named = named && rect.width() >= icon + NAME_ROOM;
    let x = if named {
        rect.left() + 6.0 + icon * 0.5
    } else {
        rect.center().x
    };
    (pos2(x, rect.center().y) - out * 2.0, named)
}

pub(super) fn name(painter: &Painter, rect: Rect, icon: f32, title: &str) {
    let text = Rect::from_min_max(
        pos2(rect.left() + icon + 13.0, rect.top()),
        pos2(rect.right() - 6.0, rect.bottom() - 3.0),
    );
    let align = egui::Align::LEFT;
    clipped_text(
        painter,
        text,
        title,
        12.5,
        fonts::REGULAR,
        colors().text,
        align,
    );
}

pub(super) fn badge(painter: &Painter, icon: Rect, number: u8) {
    let center = icon.right_top() + vec2(-3.0, 5.0);
    painter.circle(
        center,
        7.0,
        colors().bg,
        Stroke::new(1.0_f32, colors().accent),
    );
    text(
        painter,
        center,
        Align2::CENTER_CENTER,
        &number.to_string(),
        10.0,
        fonts::LABEL,
        colors().text,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surfaces::tests::{named, view};

    fn data<'a>(pins: &'a [Entry], tasks: &'a [Task]) -> View<'a> {
        View {
            pins,
            ..view(&[], tasks, Appearance::default())
        }
    }

    fn task(id: isize, app: &str) -> Task {
        Task {
            id,
            pid: 1,
            title: format!("{app} {id}"),
            app: app.to_owned(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        }
    }

    fn widths(grouping: Grouping, windows: usize, room: f32) -> Vec<f32> {
        let pins = [named("Editor"), named("Mail")];
        let tasks: Vec<_> = (1..=windows as isize)
            .map(|id| task(id, "Editor"))
            .collect();
        let data = data(&pins, &tasks);
        buttons(&bar_apps(&data), grouping, room, 42.0, false).1
    }

    #[test]
    fn a_name_takes_up_to_160_points_and_shrinks_to_the_icon() {
        // Two windows of one pinned app, and another pin without any.
        assert_eq!(widths(Grouping::Always, 2, 900.0), [42.0, 42.0]);
        assert_eq!(widths(Grouping::Never, 2, 900.0), [160.0, 160.0, 42.0]);
        let narrow = widths(Grouping::Never, 14, 700.0);
        assert_eq!(narrow[0], 47.0);
        assert!(narrow.iter().sum::<f32>() <= 700.0);
        // No room at all: icons, and the row scrolls.
        assert_eq!(widths(Grouping::Never, 14, 300.0)[0], 42.0);
    }

    #[test]
    fn when_full_groups_only_once_the_names_no_longer_fit() {
        assert_eq!(widths(Grouping::WhenFull, 3, 900.0).len(), 4);
        assert_eq!(
            widths(Grouping::WhenFull, 3, 342.0),
            [100.0, 100.0, 100.0, 42.0]
        );
        assert_eq!(widths(Grouping::WhenFull, 3, 341.0), [42.0, 42.0]);
    }

    #[test]
    fn numbers_count_apps_and_show_one_window_after_the_other() {
        let pins = [named("Editor"), named("Mail")];
        let tasks = [task(1, "Editor"), task(2, "Editor"), task(3, "Paint")];
        let data = data(&pins, &tasks);
        let apps = bar_apps(&data);
        let (mut all, widths) = buttons(&apps, Grouping::Never, 900.0, 42.0, false);
        number(&mut all, 0x3ff);
        let numbers: Vec<_> = all.iter().map(|button| button.number).collect();
        assert_eq!(numbers, [Some(1), None, Some(2), Some(3)]);
        assert_eq!(app_widths(&all, &widths), [320.0, 42.0, 160.0]);
        // The desktop has Super and 2.
        number(&mut all, 0x3ff & !2);
        let numbers: Vec<_> = all.iter().map(|button| button.number).collect();
        assert_eq!(numbers, [Some(1), None, None, Some(3)]);
        let shown = |place: usize, active| match chosen(&apps[place], active) {
            Some(Action::WindowOp(Op::Activate, id, _)) => Some(id),
            _ => None,
        };
        assert_eq!(
            (shown(0, 0), shown(0, 1), shown(0, 2)),
            (Some(1), Some(2), Some(1))
        );
        // The only window stays in front, and an app without one starts.
        assert_eq!(shown(2, 3), Some(3));
        assert!(matches!(chosen(&apps[1], 0), Some(Action::Launch(_))));
    }
}
