//! A sheet of plain text, saved on this computer after a pause in typing. The
//! text is the person's own: it is never written to a log.
use super::{layout::Size, native, *};
use eframe::egui::{Context, TextEdit, Ui, UiBuilder};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread::JoinHandle,
    time::{Duration, Instant},
};

const PAUSE: Duration = Duration::from_millis(900);
const LONGEST: usize = 20_000;

pub fn size(size: Size) -> Vec2 {
    of_size(
        size,
        [vec2(188., 140.), vec2(WIDTH, 208.), vec2(320., 320.)],
    )
}

/// Writes files in order, away from the drawing. Dropping it waits for the
/// last one.
pub struct Writer {
    send: Option<Sender<(PathBuf, Vec<u8>)>>,
    failed: Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl Default for Writer {
    fn default() -> Self {
        let (send, asked) = mpsc::channel::<(PathBuf, Vec<u8>)>();
        let (fail, failed) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            for (path, bytes) in asked {
                if let Err(error) = native::replace(&path, &bytes) {
                    crate::log(&format!("Could not save {}: {error}", path.display()));
                    let _ = fail.send(());
                }
            }
        });
        Self {
            send: Some(send),
            failed,
            thread: Some(thread),
        }
    }
}

impl Writer {
    pub fn write(&self, path: PathBuf, bytes: Vec<u8>) {
        if let Some(send) = &self.send {
            let _ = send.send((path, bytes));
        }
    }

    /// Whether something could not be written since the last call.
    pub fn failed(&self) -> bool {
        self.failed.try_iter().count() > 0
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.send.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

enum State {
    Loading(Receiver<Option<String>>),
    /// The file is there and cannot be read. Writing would destroy it.
    Unreadable,
    Ready(String),
}

pub struct Notes {
    path: Option<PathBuf>,
    state: State,
    changed: Option<Instant>,
    failed: bool,
    writer: Writer,
}

/// `None` when there is a file that cannot be read as text.
pub(super) fn read(path: &std::path::Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(String::new()),
        Err(_) => None,
    }
}

impl Notes {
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
            changed: None,
            failed: false,
            writer: Writer::default(),
        }
    }

    fn save(&mut self) {
        if self.changed.take().is_some()
            && let (State::Ready(text), Some(path)) = (&self.state, &self.path)
        {
            self.writer.write(path.clone(), text.clone().into_bytes());
        }
    }

    pub fn show(&mut self, ui: &mut Ui, rect: Rect, editing: bool) {
        if let State::Loading(loaded) = &self.state
            && let Ok(text) = loaded.try_recv()
        {
            self.state = text.map_or(State::Unreadable, State::Ready);
        }
        self.failed |= self.writer.failed();
        card(ui.painter(), rect, false);
        line(ui.painter(), rect, 20., "Notes", "");
        let inner = Rect::from_min_max(rect.min + vec2(11., 34.), rect.max - vec2(11., 11.));
        let problem = match self.state {
            State::Unreadable => Some("The notes could not be read."),
            _ if self.failed => Some("The notes could not be saved."),
            _ => None,
        };
        let mut lost_focus = false;
        let mut child = ui.new_child(UiBuilder::new().max_rect(inner).id_salt("notes"));
        child.set_clip_rect(child.clip_rect().intersect(inner));
        if let Some(problem) = problem {
            child.colored_label(colors().text, problem);
        }
        if let State::Ready(text) = &mut self.state {
            let field = eframe::egui::ScrollArea::vertical()
                .id_salt("notes-scroll")
                .show(&mut child, |ui| {
                    let edit = TextEdit::multiline(text)
                        .frame(eframe::egui::Frame::NONE)
                        .hint_text("Write something")
                        .font(fonts::font(ui.ctx(), 13., fonts::REGULAR))
                        .char_limit(LONGEST)
                        .interactive(!editing)
                        .desired_width(inner.width() - 8.)
                        .desired_rows(((inner.height() / 17.) as usize).max(1));
                    ui.add(edit)
                })
                .inner;
            if field.changed() {
                self.changed = Some(Instant::now());
                self.failed = false;
            }
            lost_focus = field.lost_focus();
        }
        match self.changed {
            Some(at) if lost_focus || at.elapsed() >= PAUSE => self.save(),
            Some(at) => ui
                .ctx()
                .request_repaint_after(PAUSE - at.elapsed().min(PAUSE)),
            None => {}
        }
    }
}

impl Drop for Notes {
    fn drop(&mut self) {
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_is_saved_when_the_program_ends() {
        let folder = std::env::temp_dir().join(format!("shellwiz-notes-{}", std::process::id()));
        let path = folder.join("notes.txt");
        let ctx = Context::default();
        let mut notes = Notes::open(&ctx, Some(path.clone()));
        notes.state = State::Ready("milk\nbread".into());
        notes.changed = Some(Instant::now());
        drop(notes);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "milk\nbread");
        assert_eq!(read(&path).as_deref(), Some("milk\nbread"));
        assert_eq!(read(&folder.join("none")).as_deref(), Some(""));
        // Not text: it must not be replaced.
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert_eq!(read(&path), None);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
