//! A short list of things to do, saved beside the notes. The text is the
//! person's own: it is never written to a log.
use super::{
    layout::Size,
    notes::{self, Writer},
    *,
};
use eframe::egui::{self, Context, Key, Sense, Ui, UiBuilder, scroll_area::ScrollBarVisibility};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
};
use wiz_ui::{Button, Icon};

const MOST: usize = 200;
const LONGEST: usize = 200;
const ROW: f32 = 24.;
/// The height of the field for a new task.
const FIELD: f32 = 32.;

pub fn size(size: Size) -> Vec2 {
    of_size(
        size,
        [vec2(188., 188.), vec2(WIDTH, 232.), vec2(320., 340.)],
    )
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
struct Task {
    text: String,
    #[serde(default)]
    done: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Edit {
    Tick(usize),
    Remove(usize),
    RemoveFinished,
}

/// False for an empty line and for a full list.
fn add(list: &mut Vec<Task>, typed: &str) -> bool {
    let text: String = typed.trim().chars().take(LONGEST).collect();
    if text.is_empty() || list.len() >= MOST {
        return false;
    }
    list.push(Task { text, done: false });
    true
}

fn apply(list: &mut Vec<Task>, edit: Edit) {
    match edit {
        Edit::Tick(at) => {
            if let Some(task) = list.get_mut(at) {
                task.done = !task.done;
            }
        }
        Edit::Remove(at) if at < list.len() => {
            list.remove(at);
        }
        Edit::Remove(_) => {}
        Edit::RemoveFinished => list.retain(|task| !task.done),
    }
}

/// `None` when there is a file that cannot be read as a list.
fn read(path: &std::path::Path) -> Option<Vec<Task>> {
    let text = notes::read(path)?;
    if text.is_empty() {
        return Some(Vec::new());
    }
    let mut list: Vec<Task> = serde_json::from_str(&text).ok()?;
    // A file from somewhere else is not cut off and then saved.
    (list.len() <= MOST).then(|| {
        for task in &mut list {
            task.text = task.text.chars().take(LONGEST).collect();
        }
        list
    })
}

enum State {
    Loading(Receiver<Option<Vec<Task>>>),
    /// The file is there and cannot be read. Writing would destroy it.
    Unreadable,
    Ready(Vec<Task>),
}

pub struct Todo {
    path: Option<PathBuf>,
    state: State,
    typed: String,
    failed: bool,
    writer: Writer,
}

impl Todo {
    pub fn open(ctx: &Context, path: Option<PathBuf>) -> Self {
        let (send, loaded) = mpsc::channel();
        let file = path.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(file.and_then(|file| read(&file)));
            ctx.request_repaint();
        });
        Self {
            path,
            state: State::Loading(loaded),
            typed: String::new(),
            failed: false,
            writer: Writer::default(),
        }
    }

    fn save(&mut self) {
        if let (State::Ready(list), Some(path)) = (&self.state, &self.path)
            && let Ok(bytes) = serde_json::to_vec_pretty(list)
        {
            self.writer.write(path.clone(), bytes);
            self.failed = false;
        }
    }

    pub fn show(&mut self, ui: &mut Ui, rect: Rect, editing: bool) {
        if let State::Loading(loaded) = &self.state
            && let Ok(list) = loaded.try_recv()
        {
            self.state = list.map_or(State::Unreadable, State::Ready);
        }
        self.failed |= self.writer.failed();
        card(ui.painter(), rect, false);
        let problem = match self.state {
            State::Unreadable => Some("The tasks could not be read."),
            _ if self.failed => Some("The tasks could not be saved."),
            _ => None,
        };
        let inner = Rect::from_min_max(rect.min + vec2(11., 34.), rect.max - vec2(11., 11.));
        let left = match &self.state {
            State::Ready(list) => list.iter().filter(|task| !task.done).count(),
            _ => 0,
        };
        let count = if left > 0 {
            format!("{left} left")
        } else {
            String::new()
        };
        line(ui.painter(), rect, 20., "Tasks", &count);
        if let Some(problem) = problem {
            let area = Rect::from_min_max(inner.min, pos2(inner.right(), inner.top() + 20.));
            words(ui.painter(), area, problem, 12., colors().text);
        }
        let State::Ready(list) = &mut self.state else {
            return;
        };
        let top = inner.top() + if problem.is_some() { 22. } else { 0. };
        let finished = list.iter().any(|task| task.done);
        let bottom = inner.bottom() - FIELD - 2. - if finished { 30. } else { 0. };
        let rows = Rect::from_min_max(pos2(inner.left(), top), pos2(inner.right(), bottom));
        let mut edit = None;
        let mut child = ui.new_child(UiBuilder::new().max_rect(rows).id_salt("tasks"));
        child.set_clip_rect(child.clip_rect().intersect(rows));
        egui::ScrollArea::vertical()
            .id_salt("tasks-scroll")
            .auto_shrink(false)
            .stick_to_bottom(true)
            .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                for (index, task) in list.iter().enumerate() {
                    edit = row(ui, index, task, editing).or(edit);
                }
            });
        let at = |top: f32| Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), 28.));
        if finished {
            let place = at(bottom + 2.);
            let button = Button::quiet(Icon::Trash, "Remove finished");
            let mut child = ui.new_child(UiBuilder::new().max_rect(place).id_salt("finished"));
            if editing {
                child.disable();
            }
            if child.put(place, button).clicked() {
                edit = Some(Edit::RemoveFinished);
            }
        }
        let place = Rect::from_min_max(pos2(inner.left(), inner.bottom() - FIELD), inner.max);
        let hint = if list.len() >= MOST {
            "The list is full"
        } else {
            "Add a task"
        };
        let mut child = ui.new_child(UiBuilder::new().max_rect(place).id_salt("new-task"));
        let input = wiz_ui::text_edit(&child, &mut self.typed)
            .hint_text(hint)
            .char_limit(LONGEST)
            .interactive(!editing)
            .desired_width(place.width());
        let field = child.add(input);
        let mut changed = false;
        if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            if add(list, &self.typed) {
                self.typed.clear();
                changed = true;
            }
            field.request_focus();
        }
        if let Some(edit) = edit {
            apply(list, edit);
            changed = true;
        }
        if changed {
            self.save();
            ui.ctx().request_repaint();
        }
    }
}

