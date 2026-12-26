//! Erasing a drive or one part, with a question that says what is lost.
use super::protect::{self, Identity};
use super::types::{Block, Content, Disks, Portable, What};
use super::words;
use crate::center;
use eframe::egui::{self, Id, RichText, ScrollArea, Ui};
use wiz_ui::{Button, Icon, fonts};

/// The open question.
pub struct Erase {
    pub drive: String,
    /// One part, or the whole drive.
    pub part: Option<String>,
    /// What the person saw when the question was opened.
    pub seen: Identity,
    name: String,
    typed: String,
    fs: Portable,
}

pub enum Answer {
    Stay,
    Close,
    Erase(What),
}

/// The blocks that go: the whole drive, or one part and what is inside it.
fn lost<'a>(disks: &'a Disks, drive: &str, part: Option<&str>) -> Vec<&'a Block> {
    let all = disks.parts(drive);
    let mut from = None;
    all.into_iter()
        .filter(|(block, depth)| {
            let Some(part) = part else { return true };
            if block.name == part {
                from = Some(*depth);
                return true;
            }
            let inside = from.is_some_and(|from| *depth > from);
            if !inside {
                from = None;
            }
            inside
        })
        .map(|(block, _)| block)
        .filter(|block| block.content != Content::Table)
        .collect()
}

fn lost_line(block: &Block) -> String {
    let used = match block.used {
        Some((used, _)) => format!("{} used", words::size(used)),
        None if block.content == Content::Empty => "empty".into(),
        None => "how much is used cannot be seen".into(),
    };
    let size = words::size(block.size);
    format!("{} · {size} · {used}", words::part_name(block))
}

/// The red button works only with the drive's name typed as it is shown.
fn confirmed(typed: &str, name: &str) -> bool {
    !name.is_empty() && typed.trim() == name.trim()
}

impl Erase {
    pub fn new(drive: String, part: Option<String>, seen: Identity, name: String) -> Self {
        Self {
            drive,
            part,
            seen,
            name,
            typed: String::new(),
            fs: Portable::Everywhere,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, disks: &Disks) -> Answer {
        let mut answer = Answer::Stay;
        let frame = egui::Frame::popup(ui.style()).inner_margin(20);
        let modal = egui::Modal::new(Id::new("erase")).frame(frame);
        let dialog = modal.show(ui.ctx(), |ui| {
            ui.set_width(440.);
            let title = match self.part {
                Some(_) => "Erase this part?",
                None => "Erase the whole drive?",
            };
            ui.label(fonts::heading(ui.ctx(), title).size(18.));
            ui.add_space(6.);
            let changed = protect::check(&self.seen, disks, &self.drive).err();
            match changed {
                Some(error) => center::warning(ui, error),
                None => self.question(ui, disks),
            }
            ui.add_space(12.);
            ui.horizontal(|ui| {
                if changed.is_none() && self.red_button(ui) {
                    let what = What::Format(self.part.clone(), self.fs);
                    answer = Answer::Erase(what);
                }
                if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                    answer = Answer::Close;
                }
            });
        });
        if matches!(answer, Answer::Stay) && dialog.should_close() {
            answer = Answer::Close;
        }
        answer
    }

    fn question(&mut self, ui: &mut Ui, disks: &Disks) {
        let size = disks.drive(&self.drive).map_or(0, |drive| drive.size);
        ui.label(format!("{} · {}", self.name, words::size(size)));
        center::muted(
            ui,
            "Everything listed here is deleted and cannot be brought back.",
        );
        ScrollArea::vertical().max_height(150.).show(ui, |ui| {
            let blocks = lost(disks, &self.drive, self.part.as_deref());
            if blocks.is_empty() {
                ui.label("Nothing is on it.");
            }
            for block in blocks {
                ui.label(lost_line(block));
            }
        });
        ui.add_space(8.);
        ui.label("Make it ready");
        for fs in [Portable::Everywhere, Portable::Linux] {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.fs, fs, fs.label());
                let muted = wiz_ui::palette(ui.ctx()).muted;
                ui.label(RichText::new(fs.fs()).small().color(muted));
            });
        }
        ui.add_space(8.);
        ui.label(format!(
            "Type the name of the drive to go on: {}",
            self.name
        ));
        wiz_ui::text_edit(ui, &mut self.typed)
            .id(Id::new("erase name"))
            .desired_width(f32::INFINITY)
            .show(ui);
    }

    fn red_button(&self, ui: &mut Ui) -> bool {
        let label = match self.part {
            Some(_) => "Erase this part",
            None => "Erase everything",
        };
        let text = RichText::new(label).color(wiz_ui::palette(ui.ctx()).ink);
        let button = egui::Button::new(text)
            .fill(wiz_ui::palette(ui.ctx()).danger)
            .min_size(egui::vec2(0., wiz_ui::CONTROL_HEIGHT));
        ui.add_enabled(confirmed(&self.typed, &self.name), button)
            .clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_has_to_be_typed_as_it_is() {
        assert!(confirmed(" Example Stick ", "Example Stick"));
        assert!(!confirmed("example stick", "Example Stick"));
        assert!(!confirmed("Example", "Example Stick"));
        assert!(!confirmed("", ""));
    }

    #[test]
    fn what_is_lost_is_the_part_and_what_is_inside_it() {
        let block = |name: &str, on: &str, part: Option<u32>, content| Block {
            name: name.into(),
            drive: part.map(|_| "d".into()),
            layered: part.is_none(),
            on: vec![on.into()],
            part,
            content,
            ..Block::default()
        };
        let disks = Disks {
            blocks: vec![
                block("p1", "d", Some(1), Content::Open),
                block("dm-0", "p1", None, Content::Files),
                block("p2", "d", Some(2), Content::Files),
            ],
            ..Disks::default()
        };
        let names = |part| {
            lost(&disks, "d", part)
                .iter()
                .map(|block| &*block.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(None), ["p1", "dm-0", "p2"]);
        assert_eq!(names(Some("p1")), ["p1", "dm-0"]);
        assert_eq!(names(Some("p2")), ["p2"]);
        let empty = lost_line(&disks.blocks[2]);
        assert!(empty.contains("cannot be seen"), "{empty}");
    }
}
