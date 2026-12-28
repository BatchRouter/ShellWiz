//! The pointer, the keys and files dragged in.

use super::*;
use crate::motion;
use std::{
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

impl Icons {
    /// The empty part of the desktop.
    pub(super) fn ground(
        &mut self,
        ui: &mut Ui,
        ground: &Response,
        desk: &Desk,
        places: &[Spot],
        acts: &mut Vec<Act>,
    ) {
        if ground.clicked() || ground.secondary_clicked() || ground.drag_started() {
            if !ui.input(|input| input.modifiers.command) {
                self.selected.clear();
            }
            self.finish_rename(ui);
        }
        if ground.drag_started() {
            self.band = ui.input(|input| input.pointer.press_origin());
        }
        if let Some(from) = self.band {
            if let Some(to) = ground.interact_pointer_pos().filter(|_| ground.dragged()) {
                let band = Rect::from_two_pos(from, to);
                self.faded = Some(band);
                self.selected = self
                    .items
                    .iter()
                    .zip(places)
                    .filter(|(_, place)| desk.rect(**place).shrink(14.).intersects(band))
                    .map(|(item, _)| item.key())
                    .collect();
            } else {
                self.band = None;
            }
        }
        let mut menu = egui::Popup::context_menu(ground).sense(Sense::CLICK);
        // The taskbar lies over an edge of this window, where egui sees room.
        if let Some(place) = menu.get_popup_rect()
            && let Some(screen) = self.screens.iter().find(|s| s.area.contains(place.min))
        {
            let moved = above(place, screen.area);
            if moved != place.min {
                menu = menu.at_position(moved);
            }
        }
        menu.show(|ui| {
            contextwiz::menu(ui, |ui| {
                let mut keyboard = crate::access::menu_by_key(ui.ctx());
                let mut pick = |ui: &mut Ui, label: &str, act: Act| {
                    let button = contextwiz::button(ui, label, "", true);
                    if std::mem::take(&mut keyboard) {
                        button.request_focus();
                    }
                    if button.clicked() {
                        acts.push(act);
                        ui.close();
                    }
                };
                let folder = native::folder();
                if let Some(folder) = folder {
                    pick(ui, "New folder", Act::NewFolder);
                    pick(ui, "New text file", Act::NewFile);
                    pick(ui, "Paste", Act::Paste(folder.clone()));
                    contextwiz::separator(ui);
                    pick(
                        ui,
                        "Open as a folder",
                        Act::Go(Action::Launch(Entry {
                            label: "Desktop".into(),
                            path: folder,
                            kind: Kind::Folder,
                        })),
                    );
                    pick(ui, "Open a terminal here", Act::Terminal);
                }
                if !view::kept(&self.look) {
                    pick(ui, "Arrange the icons", Act::Arrange);
                }
                self.own_entries(ui);
                let chosen = self.view_menu(ui);
                contextwiz::separator(ui);
                let page = Action::SettingsPage("desktop");
                pick(ui, "Background and widgets", Act::Go(page));
                pick(ui, "Settings", Act::Go(Action::Settings));
                acts.extend(chosen.map(Act::Choose));
            })
        });
    }

    /// The selection box, which leaves softly once the button is let go.
    pub(super) fn fade_band(&mut self, ui: &Ui) {
        let speed = wiz_ui::motion::Speed::Large;
        let shown = wiz_ui::motion::shown(ui.ctx(), "selection box", self.band.is_some(), speed);
        if shown <= 0. {
            if self.band.is_none() {
                self.faded = None;
            }
            return;
        }
        if let Some(band) = self.faded {
            let accent = colors().accent.gamma_multiply(shown);
            ui.painter().rect(
                band,
                3,
                accent.gamma_multiply(0.18),
                Stroke::new(1.0_f32, accent.gamma_multiply(0.8)),
                StrokeKind::Inside,
            );
        }
    }

    /// Shows what is being dragged and puts it down at the end.
    pub(super) fn drop_items(
        &mut self,
        ui: &Ui,
        desk: &Desk,
        places: &[Spot],
        pointer: Option<Pos2>,
        sunset: bool,
    ) {
        let out = self.out.as_ref();
        if out.is_some_and(|out| out.released() && out.outside()) {
            // Over another app's window the files are that app's business.
            (self.drag, self.out) = (None, None);
            ui.ctx().request_repaint();
        }
        let (Some(from), Some(at)) = (self.drag, pointer) else {
            return;
        };
        let offset = at - from;
        let layer = egui::LayerId::new(egui::Order::Tooltip, ui.id().with("dragged"));
        let painter = ui.ctx().layer_painter(layer);
        for (item, &place) in self.items.iter().zip(places) {
            if self.selected.contains(&item.key()) {
                let rect = desk.rect(place).shrink(4.).translate(offset);
                self.draw(&painter, item, rect, sunset, 0.85, true);
            }
        }
        if ui.input(|input| input.pointer.any_down()) {
            return;
        }
        // The release came here although another window is under the pointer.
        let outside = self.out.take().is_some_and(|out| out.outside());
        self.drag = None;
        ui.ctx().request_repaint();
        if outside {
            return;
        }
        let target = self.items.iter().zip(places).find(|(item, place)| {
            !self.selected.contains(&item.key())
                && accepts(item)
                && desk.rect(**place).shrink(4.).contains(at)
        });
        if let Some((target, _)) = target {
            let operation = if target.origin == Origin::Trash {
                Operation::Recycle {
                    paths: self.chosen(),
                }
            } else {
                let paths = self.chosen();
                Operation::Transfer {
                    cut: same_drive(&paths, &target.entry.path),
                    paths,
                    destination: target.entry.path.clone(),
                }
            };
            if !self.chosen().is_empty() {
                self.start(ui, 0, operation, None);
            }
            return;
        }
        self.ease_from(ui, desk, places, offset);
        // Kept in order, the icons go back to their places.
        if view::kept(&self.look) {
            return;
        }
        let moved: Vec<_> = self
            .items
            .iter()
            .zip(places)
            .filter(|(item, _)| self.selected.contains(&item.key()))
            .map(|(item, place)| (item.key(), *place))
            .collect();
        let still: HashSet<_> = self
            .items
            .iter()
            .zip(places)
            .filter(|(item, _)| !self.selected.contains(&item.key()))
            .map(|(_, place)| *place)
            .collect();
        self.cells.extend(shift(&moved, still, offset, desk));
        self.save();
    }

    /// Lets the dropped icons travel from where they were let go.
    fn ease_from(&self, ui: &Ui, desk: &Desk, places: &[Spot], offset: Vec2) {
        for (item, &place) in self.items.iter().zip(places) {
            let key = item.key();
            if self.selected.contains(&key) {
                let dropped = desk.rect(place).shrink(4.).translate(offset);
                motion::hold(ui.ctx(), travel(&key), dropped.min.to_vec2());
            }
        }
    }

    /// Whether the keyboard was sent here since the last time. An icon is only
    /// chosen for somebody who asked: a window that closes also leaves the
    /// keyboard here, and Delete must not hit a file that nobody picked.
    pub fn called(&mut self, calls: u32) -> bool {
        let called = self.call.replace(calls).is_some_and(|last| last != calls);
        self.entering |= called;
        called
    }

    /// Puts the keyboard on the chosen icon, or on the first one.
    pub(super) fn enter(&self, ui: &Ui) {
        let mut keys = self.items.iter().map(Item::key);
        let chosen = keys.clone().find(|key| self.selected.contains(key));
        if let Some(key) = chosen.or_else(|| keys.next()) {
            let id = ui.id().with(("icon", &key));
            ui.memory_mut(|memory| memory.request_focus(id));
        }
    }

    /// Where Shift+F10 opens a menu when no control has the keyboard: on the
    /// chosen icon, or in the middle of the desktop.
    pub(super) fn menu_point(&self, desk: &Desk, places: &[Spot], whole: Rect) -> Pos2 {
        let chosen = self.items.iter().zip(places);
        let chosen = chosen
            .filter(|(item, _)| self.selected.contains(&item.key()))
            .map(|(_, place)| desk.rect(*place).center())
            .next();
        chosen.unwrap_or_else(|| whole.center())
    }

    /// Ctrl and an arrow move the chosen icons one place, as dragging does.
    fn move_chosen(&mut self, ui: &Ui, desk: &Desk, places: &[Spot], step: Vec2) {
        if view::kept(&self.look) {
            return;
        }
        let chosen = |item: &Item| self.selected.contains(&item.key());
        let moved: Vec<_> = self
            .items
            .iter()
            .zip(places)
            .filter(|(item, _)| chosen(item))
            .map(|(item, place)| (item.key(), *place))
            .collect();
        let Some((_, first)) = moved.first() else {
            return;
        };
        let size = desk.rect(*first).size();
        let still = self
            .items
            .iter()
            .zip(places)
            .filter(|(item, _)| !chosen(item))
            .map(|(_, place)| *place)
            .collect();
        let offset = vec2(step.x * size.x, step.y * size.y);
        self.cells.extend(shift(&moved, still, offset, desk));
        self.save();
        ui.ctx().request_repaint();
    }

    pub(super) fn keys(&mut self, ui: &Ui, desk: &Desk, places: &[Spot], acts: &mut Vec<Act>) {
        let clipboard = clipboard_key(ui.ctx());
        // An icon that Tab came to is not in the way of its own keys.
        let held = ui.memory(|memory| memory.focused());
        let on_icon = self
            .items
            .iter()
            .any(|item| held == Some(ui.id().with(("icon", &item.key()))));
        let free = ui.input(|input| input.focused)
            && (held.is_none() || on_icon)
            && self.question.is_none()
            && self.properties.is_none()
            && !egui::Popup::is_any_open(ui.ctx());
        if !free {
            return;
        }
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let single = self
            .items
            .iter()
            .find(|item| self.selected.len() == 1 && self.selected.contains(&item.key()))
            .cloned();
        if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::A)) {
            self.selected = self.items.iter().map(Item::key).collect();
        }
        if pressed(Key::Escape) {
            if let Some(out) = self.out.take() {
                out.cancel();
            }
            self.selected.clear();
            self.left = true;
        }
        if pressed(Key::Delete) {
            acts.push(Act::Trash);
        }
        if !on_icon && pressed(Key::Enter) {
            acts.extend(single.clone().map(Act::Open));
        }
        if pressed(Key::F2) {
            acts.extend(single.clone().map(Act::Rename));
        }
        match clipboard {
            Some(ClipboardKey::Copy) => acts.push(Act::Copy(false)),
            Some(ClipboardKey::Cut) => acts.push(Act::Copy(true)),
            Some(ClipboardKey::Paste) => acts.extend(native::folder().map(Act::Paste)),
            None => {}
        }
        let arrows = [
            (Key::ArrowUp, vec2(0., -1.)),
            (Key::ArrowDown, vec2(0., 1.)),
            (Key::ArrowLeft, vec2(-1., 0.)),
            (Key::ArrowRight, vec2(1., 0.)),
        ];
        let moving = arrows
            .into_iter()
            .find(|(key, _)| ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, *key)));
        if let Some((_, step)) = moving {
            self.move_chosen(ui, desk, places, step);
        }
        // With an icon focused the arrows move the focus, and the choice goes
        // with it.
        let step = arrows
            .into_iter()
            .find(|(key, _)| !on_icon && pressed(*key))
            .map(|(_, step)| step);
        if let Some(step) = step {
            let from = self
                .items
                .iter()
                .zip(places)
                .find(|(item, _)| self.selected.contains(&item.key()))
                .map(|(_, place)| desk.rect(*place).center());
            if let Some(next) = nearest(from, step, places, desk) {
                self.selected = HashSet::from([self.items[next].key()]);
            }
        }
    }

    /// Files from another window are copied, so nothing disappears there.
    pub(super) fn dropped_files(&mut self, ui: &Ui, area: Rect, window: isize) {
        let (dropped, hovering) = ui.input(|input| {
            let paths: Vec<_> = input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect();
            (paths, !input.raw.hovered_files.is_empty())
        });
        if hovering {
            let line = Stroke::new(3.0_f32, colors().accent);
            ui.painter()
                .rect_stroke(area.shrink(4.), 10, line, StrokeKind::Inside);
        }
        if let Some(destination) = native::folder().filter(|_| !dropped.is_empty()) {
            let operation = Operation::Transfer {
                paths: dropped,
                destination,
                cut: false,
            };
            self.start(ui, window, operation, None);
        }
    }
}

