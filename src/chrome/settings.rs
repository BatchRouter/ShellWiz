use crate::model::{lock_profile, store_profile};
use eframe::egui::{self, Align, Key, Layout, Sense, Ui, vec2};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};
use wiz_ui::{Button, Icon, settings::settings_card};

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub(crate) borders: bool,
    pub(crate) captions: bool,
    excluded_apps: BTreeSet<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            borders: true,
            captions: true,
            excluded_apps: BTreeSet::new(),
        }
    }
}

impl Settings {
    pub(crate) fn load() -> Self {
        profile_path()
            .and_then(|path| Self::read(&path))
            .unwrap_or_else(|_| Self {
                borders: false,
                captions: false,
                ..Self::default()
            })
    }

    pub(crate) fn reload(&mut self) {
        if let Ok(saved) = profile_path().and_then(|path| Self::read(&path)) {
            *self = saved;
        }
    }

    pub(crate) fn excluded(&self, exe: &str) -> bool {
        self.excluded_apps.contains(&exe.to_lowercase())
    }

    fn read(path: &Path) -> io::Result<Self> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut settings: Self = serde_json::from_slice(&bytes)?;
        settings.excluded_apps = settings
            .excluded_apps
            .iter()
            .filter_map(|name| basename(name))
            .collect();
        Ok(settings)
    }

    fn update(path: &Path, edit: Edit) -> io::Result<Self> {
        let _lock = lock_profile(path)?;
        let mut settings = if matches!(edit, Edit::Reset) {
            Self::default()
        } else {
            Self::read(path)?
        };
        settings.apply(edit);
        store_profile(path, &serde_json::to_vec_pretty(&settings)?)?;
        Ok(settings)
    }

    fn apply(&mut self, edit: Edit) {
        match edit {
            Edit::Borders(value) => self.borders = value,
            Edit::Captions(value) => self.captions = value,
            Edit::Exclude(name) => {
                self.excluded_apps.insert(name);
            }
            Edit::Include(name) => {
                self.excluded_apps.remove(&name);
            }
            Edit::Reset => *self = Self::default(),
        }
    }
}

fn profile_path() -> io::Result<PathBuf> {
    let app_data = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other("The Windows local app data folder is unavailable."))?;
    Ok(app_data.join("ShellWiz").join("window-chrome.json"))
}

fn basename(input: &str) -> Option<String> {
    let name = input.trim();
    let (stem, extension) = name.rsplit_once('.')?;
    if stem.trim().is_empty()
        || !extension.eq_ignore_ascii_case("exe")
        || name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return None;
    }
    Some(name.to_lowercase())
}

enum Edit {
    Borders(bool),
    Captions(bool),
    Exclude(String),
    Include(String),
    Reset,
}

#[derive(Clone, Default)]
struct ControlsState {
    input: String,
    error: Option<String>,
}

pub(crate) fn controls(ui: &mut Ui, settings: &mut Settings) {
    edit_controls(ui, settings, true);
}

pub(crate) fn local_controls(ui: &mut Ui, settings: &mut Settings) {
    edit_controls(ui, settings, false);
}