/// A box to tick, the text and a cross.
fn row(ui: &mut Ui, index: usize, task: &Task, editing: bool) -> Option<Edit> {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
    let sense = if editing {
        Sense::hover()
    } else {
        Sense::click()
    };
    let text = Rect::from_min_max(rect.min, pos2(rect.right() - 24., rect.bottom()));
    let tick = ui.interact(text, ui.id().with(("tick", index)), sense);
    tick.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, !editing, task.done, &task.text)
    });
    let painter = ui.painter();
    if tick.hovered() && !editing {
        painter.rect_filled(rect, 6, colors().hover);
    }
    let square = Rect::from_center_size(pos2(rect.left() + 12., rect.center().y), Vec2::splat(15.));
    if task.done {
        painter.rect_filled(square, 4, colors().accent);
        let sign = square.shrink(1.5);
        wiz_ui::icons::paint(painter, sign, Icon::Check, colors().ink, colors().ink);
    } else {
        let line = Stroke::new(1.5_f32, colors().muted);
        painter.rect_stroke(square, 4, line, StrokeKind::Inside);
    }
    let color = if task.done {
        colors().muted
    } else {
        colors().text
    };
    let at = pos2(rect.left() + 27., rect.center().y);
    let font = fonts::font(ui.ctx(), 13., fonts::REGULAR);
    short(
        painter,
        at,
        Align2::LEFT_CENTER,
        text.right() - at.x,
        &task.text,
        font,
        color,
    );
    let cross = Rect::from_center_size(pos2(rect.right() - 12., rect.center().y), Vec2::splat(22.));
    let id = ui.id().with(("cross", index));
    let gone = ui.interact(cross, id, sense);
    let label = format!("Remove {}", task.text);
    gone.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, !editing, &label));
    let ink = if gone.hovered() {
        colors().text
    } else {
        colors().muted
    };
    wiz_ui::icons::paint(ui.painter(), cross.shrink(5.), Icon::Close, ink, ink);
    if tick.clicked() {
        Some(Edit::Tick(index))
    } else {
        gone.clicked().then_some(Edit::Remove(index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_added_ticked_and_removed() {
        let mut list = Vec::new();
        assert!(!add(&mut list, "   "));
        assert!(add(&mut list, " milk "));
        assert!(add(&mut list, &"å".repeat(LONGEST + 1)));
        assert!(add(&mut list, "bread"));
        assert_eq!(list[0].text, "milk");
        assert_eq!(list[1].text.chars().count(), LONGEST);
        apply(&mut list, Edit::Tick(0));
        apply(&mut list, Edit::Tick(2));
        apply(&mut list, Edit::Tick(2));
        apply(&mut list, Edit::Tick(9));
        apply(&mut list, Edit::Remove(1));
        apply(&mut list, Edit::Remove(9));
        apply(&mut list, Edit::RemoveFinished);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].text, "bread");
        while add(&mut list, "more") {}
        assert_eq!(list.len(), MOST);
    }

    #[test]
    fn the_list_is_saved_and_a_broken_file_is_left_alone() {
        let folder = std::env::temp_dir().join(format!("shellwiz-tasks-{}", std::process::id()));
        let path = folder.join("tasks.json");
        let ctx = Context::default();
        let mut todo = Todo::open(&ctx, Some(path.clone()));
        let mut list = Vec::new();
        add(&mut list, "milk");
        todo.state = State::Ready(list.clone());
        todo.save();
        drop(todo);
        assert_eq!(read(&path), Some(list));
        assert_eq!(read(&folder.join("none")), Some(Vec::new()));
        std::fs::write(&path, "[{").unwrap();
        assert_eq!(read(&path), None);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
