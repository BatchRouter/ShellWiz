//! The menu, the questions and what is done with files.

use super::*;
use contextwiz::engine::Command;

/// Keep the same ShellWiz operations and shortcuts in both menus. Only real,
/// trusted selections may be passed to ContextWiz for extra commands.
pub(super) fn commands(item: &Item, one: bool) -> Vec<(Command, Act)> {
    let path = &item.entry.path;
    let mut rows = Vec::new();
    let mut add = |id: &str, title: &str, shortcut: &str, act| {
        let mut command = Command::new(id, title);
        command.shortcut = shortcut.into();
        rows.push((command, act));
    };
    add("host.open", "Open", "Enter", Act::Open(item.clone()));
    if item.origin == Origin::Desktop {
        add("host.cut", "Cut", "Ctrl+X", Act::Copy(true));
        add("host.copy", "Copy", "Ctrl+C", Act::Copy(false));
    }
    if one && item.entry.kind == Kind::Folder && item.origin != Origin::Trash {
        add(
            "host.paste",
            "Paste into this folder",
            "",
            Act::Paste(path.clone()),
        );
    }
    if item.origin == Origin::Desktop {
        if one {
            add("host.rename", "Rename", "F2", Act::Rename(item.clone()));
        }
        add("host.trash", "Move to Trash", "Delete", Act::Trash);
    }
    if item.origin == Origin::Drive {
        add("host.eject", "Eject", "", Act::Eject(path.clone()));
    }
    if one && item.origin != Origin::Trash {
        add(
            "host.properties",
            "Properties",
            "",
            Act::Properties(path.clone()),
        );
    }
    rows
}

impl Icons {
    pub(super) fn start_rename(&mut self, item: &Item) {
        if item.origin != Origin::Desktop {
            return;
        }
        let path = item.entry.path.clone();
        self.selected = HashSet::from([item.key()]);
        self.rename = Some(Rename {
            key: item.key(),
            text: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path,
            started: false,
        });
    }

    pub(super) fn menu(&mut self, ui: &mut Ui, item: &Item, window: isize, acts: &mut Vec<Act>) {
        let mut keyboard = crate::access::menu_by_key(ui.ctx());
        let paths = self.menu_paths(item);
        let one = self.selected.len() < 2;
        if matches!(item.origin, Origin::Stack(_)) {
            let label = if self.opened(item) { "Close" } else { "Open" };
            let button = contextwiz::button(ui, label, "Enter", true);
            if keyboard {
                button.request_focus();
            }
            if button.clicked() {
                acts.push(Act::Open(item.clone()));
                ui.close();
            }
            return;
        }
        let rows = commands(item, one);
        if paths.is_empty() {
            for (command, act) in rows {
                if matches!(act, Act::Copy(true) | Act::Rename(_) | Act::Properties(_))
                    || (!one && matches!(act, Act::Trash))
                {
                    contextwiz::separator(ui);
                }
                let button = contextwiz::button(ui, &command.label, &command.shortcut, true);
                if std::mem::take(&mut keyboard) {
                    button.request_focus();
                }
                if button.clicked() {
                    acts.push(act);
                    ui.close();
                }
                if one && command.id == "host.open" {
                    self.open_with_menu(ui, item, acts);
                }
            }
            if item.origin == Origin::Trash {
                self.trash_entries(ui, acts);
            }
            return;
        }

        let (commands, actions): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        if let Some(result) = contextwiz::selection_menu(ui, &paths, &commands) {
            match result {
                Ok(id) => {
                    if let Some((_, act)) =
                        commands.iter().zip(actions).find(|(cmd, _)| cmd.id == id)
                    {
                        acts.push(act);
                    }
                }
                Err(message) => self.tell(message),
            }
            return;
        }
        contextwiz::separator(ui);
        if one {
            self.open_with_menu(ui, item, acts);
        }
        if let Some(Err(message)) = contextwiz::native_menu(ui, &paths, window) {
            self.tell(message);
        }
    }

