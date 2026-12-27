//! Files dropped on an app of the taskbar open in it.
use std::path::PathBuf;

use super::*;

fn id() -> Id {
    Id::new("files over the taskbar")
}

/// Keeps where dragged files are. egui does not hear of the pointer while
/// another window drags, so the window system is asked.
pub(crate) fn seen(ctx: &egui::Context, pointer: impl FnOnce() -> Option<Pos2>) {
    let any = ctx
        .input(|input| !input.raw.hovered_files.is_empty() || !input.raw.dropped_files.is_empty());
    if any {
        // Nothing tells us that the files moved on.
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
    }
    let at = any.then(pointer).flatten();
    ctx.data_mut(|data| {
        data.remove::<Pos2>(id());
        if let Some(at) = at {
            data.insert_temp(id(), at);
        }
    });
}

/// Marks the app under dragged files, and opens them when they are let go.
pub(super) fn on(ui: &Ui, rect: Rect, app: &BarApp<'_>, data: &View<'_>) -> Option<Action> {
    let at = ui.data(|data| data.get_temp::<Pos2>(id()))?;
    if !rect.contains(at) {
        return None;
    }
    let files: Vec<PathBuf> = ui.input(|input| {
        let dropped = input.raw.dropped_files.iter();
        dropped.filter_map(|file| file.path.clone()).collect()
    });
    if files.is_empty() {
        let line = Stroke::new(1.5_f32, colors().accent);
        ui.painter()
            .rect_stroke(rect, 8.0, line, StrokeKind::Inside);
        return None;
    }
    Some(Action::OpenWith(entry(app, data), files))
}

/// The launcher of a button. A window without one gets an entry that only has
/// its name, which then says that it cannot open files.
fn entry(app: &BarApp<'_>, data: &View<'_>) -> Entry {
    app.pin
        .or_else(|| {
            data.apps
                .iter()
                .find(|entry| entry.kind == Kind::App && app_key(&entry.label) == app.key)
        })
        .cloned()
        .unwrap_or_else(|| Entry {
            label: app.label().to_owned(),
            path: PathBuf::new(),
            kind: Kind::App,
        })
}
