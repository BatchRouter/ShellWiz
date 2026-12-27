//! Open windows for the taskbar.
#[path = "changes.rs"]
mod changes;
#[path = "ops.rs"]
pub(crate) mod ops;
use crate::window::RETAINED_ICON_EDGE;
pub use crate::window::Task;
use crate::wm;
pub use changes::Changes;
use eframe::egui::ColorImage;
use shellwiz::catalog::{self, desktop_entry, icon_theme};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use desktop_entry::{DesktopEntry, Index};

/// Window icons this large stay sharp in the taskbar at 250% scaling.
const SHARP_WINDOW_ICON: usize = 64;

#[derive(Default)]
struct Themed {
    /// The index the images were loaded for.
    index: Option<Arc<Index>>,
    images: HashMap<PathBuf, Option<Arc<ColorImage>>>,
}

thread_local! {
    static THEMED: RefCell<Themed> = RefCell::default();
}

pub fn scan() -> Vec<Task> {
    let index = desktop_entry::index();
    let mut tasks: Vec<_> = wm::get()
        .windows()
        .into_iter()
        // The settings window is an app window. The taskbar itself is not.
        .filter(|window| window.pid != std::process::id() || window.title == crate::settings::TITLE)
        .map(|window| task(&index, window))
        .collect();
    tasks.sort_unstable_by(|left, right| left.app.cmp(&right.app).then(left.id.cmp(&right.id)));
    tasks
}

fn task(index: &Arc<Index>, window: wm::Window) -> Task {
    // Our settings window must not be taken for another copy of ShellWiz.
    let entry = if ours(&window) {
        None
    } else {
        let executable = (window.pid != 0)
            .then(|| std::fs::read_link(format!("/proc/{}/exe", window.pid)).ok())
            .flatten();
        index
            .for_instance(&window.instance)
            .or_else(|| index.for_window(&window.app_id, executable.as_deref()))
    };
    let mut icon = window.icon.clone();
    if let Some(entry) = entry
        && icon
            .as_ref()
            .is_none_or(|icon| edge(icon) < SHARP_WINDOW_ICON)
        && let Some(themed) = themed(index, entry)
        && icon.as_ref().is_none_or(|icon| edge(&themed) > edge(icon))
    {
        icon = Some(themed);
    }
    Task {
        id: window.id,
        pid: window.pid,
        app: entry.map_or_else(|| app_name(&window), |entry| entry.name.clone()),
        // The entry's path lets the window group with its pin and share its icon.
        package: entry.map(|entry| entry.path.clone()),
        sunset_id: entry
            .and_then(identity)
            .or_else(|| wiz_icons::identity::app(&window.app_id.to_lowercase())),
        title: window.title,
        icon,
        minimized: window.minimized,
    }
}

fn edge(image: &ColorImage) -> usize {
    image.width().max(image.height())
}

fn themed(index: &Arc<Index>, entry: &DesktopEntry) -> Option<Arc<ColorImage>> {
    THEMED.with_borrow_mut(|themed| {
        if !themed.index.as_ref().is_some_and(|i| Arc::ptr_eq(i, index)) {
            themed.images.clear();
            themed.index = Some(index.clone());
        }
        themed
            .images
            .entry(entry.path.clone())
            .or_insert_with(|| artwork(entry).map(Arc::new))
            .clone()
    })
}

fn artwork(entry: &DesktopEntry) -> Option<ColorImage> {
    let (rgba, size) = icon_theme::art(&entry.icon, RETAINED_ICON_EDGE as u32)?;
    crate::window::icon_texture(rgba, size)
}

/// The Wiz art that matches an app, from the names Linux gives it.
fn identity(entry: &DesktopEntry) -> Option<&'static str> {
    let id = entry.id.strip_suffix(".desktop").unwrap_or(&entry.id);
    wiz_icons::identity::app(id).or_else(|| wiz_icons::identity::app(&entry.program))
}

/// Other apps can have a window called Settings as well.
fn ours(window: &wm::Window) -> bool {
    window.pid == std::process::id() && window.title == crate::settings::TITLE
}

fn app_name(window: &wm::Window) -> String {
    if ours(window) {
        crate::settings::APP.into()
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

/// What the app of a window is known by. Our own windows have no such name.
pub(crate) fn known_as(task: &Task) -> Option<String> {
    let mut all = wm::get().windows().into_iter();
    let window = all.find(|window| window.id == task.id && !window.dialog)?;
    let name = window.known_as();
    (window.pid != std::process::id() && !name.is_empty()).then(|| name.to_owned())
}

/// The installed app behind a window, for pinning and opening it again.
pub(crate) fn relaunch_entry(task: &Task) -> Option<catalog::Entry> {
    let index = desktop_entry::index();
    let entry = index.by_path(task.package.as_deref()?)?;
    Some(catalog::Entry {
        label: entry.name.clone(),
        path: entry.path.clone(),
        kind: catalog::Kind::App,
    })
}

/// The Wiz icon ID and the original artwork for an entry from the catalog.
pub fn entry_artwork(path: &Path) -> (Option<&'static str>, Option<ColorImage>) {
    let index = desktop_entry::index();
    index
        .by_path(path)
        .map_or((None, None), |entry| (identity(entry), artwork(entry)))
}