    fn open_with_menu(&mut self, ui: &mut Ui, item: &Item, acts: &mut Vec<Act>) {
        if item.entry.kind == Kind::Folder || item.mime.is_empty() {
            return;
        }
        ui.menu_button("Open with", |ui| {
            ui.set_min_width(190.);
            match self.known_apps.get(&item.mime) {
                Some(apps) if apps.is_empty() => {
                    ui.weak("No app is known for this type.");
                }
                Some(apps) => {
                    for app in apps {
                        if contextwiz::item(ui, &app.label, "", true) {
                            acts.push(Act::OpenWith(app.path.clone(), item.entry.path.clone()));
                        }
                    }
                }
                None => {
                    if !self.apps.busy() {
                        let mime = item.mime.clone();
                        self.apps.start(ui, move || {
                            let apps = native::apps_for(&mime);
                            (mime, apps)
                        });
                    }
                    ui.spinner();
                }
            }
        });
    }

    /// Never hand extensions a virtual icon, a launcher that still has to be
    /// trusted, or a subset of a mixed selection.
    pub(super) fn menu_paths(&self, item: &Item) -> Vec<PathBuf> {
        let ordinary = |item: &Item| {
            item.trusted
                && item.entry.path.is_absolute()
                && item.entry.kind != Kind::App
                && matches!(
                    item.origin,
                    Origin::Drive | Origin::Shortcut | Origin::Desktop
                )
        };
        if !ordinary(item) {
            return Vec::new();
        }
        if self.selected.len() <= 1 {
            return vec![item.entry.path.clone()];
        }
        let mut paths = Vec::new();
        for other in self
            .items
            .iter()
            .filter(|other| self.selected.contains(&other.key()))
        {
            if other.origin != Origin::Desktop || !ordinary(other) {
                return Vec::new();
            }
            paths.push(other.entry.path.clone());
        }
        if paths.len() == self.selected.len() && paths.contains(&item.entry.path) {
            paths
        } else {
            Vec::new()
        }
    }

    /// The entries of the desktop's own menu that need nothing from the
    /// pointer.
    pub(super) fn own_entries(&mut self, ui: &mut Ui) {
        let templates = native::templates();
        if native::folder().is_some() && !templates.is_empty() {
            ui.menu_button("New from template", |ui| {
                ui.set_min_width(190.);
                for template in templates {
                    let name = template.file_name().unwrap_or_default().to_string_lossy();
                    if ui.button(name.as_ref()).clicked() {
                        self.new_from(ui, template.clone());
                        ui.close();
                    }
                }
            });
        }
        if contextwiz::item(ui, "Edit widgets", "", true) {
            crate::widgets::ask_to_edit();
        }
    }

