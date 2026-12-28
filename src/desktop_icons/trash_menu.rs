//! What the Trash icon offers, and what is said about it.

use super::*;

/// Says how much emptying deletes.
pub(super) fn warning(trash: &Summary) -> String {
    let things = match trash.count {
        1 => "1 thing".to_owned(),
        count => format!("{count} things"),
    };
    let size = wiz_base::size::size(trash.bytes);
    format!("{things} ({size}) will be deleted for good.")
}

fn restored(wanted: &Path, place: &Path) -> String {
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    if wanted == place {
        format!("“{name}” is back in its old place.")
    } else {
        format!("Something with that name is there, so it is back as “{name}”.")
    }
}

impl Icons {
    pub(super) fn trash_entries(&self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let mut pick = |ui: &mut Ui, label: &str, act: Act| {
            let button = contextwiz::button(ui, label, "", true);
            if button.clicked() {
                acts.push(act);
                ui.close();
            }
            button
        };
        if self.trash.count > 0 {
            pick(ui, "Empty Trash", Act::Ask(Question::EmptyTrash));
        }
        let Some(last) = self.trash.recent.first() else {
            return;
        };
        contextwiz::separator(ui);
        let from = |thrown: &Thrown| format!("Was in {}", thrown.from.display());
        pick(ui, "Restore last deleted", Act::Restore(last.clone())).on_hover_text(from(last));
        ui.menu_button("Restore", |ui| {
            ui.set_min_width(190.);
            for thrown in &self.trash.recent {
                pick(ui, &thrown.name(), Act::Restore(thrown.clone())).on_hover_text(from(thrown));
            }
        });
    }

    pub(super) fn restore(&mut self, ui: &Ui, thrown: Thrown) {
        if self.work.busy() {
            self.tell("Wait until the last change is done.");
            return;
        }
        let work = leaving::keep(move || {
            native::restore(&thrown).map(|place| restored(&thrown.from, &place))
        });
        self.work.start(ui, move || (work(), None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_and_the_answer_say_what_happens() {
        let trash = Summary {
            count: 3,
            bytes: 1_500_000,
            recent: Vec::new(),
        };
        assert_eq!(
            warning(&trash),
            "3 things (1.5 MB) will be deleted for good."
        );
        assert!(restored(Path::new("/a/b"), Path::new("/a/b")).contains("old place"));
        assert!(restored(Path::new("/a/b"), Path::new("/a/b (2)")).contains("“b (2)”"));
    }
}