fn edit_controls(ui: &mut Ui, settings: &mut Settings, persist: bool) {
    let id = ui.make_persistent_id("window_style_controls");
    let mut state = ui.data_mut(|data| data.get_temp::<ControlsState>(id).unwrap_or_default());
    if let Some(error) = &state.error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }

    let mut action = settings_card(
        ui,
        "Window styling",
        Some(
            "Style standard Windows frames while ShellWiz runs. Apps like Discord keep their own title bars.",
        ),
        |ui| {
            let mut borders = settings.borders;
            let mut captions = settings.captions;
            let borders = switch_row(ui, &mut borders, "Show Wiz window outlines")
                .changed()
                .then_some(Edit::Borders(borders));
            let captions = switch_row(ui, &mut captions, "Use Wiz title bars")
                .changed()
                .then_some(Edit::Captions(captions));
            let reset = ui
                .add(Button::quiet(Icon::Refresh, "Reset window styling"))
                .on_hover_text("Turn both options on and clear app exclusions.")
                .clicked()
                .then_some(Edit::Reset);
            reset.or(captions).or(borders)
        },
    );

    settings_card(
        ui,
        "Excluded apps",
        Some("Skip both options for an app by entering its executable name."),
        |ui| {
            ui.horizontal(|ui| {
                let id = ui.make_persistent_id("excluded_executable");
                let text = wiz_ui::text_edit(ui, &mut state.input)
                    .id(id)
                    .hint_text("notepad.exe")
                    // The shared field adds 10 points of padding at each end.
                    .desired_width((ui.available_width() - 144.).max(60.))
                    .char_limit(255)
                    .show(ui)
                    .response;
                text.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Executable name")
                });
                if text.changed() {
                    state.error = None;
                }
                let submitted =
                    text.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                let add = ui.add_enabled(
                    !state.input.trim().is_empty(),
                    Button::secondary(Icon::Plus, "Exclude app"),
                );
                if submitted || add.clicked() {
                    match basename(&state.input) {
                        Some(name) => action = Some(Edit::Exclude(name)),
                        None => {
                            state.error =
                                Some("Enter an executable name such as notepad.exe.".into())
                        }
                    }
                    text.request_focus();
                }
            });
            for name in &settings.excluded_apps {
                ui.push_id(name, |ui| {
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), wiz_ui::CONTROL_HEIGHT),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if ui
                                .add(Button::icon(Icon::Close, &format!("Remove {name}")))
                                .clicked()
                            {
                                action = Some(Edit::Include(name.clone()));
                            }
                            ui.add(egui::Label::new(name).truncate())
                                .on_hover_text(name);
                        },
                    );
                });
            }
        },
    );

    if let Some(edit) = action {
        let clear_input = matches!(edit, Edit::Exclude(_) | Edit::Reset);
        let result = if persist {
            profile_path()
                .and_then(|path| Settings::update(&path, edit))
                .map(|saved| *settings = saved)
        } else {
            settings.apply(edit);
            Ok(())
        };
        match result {
            Ok(()) => {
                state.error = None;
                if clear_input {
                    state.input.clear();
                }
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                state.error = Some("Couldn’t read saved window styling. Use Reset window styling to restore its defaults.".into());
            }
            Err(error) => state.error = Some(format!("Couldn’t save window styling. {error}")),
        }
        ui.ctx().request_repaint();
    }
    ui.data_mut(|data| data.insert_temp(id, state));
}

fn switch_row(ui: &mut Ui, value: &mut bool, label: &str) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), wiz_ui::CONTROL_HEIGHT),
        Sense::hover(),
    );
    wiz_ui::switch_at(ui, rect, value, label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executable_exclusions_accept_names_and_reject_paths_and_patterns() {
        assert_eq!(basename(" My App.EXE ").as_deref(), Some("my app.exe"));
        for invalid in [
            "notepad",
            ".exe",
            "other.dll",
            "*.exe",
            r"C:\test\notepad.exe",
            "C:notepad.exe",
        ] {
            assert!(basename(invalid).is_none());
        }
    }

    #[test]
    fn window_style_edits_merge_and_reset_in_a_temporary_profile() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("shellwiz-chrome-{}-{unique}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("window-chrome.json");
        assert_eq!(Settings::read(&path).unwrap(), Settings::default());

        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                barrier.wait();
                Settings::update(&path, Edit::Borders(false)).unwrap();
            });
            barrier.wait();
            Settings::update(&path, Edit::Captions(false)).unwrap();
        });
        let saved =
            Settings::update(&path, Edit::Exclude(basename("Notepad.EXE").unwrap())).unwrap();
        assert!(!saved.borders);
        assert!(!saved.captions);
        assert!(saved.excluded("NOTEPAD.exe"));
        assert_eq!(Settings::read(&path).unwrap(), saved);
        let saved = Settings::update(&path, Edit::Include("notepad.exe".into())).unwrap();
        assert!(!saved.excluded("notepad.exe"));
        assert_eq!(
            Settings::update(&path, Edit::Reset).unwrap(),
            Settings::default()
        );

        fs::write(&path, "broken").unwrap();
        assert!(Settings::update(&path, Edit::Captions(false)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "broken");
        assert_eq!(
            Settings::update(&path, Edit::Reset).unwrap(),
            Settings::default()
        );
        fs::remove_file(&path).unwrap();
        fs::remove_file(path.with_extension("lock")).unwrap();
        fs::remove_dir(&root).unwrap();
    }
}