/// A drop moves within one drive and copies to another, as file managers do,
/// so nothing leaves the computer with a stick by surprise.
fn same_drive(paths: &[PathBuf], destination: &Path) -> bool {
    let Ok(destination) = std::fs::metadata(destination) else {
        return false;
    };
    paths.iter().all(|path| {
        std::fs::symlink_metadata(path).is_ok_and(|source| source.dev() == destination.dev())
    })
}

/// Whether files can be put into this item.
pub(super) fn accepts(item: &Item) -> bool {
    item.entry.kind == Kind::Folder
}

/// Where a menu starts so that all of it is above the lower edge of `area`.
fn above(menu: Rect, area: Rect) -> Pos2 {
    let top = menu.top().min(area.bottom() - menu.height());
    pos2(menu.left(), top.max(area.top()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_stays_above_the_taskbar() {
        let area = Rect::from_min_max(pos2(0., 0.), pos2(800., 500.));
        let menu = |top| Rect::from_min_size(pos2(40., top), vec2(150., 300.));
        assert_eq!(above(menu(100.), area), pos2(40., 100.));
        assert_eq!(above(menu(260.), area), pos2(40., 200.));
        // One that is taller than the screen starts at its top.
        let tall = Rect::from_min_size(pos2(40., 90.), vec2(150., 600.));
        assert_eq!(above(tall, area), pos2(40., 0.));
    }

    #[test]
    fn a_drop_on_another_drive_copies() {
        let folder = std::env::temp_dir().join(format!("shellwiz-drop-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a");
        std::fs::write(&file, "a").unwrap();
        let files = [file];
        assert!(same_drive(&files, &folder));
        // Always a file system of its own.
        assert!(!same_drive(&files, Path::new("/proc")));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
