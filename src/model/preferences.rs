//! What is saved between runs: pins, look and the edits to them.
use super::*;
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct StoredPin {
    pub(super) label: String,
    pub(super) path: PathBuf,
    pub(super) kind: String,
}

impl From<&Entry> for StoredPin {
    fn from(entry: &Entry) -> Self {
        Self {
            label: entry.label.clone(),
            path: entry.path.clone(),
            kind: format!("{:?}", entry.kind),
        }
    }
}

impl StoredPin {
    fn entry(&self) -> Option<Entry> {
        let kind = match self.kind.as_str() {
            "App" => Kind::App,
            "File" => Kind::File,
            "Folder" => Kind::Folder,
            _ => return None,
        };
        let entry = Entry {
            label: if self.label == "Files" && self.path.ends_with("explorer.exe") {
                "FileWiz".into()
            } else {
                self.label.clone()
            },
            path: self.path.clone(),
            kind,
        };
        catalog::valid_path(&entry).then_some(entry)
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Preferences {
    #[serde(default)]
    pub(super) pins: Vec<StoredPin>,
    #[serde(
        default,
        deserialize_with = "folders::lenient",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub(super) folders: Vec<Folder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) taskbar_pins: Option<Vec<StoredPin>>,
    #[serde(default)]
    pub(super) indexed: Option<bool>,
    #[serde(default)]
    pub(super) theme: usize,
    #[serde(default)]
    pub(super) appearance: Appearance,
}

impl Preferences {
    pub(super) fn taskbar_entries(&self) -> Option<Vec<Entry>> {
        self.taskbar_pins.as_ref().map(|list| {
            list.iter()
                .filter_map(StoredPin::entry)
                .filter(|e| e.kind == Kind::App)
                .collect()
        })
    }

    pub(super) fn store(&self, path: &Path) -> io::Result<Vec<u8>> {
        let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec_pretty(self)?;
        let (tmp, mut handle) = loop {
            let id = NEXT_PREFS_TEMP.fetch_add(1, Ordering::Relaxed);
            let tmp = path.with_extension(format!("{}-{id}.tmp", std::process::id()));
            match fs::File::create_new(&tmp) {
                Ok(handle) => break (tmp, handle),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        };
        let result = handle.write_all(&bytes).and_then(|_| handle.sync_data());
        drop(handle);
        let finish = result.and_then(|_| fs::rename(&tmp, path));
        if finish.is_err() {
            let _ = fs::remove_file(tmp);
        }
        finish.map(|()| bytes)
    }

    pub(super) fn load(path: &Path) -> io::Result<Option<Vec<u8>>> {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) fn entries(&self) -> Vec<Entry> {
        self.pins.iter().filter_map(StoredPin::entry).collect()
    }

    /// The folders without what is no longer a pinned app.
    pub(super) fn shown_folders(&self) -> Vec<Folder> {
        let mut folders = self.folders.clone();
        folders::normalize(&mut folders, &self.entries());
        folders
    }

    pub(super) fn settings(&self) -> DesktopSettings {
        DesktopSettings {
            indexed: self.indexed.unwrap_or(true),
            theme: self.theme.min(2),
            appearance: self.appearance,
        }
    }

    pub(super) fn update(path: &Path, edits: &PreferenceEdits<'_>) -> io::Result<(Self, Vec<u8>)> {
        let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        // Lock a separate file so replacing desktop.json does not replace the lock.
        // Dropping the handle releases it, including when a process exits mid-save.
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        let stored = Self::load(path)?;
        let known = stored
            .as_ref()
            .and_then(|bytes| serde_json::from_slice::<Self>(bytes).ok());
        if let (Some(bytes), None) = (&stored, &known) {
            // Nobody can use it as it is, but it can still be repaired.
            fs::write(path.with_extension("unreadable.json"), bytes)?;
        }
        let mut latest = known.unwrap_or_else(|| Self {
            pins: stored_defaults(edits.apps),
            ..Self::default()
        });
        let settings = latest.settings().with_changes(edits.before, edits.after);
        latest.indexed = Some(settings.indexed);
        latest.theme = settings.theme;
        latest.appearance = settings.appearance;
        for edit in edits.pins {
            edit.apply(&mut latest, edits.apps);
        }
        latest.folders = latest.shown_folders();
        let bytes = latest.store(path)?;
        Ok((latest, bytes))
    }
}

pub(super) fn config_path() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|directory| directory.join("desktop.json"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct DesktopSettings {
    pub(super) indexed: bool,
    pub(super) theme: usize,
    pub(super) appearance: Appearance,
}

impl DesktopSettings {
    pub(super) fn with_changes(self, before: Self, after: Self) -> Self {
        fn choose<T: Copy + Eq>(stored: T, before: T, after: T) -> T {
            if before == after { stored } else { after }
        }
        Self {
            indexed: choose(self.indexed, before.indexed, after.indexed),
            theme: choose(self.theme, before.theme, after.theme),
            appearance: self
                .appearance
                .with_changes(before.appearance, after.appearance),
        }
    }
}

pub(super) struct PreferenceEdits<'a> {
    pub(super) before: DesktopSettings,
    pub(super) after: DesktopSettings,
    pub(super) pins: &'a [PinEdit],
    pub(super) apps: &'a [Entry],
}

pub(super) enum PinEdit {
    Taskbar(StoredPin, bool),
    Add(StoredPin),
    Remove(PathBuf),
    Move {
        path: PathBuf,
        anchor: PathBuf,
        after: bool,
    },
    Folder(FolderEdit),
    Reset,
}

impl PinEdit {
    pub(super) fn apply(&self, prefs: &mut Preferences, apps: &[Entry]) {
        let pins = &mut prefs.pins;
        match self {
            Self::Taskbar(pin, add) => {
                let bar = prefs.taskbar_pins.get_or_insert_with(|| {
                    pins.iter()
                        .filter(|pin| pin.kind == "App")
                        .take(DEFAULT_BAR_PINS)
                        .cloned()
                        .collect()
                });
                if *add {
                    if !bar.iter().any(|other| other.path == pin.path) {
                        bar.push(pin.clone());
                    }
                } else {
                    bar.retain(|other| other.path != pin.path);
                }
            }
            Self::Add(pin) => {
                if !pins.iter().any(|other| other.path == pin.path) {
                    pins.push(pin.clone());
                }
            }
            Self::Remove(path) => pins.retain(|pin| pin.path != *path),
            Self::Move {
                path,
                anchor,
                after,
            } => {
                let source = pins.iter().position(|pin| pin.path == *path);
                let target = pins.iter().position(|pin| pin.path == *anchor);
                if let (Some(source), Some(target)) = (source, target)
                    && source != target
                {
                    let pin = pins.remove(source);
                    let anchor_index = target - usize::from(source < target);
                    pins.insert(anchor_index + usize::from(*after), pin);
                }
            }
            Self::Folder(edit) => {
                if let Some((path, anchor)) = folders::apply(&mut prefs.folders, edit) {
                    let after = false;
                    Self::Move {
                        path,
                        anchor,
                        after,
                    }
                    .apply(prefs, apps);
                }
            }
            Self::Reset => {
                prefs.folders.clear();
                *pins = stored_defaults(apps);
                prefs.taskbar_pins = None;
            }
        }
    }
}
