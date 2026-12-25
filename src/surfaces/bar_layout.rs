//! Where the parts of the taskbar go, in a row or in a column.
use super::*;

/// The sliver at the far end that shows the desktop.
const DESKTOP: f32 = 12.0;

pub(super) struct TaskbarRight {
    pub(super) shortcuts: Rect,
    pub(super) status: Rect,
    pub(super) clock: Rect,
    pub(super) notifications: Rect,
    pub(super) desktop: Rect,
}

/// The tray at the far end: the right of a row, the foot of a column.
pub(super) fn taskbar_right(
    dock: Dock,
    surface: Rect,
    clock_length: f32,
    indicator_length: f32,
) -> TaskbarRight {
    let part =
        |end: f32, length: f32, across: f32| dock.part(surface, end - length, length, 0.0, across);
    let whole = if dock.vertical() {
        surface.width()
    } else {
        surface.height()
    };
    // A clock that is stacked has the width of the column.
    let clock_across = if dock.vertical() { whole - 6.0 } else { 38.0 };
    let desktop = part(dock.end(surface), DESKTOP, whole);
    let notifications = part(dock.start(desktop) - 3.0, 36.0, 36.0);
    let clock = part(dock.start(notifications) - 4.0, clock_length, clock_across);
    let status = part(dock.start(clock) - 4.0, indicator_length, 34.0);
    let shortcuts = part(dock.start(status) - 4.0, 36.0, 36.0);
    TaskbarRight {
        shortcuts,
        status,
        clock,
        notifications,
        desktop,
    }
}

pub(super) fn taskbar_clock_width(painter: &Painter, clock: &str, date: Option<&str>) -> f32 {
    let width = |value: &str, points, weight| {
        painter
            .layout_no_wrap(
                value.to_owned(),
                fonts::font(painter.ctx(), points, weight),
                colors().text,
            )
            .size()
            .x
    };
    let clock = width(clock, 14.0, fonts::LABEL);
    let date = date.map_or(0.0, |date| width(date, 10.5, fonts::REGULAR));
    (clock.max(date).ceil() + 18.0).max(56.0)
}

pub(super) struct TaskbarLayout {
    pub(super) start: Option<Rect>,
    pub(super) search: Option<Rect>,
    pub(super) apps: Rect,
    /// What Start and search take before the apps.
    pub(super) controls: f32,
}

/// The row with `app_count` apps that have only their icons.
#[cfg(test)]
pub(super) fn taskbar_layout(
    surface: Rect,
    row_right: f32,
    appearance: Appearance,
    app_count: usize,
) -> TaskbarLayout {
    let apps = app_count as f32 * appearance.bar_size.measures().pitch;
    let wide = Dock::of(&appearance).length(surface);
    taskbar_layout_for(surface, row_right, appearance, apps, wide)
}

/// The row from Start to the last app, when the apps take `apps_length` and
/// have to end before `row_end`. `wide` is how long a bar on this screen can
/// be, which says how large search may be.
pub(super) fn taskbar_layout_for(
    surface: Rect,
    row_end: f32,
    appearance: Appearance,
    apps_length: f32,
    wide: f32,
) -> TaskbarLayout {
    let dock = Dock::of(&appearance);
    let measures = appearance.bar_size.measures();
    let row_start = dock.start(surface) + 8.0;
    let row_available = (row_end - row_start).max(0.0);
    let (start_length, start_room) = if appearance.start_button {
        (measures.button + 2.0, measures.button + 6.0)
    } else {
        (0.0, 0.0)
    };
    let preferred_search: f32 = match appearance.search {
        SearchStyle::Box if !dock.vertical() && wide >= 710.0 => 152.0,
        SearchStyle::Box if !dock.vertical() && wide >= 485.0 => 104.0,
        SearchStyle::Box | SearchStyle::Icon => 37.0,
        SearchStyle::Hidden => 0.0,
    };
    let search_length = preferred_search.min((row_available - start_room - 4.0).max(0.0));
    let search_length = if search_length >= 25.0 {
        search_length
    } else {
        0.0
    };
    let controls = start_room
        + if search_length > 0.0 {
            search_length + 4.0
        } else {
            0.0
        };
    let desired = controls + apps_length;
    let center = dock.along(surface.center());
    // Start centered. As the strip fills, spend the empty space before it
    // before introducing a scrollbar or hiding any running apps.
    let row_length = desired.min(row_available);
    let first = if appearance.left || dock.floating {
        row_start
    } else {
        (center - row_length * 0.5).clamp(row_start, (row_end - row_length).max(row_start))
    };
    let button = measures.button;
    let start = (start_length > 0.0).then(|| dock.part(surface, first, start_length, 0.0, button));
    let search_across = if dock.vertical() {
        button
    } else {
        measures.search
    };
    let search = (search_length > 0.0).then(|| {
        let at = first + start_room;
        dock.part(surface, at, search_length, 0.0, search_across)
    });
    // Three points more, for the bar that scrolls the apps.
    let apps_length = (row_length - controls).max(0.0);
    let apps = dock.part(surface, first + controls, apps_length, 1.5, button + 3.0);
    TaskbarLayout {
        start,
        search,
        apps,
        controls,
    }
}
