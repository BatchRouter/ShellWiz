//! Drawing one icon, its name field and the message at the bottom.

use super::*;
use crate::motion;

impl Icons {
    pub(super) fn icon(
        &mut self,
        ui: &mut Ui,
        index: usize,
        cell: Rect,
        sunset: bool,
        window: isize,
        acts: &mut Vec<Act>,
    ) {
        let item = self.items[index].clone();
        let key = item.key();
        let hit = cell.shrink(4.);
        let id = ui.id().with(("icon", &key));
        let response = ui.interact(hit, id, Sense::click_and_drag());
        let selected = self.selected.contains(&key);
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                selected,
                &item.entry.label,
            )
        });
        if response.gained_focus() {
            self.selected = HashSet::from([key.clone()]);
        }
        // One Enter opens, where the mouse takes two clicks.
        if response.has_focus()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
        {
            acts.push(Act::Open(item.clone()));
        }
        let several = ui.input(|input| input.modifiers.command);
        if response.clicked() || response.secondary_clicked() || response.drag_started() {
            self.finish_rename(ui);
            if response.clicked() && several {
                if !self.selected.remove(&key) {
                    self.selected.insert(key.clone());
                }
            } else if response.clicked() || !selected {
                self.selected = HashSet::from([key.clone()]);
            }
        }
        if response.drag_started() {
            self.drag = ui.input(|input| input.pointer.press_origin());
            self.out = DragOut::start(ui.ctx(), self.chosen(), window);
        }
        // A stack opens and closes with one click.
        if response.clicked() && !several && matches!(item.origin, Origin::Stack(_)) {
            acts.push(Act::Open(item.clone()));
        } else if response.clicked() && !several {
            let last = self.clicked.replace((key.clone(), Instant::now()));
            if last.is_some_and(|(last, at)| last == key && at.elapsed() < DOUBLE_CLICK) {
                self.clicked = None;
                acts.push(Act::Open(item.clone()));
            }
        }
        let selected = self.selected.contains(&key);
        let dragged = selected && self.drag.is_some();
        let target = !selected && self.drag.is_some() && accepts(&item) && {
            let pointer = ui.input(|input| input.pointer.latest_pos());
            pointer.is_some_and(|pointer| hit.contains(pointer))
        };
        let painter = ui.painter().clone();
        let at = motion::spring(ui.ctx(), travel(&key), hit.min.to_vec2());
        let at = Rect::from_min_size(at.to_pos2(), hit.size());
        let hover = ui
            .ctx()
            .animate_bool(id.with("hover"), response.hovered() || response.has_focus());
        let accent = colors().accent;
        if target {
            let line = Stroke::new(2.0_f32, accent);
            painter.rect(
                hit,
                9,
                accent.gamma_multiply(0.25),
                line,
                StrokeKind::Inside,
            );
        } else if (selected || self.opened(&item)) && !dragged {
            let line = Stroke::new(1.0_f32, accent.gamma_multiply(0.7));
            painter.rect(
                hit,
                9,
                accent.gamma_multiply(0.24),
                line,
                StrokeKind::Inside,
            );
        } else if hover > 0. && !dragged {
            painter.rect_filled(hit, 9, Color32::from_white_alpha((26. * hover) as u8));
        }
        let renaming = self.rename.as_ref().is_some_and(|name| name.key == key);
        let opacity = if dragged { 0.35 } else { 1. };
        let cut = self.draw(&painter, &item, at, sunset, opacity, !renaming);
        if renaming {
            self.name_field(ui, hit);
        } else if cut {
            response.clone().on_hover_text(&item.entry.label);
        }
        egui::Popup::context_menu(&response)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                contextwiz::menu(ui, |ui| self.menu(ui, &item, window, acts));
            });
    }

    /// Returns whether the name did not fit.
    pub(super) fn draw(
        &self,
        painter: &Painter,
        item: &Item,
        rect: Rect,
        sunset: bool,
        opacity: f32,
        label: bool,
    ) -> bool {
        let mut painter = painter.clone();
        painter.multiply_opacity(opacity);
        let edge = view::measures(self.look.icon_size).1;
        let at = Rect::from_center_size(
            pos2(rect.center().x, rect.top() + 7. + edge * 0.5),
            Vec2::splat(edge),
        );
        if matches!(item.origin, Origin::Stack(_)) {
            // Two sheets that stick out behind say there is more than one.
            for behind in [8., 4.] {
                let sheet = at.translate(vec2(behind, -behind * 0.6)).shrink(3.);
                painter.rect(
                    sheet,
                    5,
                    colors().panel,
                    Stroke::new(1.0_f32, colors().line),
                    StrokeKind::Inside,
                );
            }
        }
        let art = self.art.get(&item.key()).map(|(_, art)| art);
        let drawn = match (art, item.origin) {
            (Some(art), _) if item.thumbnail => {
                art.paint(&painter, at);
                true
            }
            (None, Origin::Trash) => {
                let id = if self.trash.count > 0 {
                    "recycle-bin-full"
                } else {
                    "recycle-bin-empty"
                };
                sunset::paint(&painter, at, id)
            }
            (None, Origin::Drive) => sunset::paint(&painter, at, "usb"),
            _ => sunset::paint_item(
                &painter,
                at,
                sunset,
                item.entry.kind,
                || sunset::entry_id(&item.entry),
                art,
            ),
        };
        if !drawn {
            let ink = colors().accent;
            wiz_ui::icons::paint(&painter, at.shrink(4.), Icon::File, ink, ink);
        }
        if !item.trusted {
            let mark = Rect::from_center_size(at.right_bottom() - vec2(6., 6.), Vec2::splat(18.));
            painter.circle_filled(mark.center(), 10., colors().panel);
            let ink = colors().warning;
            wiz_ui::icons::paint(&painter, mark.shrink(2.), Icon::Warning, ink, ink);
        }
        let top = pos2(rect.center().x, at.bottom() + 5.);
        let font = font(painter.ctx(), 12.5, LABEL);
        let mut name = item.entry.label.clone();
        if item.origin == Origin::Trash && self.trash.count > 0 {
            name = format!("{name}\n{}", wiz_base::size::size(self.trash.bytes));
        }
        label && text(&painter, top, &name, rect.width() - 6., font)
    }

    fn name_field(&mut self, ui: &mut Ui, rect: Rect) {
        let Some(rename) = &mut self.rename else {
            return;
        };
        let edge = view::measures(self.look.icon_size).1;
        let field = Rect::from_min_max(
            pos2(rect.left() - 20., rect.top() + edge + 10.),
            pos2(rect.right() + 20., rect.top() + edge + 38.),
        );
        let response = ui.put(
            field,
            egui::TextEdit::singleline(&mut rename.text).horizontal_align(Align::Center),
        );
        if !rename.started {
            rename.started = true;
            response.request_focus();
            // The ending stays unless the person selects it as well.
            let whole = rename.text.chars().count();
            let stem = Path::new(&rename.text)
                .file_stem()
                .filter(|_| !rename.path.is_dir())
                .map_or(whole, |stem| stem.to_string_lossy().chars().count());
            let mut state = egui::TextEdit::load_state(ui.ctx(), response.id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(stem),
                )));
            state.store(ui.ctx(), response.id);
        } else if response.lost_focus() {
            if ui.input(|input| input.key_pressed(Key::Escape)) {
                self.rename = None;
            } else {
                self.finish_rename(ui);
            }
        }
    }

    pub(super) fn finish_rename(&mut self, ui: &Ui) {
        let Some(rename) = self.rename.take() else {
            return;
        };
        let name = rename.text.trim().to_owned();
        if name.is_empty() || rename.path.file_name() == Some(name.as_ref()) {
            return;
        }
        if keep_place(&mut self.cells, &rename.key, &rename.path, &name) {
            self.save();
        }
        let path = rename.path;
        self.start(ui, 0, Operation::Rename { path, name }, None);
    }

    /// Messages at the bottom, from here and from starting apps.
    pub(super) fn toast(&mut self, ui: &Ui, area: Rect, model: &Model) {
        let now = Instant::now();
        self.status.take_if(|(_, until)| *until < now);
        let Some(message) = self
            .status
            .as_ref()
            .or(model.status.as_ref())
            .map(|(message, _)| message)
        else {
            return;
        };
        let layer = egui::LayerId::new(egui::Order::Foreground, ui.id().with("toast"));
        let painter = ui.ctx().layer_painter(layer);
        let galley = painter.layout(
            message.clone(),
            font(ui.ctx(), 13.5, LABEL),
            colors().text,
            (area.width() - 80.).min(560.),
        );
        let size = galley.size() + vec2(32., 20.);
        let at = pos2(area.center().x - size.x * 0.5, area.bottom() - size.y - 24.);
        let rect = Rect::from_min_size(at, size);
        let line = Stroke::new(1.0_f32, colors().line);
        painter.rect(rect, 10, colors().panel, line, StrokeKind::Inside);
        painter.galley(rect.min + vec2(16., 10.), galley, colors().text);
    }
}

