//! Open windows for the taskbar.
#[path = "ops.rs"]
pub(crate) mod ops;
pub use crate::window::Task;
use crate::wm;
use eframe::egui::ColorImage;
use std::path::Path;

pub fn scan() -> Vec<Task> {
    let mut tasks: Vec<_> = wm::get()
        .windows()
        .into_iter()
        // The settings window is an app window. The taskbar itself is not.
        .filter(|window| window.pid != std::process::id() || window.title == crate::settings::TITLE)
        .map(|window| Task {
            id: window.id,
            pid: window.pid,
            app: app_name(&window),
            title: window.title,
            package: None,
            sunset_id: wiz_icons::identity::app(&window.app_id.to_lowercase()),
            icon: window.icon,
            minimized: window.minimized,
        })
        .collect();
    tasks.sort_unstable_by(|left, right| left.app.cmp(&right.app).then(left.id.cmp(&right.id)));
    tasks
}

fn app_name(window: &wm::Window) -> String {
    if window.title == crate::settings::TITLE {
        "ShellWiz Settings".into()
    } else if window.app_id.is_empty() {
        window.title.clone()
    } else {
        window.app_id.clone()
    }
}

pub fn foreground() -> isize {
    wm::get().active()
}

pub fn switch_to(task: &Task, minimize_active: bool) -> Result<(), String> {
    if minimize_active && !task.minimized {
        minimize(task.id)
    } else {
        activate(task.id)
    }
}

pub fn activate(id: isize) -> Result<(), String> {
    wm::get().apply(ops::Op::Activate, id)
}

pub fn minimize(id: isize) -> Result<(), String> {
    wm::get().apply(ops::Op::Minimize, id)
}

/// The program behind a window that has no entry in Start.
pub(crate) fn relaunch_entry(_task: &Task) -> Option<crate::catalog::Entry> {
    None
}

/// The Wiz icon ID and the original artwork for an entry from the catalog.
pub fn entry_artwork(_path: &Path) -> (Option<&'static str>, Option<ColorImage>) {
    (None, None)
}