    /// The new file gets its name field as soon as it shows up.
    fn new_from(&mut self, ui: &Ui, template: PathBuf) {
        let Some(folder) = native::folder() else {
            return;
        };
        if self.work.busy() {
            self.tell("Wait until the last change is done.");
            return;
        }
        let work = leaving::keep(move || native::from_template(&template, &folder));
        self.work.start(ui, move || match work() {
            Ok(path) => {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned());
                (Ok(String::new()), name)
            }
            Err(error) => (Err(error), None),
        });
    }

    /// Selected files of the desktop folder. Shortcuts and drives stay.
    pub(super) fn chosen(&self) -> Vec<PathBuf> {
        self.items
            .iter()
            .filter(|item| item.origin == Origin::Desktop && self.selected.contains(&item.key()))
            .map(|item| item.entry.path.clone())
            .collect()
    }

    pub(super) fn ask(&mut self, ui: &Ui, acts: &mut Vec<Act>) {
        let Some(question) = &self.question else {
            return;
        };
        let (title, detail, yes) = match question {
            Question::Trust(entry) => (
                "Allow this file to start programs?",
                format!(
                    "“{}” is a starter that nobody has allowed yet. Only allow it when you know where it came from.",
                    entry.label
                ),
                "Allow and open",
            ),
            Question::EmptyTrash => (
                "Empty the Trash?",
                trash_menu::warning(&self.trash),
                "Empty Trash",
            ),
        };
        // Both lose something or start something unknown, so Cancel has the
        // keyboard.
        let dialog = wiz_ui::Dialog::new(title, &detail).yes(yes).danger();
        let Some(answer) = dialog.show(ui.ctx()) else {
            return;
        };
        let question = self.question.take();
        if !answer {
            return;
        }
        match question {
            Some(Question::Trust(entry)) => match native::trust(&entry.path) {
                Ok(()) => acts.push(Act::Go(Action::Launch(entry))),
                Err(error) => self.tell(error),
            },
            Some(Question::EmptyTrash) => self.run(ui, native::empty_trash),
            None => {}
        }
    }

    pub(super) fn act(&mut self, ui: &Ui, act: Act, window: isize) -> Option<Action> {
        match act {
            Act::Go(action) => return Some(action),
            Act::Open(item) if item.origin == Origin::Trash => self.run(ui, native::open_trash),
            Act::Open(Item {
                origin: Origin::Stack(pile),
                ..
            }) => {
                if !self.open_stacks.remove(&pile) {
                    self.open_stacks.insert(pile);
                }
                self.stale = true;
                ui.ctx().request_repaint();
            }
            Act::Open(item) if !native::trusted(&item) => {
                self.question = Some(Question::Trust(item.entry));
            }
            Act::Open(item) => return Some(Action::Launch(item.entry)),
            Act::OpenWith(app, file) => self.run(ui, move || native::open_with(&app, &file)),
            Act::Rename(item) => self.start_rename(&item),
            Act::Trash => {
                let paths = self.chosen();
                if !paths.is_empty() {
                    self.start(ui, window, Operation::Recycle { paths }, None);
                }
            }
            Act::Copy(cut) => {
                let paths = self.chosen();
                if !paths.is_empty() {
                    self.start(ui, window, Operation::Clipboard { paths, cut }, None);
                }
            }
            Act::Paste(destination) => {
                self.start(ui, window, Operation::Paste { destination }, None);
            }
            Act::NewFolder => {
                if let Some(parent) = native::folder() {
                    let name = native::free_folder_name(&parent);
                    let next = Some(name.clone());
                    self.start(ui, window, Operation::NewFolder { parent, name }, next);
                }
            }
            Act::NewFile => {
                if let Some(folder) = native::folder() {
                    match native::new_document(&folder) {
                        Ok(path) => {
                            self.name_next = path
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned());
                        }
                        Err(error) => self.tell(error),
                    }
                }
            }
            Act::Properties(path) => self.properties = Some(Properties::open(path)),
            Act::Eject(drive) => self.run(ui, move || native::eject(&drive)),
            Act::Ask(question) => self.question = Some(question),
            // Saved where it is picked, which needs the model.
            Act::Choose(_) => {}
            Act::Restore(thrown) => self.restore(ui, thrown),
            // Done where the displays are known.
            Act::Arrange => {
                self.tidy = true;
                ui.ctx().request_repaint();
            }
            Act::Terminal => {
                if let Some(folder) = native::folder() {
                    self.run(ui, move || native::open_terminal(&folder));
                }
            }
        }
        None
    }

    pub(super) fn opened(&self, item: &Item) -> bool {
        matches!(item.origin, Origin::Stack(pile) if self.open_stacks.contains(&pile))
    }

    fn run(&mut self, ui: &Ui, work: impl FnOnce() -> Result<(), String> + Send + 'static) {
        if self.work.busy() {
            self.tell("Wait until the last change is done.");
            return;
        }
        let work = leaving::keep(work);
        self.work
            .start(ui, move || (work().map(|()| String::new()), None));
    }

    pub(super) fn start(
        &mut self,
        ui: &Ui,
        window: isize,
        operation: Operation,
        name: Option<String>,
    ) {
        if self.work.busy() {
            self.tell("Wait until the last change is done.");
            return;
        }
        let progress = self.copying.follow();
        let work = leaving::keep(move || file_ops::perform_with(window, operation, &progress));
        self.work.start(ui, move || (work(), name));
    }
}