/// Gives the new name the place of the old one. Not when the name is taken: the
/// rename is refused then, and the other file keeps its own place. Returns
/// whether anything changed.
fn keep_place(cells: &mut HashMap<String, Saved>, key: &str, path: &Path, name: &str) -> bool {
    let cell = cells.get(key).cloned();
    match cell.filter(|_| path.with_file_name(name).symlink_metadata().is_err()) {
        Some(cell) => {
            cells.insert(name.to_owned(), cell);
            true
        }
        None => false,
    }
}

/// Text that stays readable on any picture. Returns whether two lines were not
/// enough.
fn text(painter: &Painter, top: Pos2, text: &str, width: f32, font: FontId) -> bool {
    let mut job = LayoutJob::simple(text.to_owned(), font, Color32::PLACEHOLDER, width);
    job.halign = Align::Center;
    job.wrap.max_rows = 2;
    job.wrap.break_anywhere = false;
    let galley = painter.layout_job(job);
    let dark = Color32::from_black_alpha(110);
    for offset in [vec2(0., 1.), vec2(1., 1.), vec2(-1., 1.), vec2(0., 2.)] {
        painter.galley_with_override_text_color(top + offset, galley.clone(), dark);
    }
    let cut = galley.elided;
    painter.galley_with_override_text_color(top, galley, Color32::WHITE);
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_keeps_its_place() {
        let folder = std::env::temp_dir().join(format!("shellwiz-rename-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("b"), "b").unwrap();
        let saved = |cell| Saved {
            display: String::new(),
            cell,
        };
        let mut cells = HashMap::from([
            ("a".to_owned(), saved((0, 0))),
            ("b".to_owned(), saved((1, 1))),
        ]);
        assert!(!keep_place(&mut cells, "a", &folder.join("a"), "b"));
        assert_eq!(cells["b"], saved((1, 1)));
        assert!(keep_place(&mut cells, "a", &folder.join("a"), "c"));
        assert_eq!(cells["c"], saved((0, 0)));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
