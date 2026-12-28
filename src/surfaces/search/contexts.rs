//! The pointer menu in Start keeps its original target even if new search
//! results arrive. Keyboard navigation still has the full Actions page.
use super::super::*;
use super::{Shows, pinned, quick};
use crate::learned::rules::Rules;
use crate::model::folders;

pub(super) struct FileMenu {
    entry: Entry,
    source: Source,
}

#[derive(PartialEq, Debug)]
enum Source {
    Search,
    Recent,
    Pin,
}

impl FileMenu {
    fn new(view: &Shows) -> Option<Self> {
        let (entry, source) = match view {
            Shows::Actions(entry) => (entry, Source::Search),
            Shows::Recent(entry) => (entry, Source::Recent),
            Shows::Pin(entry) => (entry, Source::Pin),
            _ => return None,
        };
        // App IDs, URI shortcuts and commands are handled by Start itself.
        (entry.kind != Kind::App && entry.path.is_absolute()).then(|| Self {
            entry: entry.clone(),
            source,
        })
    }

    fn rows(&self, ui: &Ui, data: &View<'_>, rules: &Rules) -> Vec<super::Extra> {
        let entry = &self.entry;
        match self.source {
            Source::Search => {
                let pinned = data.pins.iter().any(|pin| pin.path == entry.path);
                quick::actions(entry, pinned, rules)
            }
            Source::Recent => quick::recent_actions(entry),
            Source::Pin => pinned::actions(entry, data.pins, &folders::shown(ui.ctx())),
        }
    }
}

impl Surfaces {
    pub(in crate::surfaces) fn file_context(
        &mut self,
        ui: &mut Ui,
        data: &View<'_>,
        rules: &Rules,
        asked: &mut Option<Shows>,
    ) -> Option<Action> {
        let open = ui.input(|input| input.pointer.secondary_clicked()) && asked.is_some();
        if open {
            self.work.file_menu = Some(asked.as_ref().and_then(FileMenu::new)?);
            *asked = None;
        }
        let menu = self.work.file_menu.as_ref()?;
        let mut picked = None;
        let mut native = None;
        let shown = egui::Popup::menu(&ui.response())
            .id(ui.id().with("start-file-actions"))
            .open_memory(open.then(|| true.into()))
            .at_pointer_fixed()
            .show(|ui| {
                contextwiz::menu(ui, |ui| {
                    let mut focus = open && crate::access::menu_by_key(ui.ctx());
                    for row in menu.rows(ui, data, rules) {
                        let response = contextwiz::button(ui, &row.title, "", true);
                        if std::mem::take(&mut focus) {
                            response.request_focus();
                        }
                        let clicked = response.clicked();
                        if !row.detail.is_empty() {
                            response.on_hover_text(row.detail);
                        }
                        if clicked {
                            picked = Some(row.does);
                            ui.close();
                        }
                    }
                    contextwiz::separator(ui);
                    native = contextwiz::native_menu(ui, std::slice::from_ref(&menu.entry.path), 0);
                });
            });
        if shown.is_none() || picked.is_some() || native.is_some() {
            self.work.file_menu = None;
        }
        if let Some(result) = native {
            return match result {
                Ok(()) => Some(Action::Dismiss),
                Err(message) => {
                    self.work.said = Some(message);
                    ui.ctx().request_repaint();
                    None
                }
            };
        }
        picked.and_then(|does| self.perform(ui.ctx(), data, does))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_physical_results_use_native_file_commands() {
        let file = Entry {
            label: "Report".into(),
            path: std::env::temp_dir().join("report.txt"),
            kind: Kind::File,
        };
        let folder = Entry {
            kind: Kind::Folder,
            ..file.clone()
        };
        let app = Entry {
            kind: Kind::App,
            ..file.clone()
        };
        let virtual_folder = Entry {
            path: "trash:///".into(),
            ..folder.clone()
        };
        assert_eq!(
            FileMenu::new(&Shows::Actions(file.clone())).unwrap().source,
            Source::Search
        );
        assert_eq!(
            FileMenu::new(&Shows::Recent(file)).unwrap().source,
            Source::Recent
        );
        assert_eq!(
            FileMenu::new(&Shows::Pin(folder)).unwrap().source,
            Source::Pin
        );
        assert!(FileMenu::new(&Shows::Actions(app)).is_none());
        assert!(FileMenu::new(&Shows::Actions(virtual_folder)).is_none());
        assert!(FileMenu::new(&Shows::Results).is_none());
    }
}
