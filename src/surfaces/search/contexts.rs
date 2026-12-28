//! The pointer menu in Start keeps its original target even if new search
//! results arrive. Keyboard navigation still has the full Actions page.
use super::super::*;
use super::{Shows, extra::Do, pinned, quick};
use crate::learned::rules::{Change, Rules};
use crate::model::folders;
use contextwiz::engine::Command;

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
        // A Linux search or recent list can label a launcher as a file, with
        // no record of the trust check that the desktop would require.
        #[cfg(target_os = "linux")]
        if entry.kind == Kind::File && entry.path.extension().is_some_and(|ext| ext == "desktop") {
            return None;
        }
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

/// Match the operation, never a translated or customized menu label. Start's
/// keyboard Actions page and its configurable pointer menu share these rows.
fn command(row: &super::Extra) -> Option<Command> {
    let id = match &row.does {
        Do::Open(_) => "host.open",
        Do::Forget(_) => "host.forget",
        Do::Rule(Change::Keep(_) | Change::Unkeep(_)) => "host.keep",
        Do::Rule(Change::LeaveOut(_)) => "host.exclude",
        Do::Action(Action::Launch(_)) => "host.reveal",
        Do::Action(Action::Pin(_)) => "host.pin",
        Do::Action(Action::Copy(_)) => "host.copy_path",
        #[cfg(windows)]
        Do::Action(Action::OpenAsAdmin(_)) => "host.admin",
        _ => return None,
    };
    let mut command = Command::new(id, &row.title);
    command.advanced = id == "host.admin";
    Some(command)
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
            self.work.file_menu = asked.as_ref().and_then(FileMenu::new);
            self.work.file_menu.as_ref()?;
            *asked = None;
        }
        let menu = self.work.file_menu.as_ref()?;
        let mut picked = None;
        let mut native = None;
        let mut selected = None;
        let shown = egui::Popup::menu(&ui.response())
            .id(ui.id().with("start-file-actions"))
            .open_memory(open.then(|| true.into()))
            .at_pointer_fixed()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                contextwiz::menu(ui, |ui| {
                    let paths = std::slice::from_ref(&menu.entry.path);
                    let (commands, actions): (Vec<_>, Vec<_>) = menu
                        .rows(ui, data, rules)
                        .into_iter()
                        .filter_map(|row| Some((command(&row)?, row.does)))
                        .unzip();
                    selected = contextwiz::selection_menu(ui, paths, &commands);
                    if let Some(Ok(id)) = &selected {
                        picked = commands
                            .iter()
                            .zip(actions)
                            .find(|(cmd, _)| &cmd.id == id)
                            .map(|(_, action)| action);
                    }
                    if selected.is_none() {
                        contextwiz::separator(ui);
                        native = contextwiz::native_menu(ui, paths, 0);
                    }
                });
            });
        if shown.is_none() || selected.is_some() || native.is_some() {
            self.work.file_menu = None;
        }
        // Smart actions can leave a dialog in this viewport. Only dismiss
        // Start after a successful platform command.
        if let Some(Err(message)) = selected {
            self.work.said = Some(message);
            ui.ctx().request_repaint();
            return None;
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
    fn file_actions_keep_their_ids_when_their_labels_change() {
        let file = Entry {
            label: "Report".into(),
            path: std::env::temp_dir().join("report.txt"),
            kind: Kind::File,
        };
        let ids = |rows: Vec<super::super::Extra>| {
            rows.iter()
                .map(|row| command(row).unwrap().id)
                .collect::<Vec<_>>()
        };
        for pinned in [false, true] {
            let rows = quick::actions(&file, pinned, &Rules::default());
            assert_eq!(
                ids(rows),
                [
                    "host.open",
                    "host.reveal",
                    "host.keep",
                    "host.exclude",
                    "host.pin",
                    "host.copy_path"
                ]
            );
        }
        assert_eq!(
            ids(quick::recent_actions(&file)),
            ["host.open", "host.reveal", "host.forget"]
        );
        assert_eq!(
            ids(pinned::actions(&file, &[], &[])),
            ["host.open", "host.pin"]
        );
    }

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
        #[cfg(target_os = "linux")]
        assert!(
            FileMenu::new(&Shows::Actions(Entry {
                kind: Kind::File,
                path: "/tmp/unknown.desktop".into(),
                ..app.clone()
            }))
            .is_none()
        );
        assert!(FileMenu::new(&Shows::Actions(app)).is_none());
        assert!(FileMenu::new(&Shows::Actions(virtual_folder)).is_none());
        assert!(FileMenu::new(&Shows::Results).is_none());
    }
}
