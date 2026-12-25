//! What lies on the desktop: files, folder shortcuts, drives and the trash.
use crate::catalog::{Entry, Kind};
use eframe::egui::{ColorImage, Context};
use shellwiz::catalog::{
    self,
    desktop_entry::{self, Environment},
    icon_theme,
};
use std::{
    collections::HashMap,
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, SystemTime},
};

#[path = "templates.rs"]
mod templates;
use templates::follow_templates;
pub use templates::{from_template, templates};
#[path = "desktop_icons/choices.rs"]
mod choices;
#[path = "desktop_icons/drag_out.rs"]
mod drag_out;
#[path = "desktop_icons/trash.rs"]
mod trash;
use super::view::Pile;
pub use choices::save_view;
pub use drag_out::DragOut;
pub use trash::{Summary, Thrown, restore, size_text};

const CHECK: Duration = Duration::from_secs(1);
/// Large enough for a display with double density.
const EDGE: u32 = 96;
const MAX_ITEMS: usize = 2_000;
const MAX_PICTURE_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    /// A file in the desktop folder.
    Desktop,
    /// One of the person's own folders.
    Shortcut,
    Drive,
    Trash,
    /// Several files of one kind.
    Stack(Pile),
}

#[derive(Clone)]
pub struct Item {
    pub entry: Entry,
    pub origin: Origin,
    /// Starters only run when the person or the system trusts them.
    pub trusted: bool,
    pub mime: String,
    pub icon: Option<Arc<ColorImage>>,
    /// The icon is a small copy of the picture itself.
    pub thumbnail: bool,
    /// Of files, for sorting. Folders count as nothing.
    pub size: u64,
    pub changed: Option<SystemTime>,
}

impl Item {
    /// Names the item in the saved positions.
    pub fn key(&self) -> String {
        match self.origin {
            Origin::Desktop => self
                .entry
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            Origin::Shortcut => format!("shortcut:{}", self.entry.label),
            Origin::Drive => format!("drive:{}", self.entry.path.display()),
            Origin::Trash => "trash:".into(),
            Origin::Stack(pile) => format!("stack:{}", pile.name()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Shown {
    pub files: bool,
    pub shortcuts: bool,
    /// The icons of the system instead of Wiz Sunset.
    pub system_icons: bool,
    /// The order depends on sizes or dates, so changes to files count.
    pub measure: bool,
}

pub struct Watcher {
    wanted: Sender<Shown>,
    pub items: Receiver<(Vec<Item>, Summary)>,
}

impl Watcher {
    pub fn start(ctx: &Context) -> Self {
        let (wanted, changes) = mpsc::channel();
        let (sender, items) = mpsc::channel();
        let ctx = ctx.clone();
        let work = move || {
            let mut shown = None;
            let mut last = None;
            let mut pictures = HashMap::new();
            let mut counted = None;
            let mut summary = Summary::default();
            loop {
                match changes.recv_timeout(CHECK) {
                    Ok(wanted) => shown = Some(wanted),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                let Some(shown) = shown else { continue };
                follow_templates();
                let state = State::read(shown);
                // Counting can take a while, so only after a change.
                if counted.as_ref() != Some(&state.trash) {
                    summary = trash::summary(&trash::dirs(&disks()));
                    counted = Some(state.trash.clone());
                }
                let state = Some((shown, state));
                if state == last {
                    continue;
                }
                last = state;
                let items = read(shown, summary.count > 0, &mut pictures);
                if sender.send((items, summary.clone())).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        };
        let _ = std::thread::Builder::new()
            .name("desktop icons".into())
            .spawn(work);
        Self { wanted, items }
    }

    pub fn show(&self, shown: Shown) {
        let _ = self.wanted.send(shown);
    }
}

/// What a new look at the desktop depends on.
#[derive(PartialEq)]
struct State {
    folder: Option<SystemTime>,
    drives: Vec<PathBuf>,
    trash: Vec<Option<SystemTime>>,
    /// Sizes and dates of the files, when the order asks for them.
    files: Vec<(u64, Option<SystemTime>)>,
}

impl State {
    fn read(shown: Shown) -> Self {
        let folder = folder();
        let files = folder
            .iter()
            .filter(|_| shown.measure)
            .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
            .take(MAX_ITEMS)
            .filter_map(|entry| entry.metadata().ok())
            .map(|file| (file.len(), file.modified().ok()))
            .collect();
        Self {
            folder: folder.and_then(|folder| fs::metadata(folder).ok()?.modified().ok()),
            drives: drives(),
            trash: trash::stamp(&trash::dirs(&disks())),
            files,
        }
    }
}

pub fn folder() -> Option<PathBuf> {
    catalog::places()
        .into_iter()
        .find(|place| place.label == "Desktop")
        .map(|place| place.path)
}

type Pictures = HashMap<PathBuf, (Option<SystemTime>, Option<Arc<ColorImage>>)>;

fn read(shown: Shown, full: bool, pictures: &mut Pictures) -> Vec<Item> {
    let mut items = Vec::new();
    let mut add = |label: &str, path: PathBuf, kind, origin| {
        items.push(Item {
            entry: Entry {
                label: label.to_owned(),
                path,
                kind,
            },
            origin,
            trusted: true,
            mime: String::new(),
            icon: None,
            thumbnail: false,
            size: 0,
            changed: None,
        });
    };
    if shown.shortcuts {
        for place in catalog::places() {
            if ["Home", "Documents", "Downloads", "Pictures"].contains(&place.label.as_str()) {
                add(&place.label, place.path, Kind::Folder, Origin::Shortcut);
            }
        }
    }
    if shown.files {
        for drive in drives() {
            let label = drive
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            add(&label, drive, Kind::Folder, Origin::Drive);
        }
        let trash = home_trash().unwrap_or_default();
        add("Trash", trash, Kind::Folder, Origin::Trash);
        items.extend(files());
    }
    for item in &mut items {
        find_icon(item, shown.system_icons, full, pictures);
    }
    pictures.retain(|path, _| items.iter().any(|item| item.entry.path == *path));
    items
}

fn files() -> Vec<Item> {
    let Some(folder) = folder() else {
        return Vec::new();
    };
    let mut paths: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().as_bytes();
            !name.starts_with(b".") && !name.ends_with(b"~")
        })
        .take(MAX_ITEMS)
        .collect();
    // Folders first, then by name.
    paths.sort_by_cached_key(|path| {
        (
            !path.is_dir(),
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase(),
        )
    });
    let mimes = mimes(&paths);
    let env = Environment::current();
    paths
        .into_iter()
        .map(|path| {
            let mime = mimes.get(&path).cloned().unwrap_or_default();
            item(path, mime, &env)
        })
        .collect()
}

fn item(path: PathBuf, mime: String, env: &Environment) -> Item {
    let mut label = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut kind = if path.is_dir() {
        Kind::Folder
    } else {
        Kind::File
    };
    let mut trusted = true;
    if kind == Kind::File
        && path.extension() == Some(OsStr::new("desktop"))
        && let Some(starter) = desktop_entry::read(&path, "", env)
    {
        kind = Kind::App;
        trusted = may_run(&path);
        // A starter could call itself anything. Its file name is honest.
        if trusted {
            label = starter.name;
        }
    }
    let file = fs::symlink_metadata(&path).ok();
    Item {
        origin: Origin::Desktop,
        trusted,
        mime,
        icon: None,
        thumbnail: false,
        size: file
            .as_ref()
            .filter(|file| !file.is_dir())
            .map_or(0, |file| file.len()),
        changed: file.and_then(|file| file.modified().ok()),
        entry: Entry { label, path, kind },
    }
}

/// Asks the file again when it is opened, because it can have been replaced
/// since the desktop was read.
pub fn trusted(item: &Item) -> bool {
    let starter = item.origin == Origin::Desktop && item.entry.kind == Kind::App;
    item.trusted && (!starter || may_run(&item.entry.path))
}

/// Runnable files, as other desktops ask for as well.
fn may_run(starter: &Path) -> bool {
    fs::metadata(starter).is_ok_and(|file| file.permissions().mode() & 0o111 != 0)
}

/// Lets a starter run from now on.
pub fn trust(starter: &Path) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("The file could not be changed: {error}");
    let mut permissions = fs::metadata(starter).map_err(failed)?.permissions();
    permissions.set_mode(permissions.mode() | 0o100);
    fs::set_permissions(starter, permissions).map_err(failed)?;
    // The watcher looks at the folder's own time.
    if let Some(folder) = starter.parent()
        && let Ok(folder) = fs::File::open(folder)
    {
        let _ = folder.set_modified(SystemTime::now());
    }
    Ok(())
}

/// The type of every file, asked in one go.
fn mimes(paths: &[PathBuf]) -> HashMap<PathBuf, String> {
    let mut mimes = HashMap::new();
    for some in paths.chunks(200) {
        let output = Command::new("gio")
            .args(["info", "-a", "standard::content-type"])
            .args(some)
            .env("LC_ALL", "C.UTF-8")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        if let Ok(output) = output {
            mimes.extend(parse_mimes(&String::from_utf8_lossy(&output.stdout)));
        }
    }
    mimes
}

fn parse_mimes(text: &str) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let mut path = None;
    for line in text.lines() {
        if let Some(local) = line.strip_prefix("local path: ") {
            path = Some(PathBuf::from(local));
        } else if let Some(mime) = line.trim().strip_prefix("standard::content-type: ")
            && let Some(path) = path.take()
        {
            found.push((path, mime.to_owned()));
        }
    }
    found
}

fn find_icon(item: &mut Item, system_icons: bool, full: bool, pictures: &mut Pictures) {
    let named = |names: &[&str]| {
        names
            .iter()
            .find_map(|name| icon_theme::art(name, EDGE))
            .map(|(pixels, size)| Arc::new(ColorImage::from_rgba_premultiplied(size, &pixels)))
    };
    if matches!(item.mime.as_str(), "image/png" | "image/jpeg") {
        let changed = fs::metadata(&item.entry.path)
            .ok()
            .and_then(|file| file.modified().ok());
        let (seen, picture) = pictures
            .entry(item.entry.path.clone())
            .or_insert_with(|| (changed, thumbnail(&item.entry.path)));
        if *seen != changed {
            (*seen, *picture) = (changed, thumbnail(&item.entry.path));
        }
        if picture.is_some() {
            item.icon.clone_from(picture);
            item.thumbnail = true;
            return;
        }
    }
    if item.entry.kind == Kind::App {
        let icon = desktop_entry::read(&item.entry.path, "", &Environment::current())
            .filter(|_| item.trusted)
            .map(|starter| starter.icon)
            .unwrap_or_default();
        item.icon = named(&[&icon, "application-x-executable"]);
        return;
    }
    if !system_icons {
        return;
    }
    item.icon = match (item.origin, item.entry.label.as_str()) {
        (Origin::Trash, _) if full => named(&["user-trash-full", "user-trash"]),
        (Origin::Trash, _) => named(&["user-trash"]),
        (Origin::Drive, _) => named(&["drive-removable-media", "drive-harddisk"]),
        (Origin::Shortcut, "Home") => named(&["user-home", "folder"]),
        (Origin::Shortcut, "Downloads") => named(&["folder-download", "folder"]),
        (Origin::Shortcut, label) => {
            named(&[&format!("folder-{}", label.to_lowercase()), "folder"])
        }
        _ if item.entry.kind == Kind::Folder => named(&["folder"]),
        _ => {
            let general = item.mime.split('/').next().unwrap_or_default();
            named(&[
                &item.mime.replace('/', "-"),
                &format!("{general}-x-generic"),
                "text-x-generic",
            ])
        }
    };
}

fn thumbnail(path: &Path) -> Option<Arc<ColorImage>> {
    let file = fs::metadata(path).ok()?;
    if !file.is_file() || file.len() > MAX_PICTURE_BYTES {
        return None;
    }
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let small = reader.decode().ok()?.thumbnail(EDGE, EDGE).to_rgba8();
    let size = [small.width() as usize, small.height() as usize];
    Some(Arc::new(ColorImage::from_rgba_unmultiplied(
        size,
        small.as_raw(),
    )))
}

fn disks() -> Vec<PathBuf> {
    crate::native::disks()
        .into_iter()
        .map(|disk| disk.path)
        .collect()
}

/// Removable and extra drives that are ready to use.
fn drives() -> Vec<PathBuf> {
    let mut drives: Vec<_> = disks()
        .into_iter()
        .filter(|path| {
            ["/media", "/run/media"]
                .iter()
                .any(|root| path.starts_with(root))
        })
        .collect();
    drives.sort_unstable();
    drives
}

fn home_trash() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
        .map(|data| data.join("Trash/files"))
}

fn gio(arguments: &[&OsStr]) -> Result<(), String> {
    let output = Command::new("gio")
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Could not start gio: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr);
    let text = text.trim();
    Err(text.strip_prefix("gio: ").unwrap_or(text).to_owned())
}

pub fn open_trash() -> Result<(), String> {
    let mut open = Command::new("gio");
    open.args(["open", "trash:///"]);
    catalog::detach(open)
}

/// Deletes for good. The caller asked the person first.
pub fn empty_trash() -> Result<(), String> {
    trash::empty(&trash::dirs(&disks()))
}

pub fn eject(drive: &Path) -> Result<(), String> {
    gio(&["mount".as_ref(), "-e".as_ref(), drive.as_ref()])
}

pub fn open_terminal(folder: &Path) -> Result<(), String> {
    let program =
        catalog::terminal(&Environment::current().path).ok_or("No terminal was found.")?;
    let mut terminal = Command::new(&program[0]);
    terminal.current_dir(folder);
    catalog::detach(terminal)
}

/// Apps that open this type of file, the usual one first.
pub fn apps_for(mime: &str) -> Vec<Entry> {
    let index = desktop_entry::index();
    catalog::apps_for_type(mime)
        .1
        .iter()
        .filter_map(|id| index.by_id(id))
        .map(|app| Entry {
            label: app.name.clone(),
            path: app.path.clone(),
            kind: Kind::App,
        })
        .collect()
}

pub fn open_with(app: &Path, file: &Path) -> Result<(), String> {
    let mut launch = Command::new("gio");
    launch.arg("launch").arg(app).arg(file);
    catalog::detach(launch)
}

/// Makes an empty text file with a free name and returns that name.
pub fn new_document(folder: &Path) -> Result<PathBuf, String> {
    for number in 1..1000 {
        let path = folder.join(numbered("New text file", number, ".txt"));
        match fs::File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("The file could not be made: {error}")),
        }
    }
    Err("There are too many new files already.".into())
}

pub fn free_folder_name(folder: &Path) -> String {
    (1..1000)
        .map(|number| numbered("New folder", number, ""))
        .find(|name| fs::symlink_metadata(folder.join(name)).is_err())
        .unwrap_or_else(|| "New folder".into())
}

fn numbered(name: &str, number: u32, ending: &str) -> String {
    if number == 1 {
        format!("{name}{ending}")
    } else {
        format!("{name} {number}{ending}")
    }
}

type Cell = (u16, u16);

fn positions_file() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join("desktop-icons.json"))
}

pub fn positions() -> HashMap<String, Cell> {
    positions_file()
        .and_then(|file| fs::read(file).ok())
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

pub fn save_positions(cells: &HashMap<String, Cell>) -> std::io::Result<()> {
    let file = positions_file().ok_or_else(|| std::io::Error::other("no settings folder"))?;
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = file.with_extension("json.new");
    fs::write(&draft, serde_json::to_vec(cells)?)?;
    fs::rename(draft, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_are_read_from_gio() {
        let text = "uri: file:///a/b%20c.md\nlocal path: /a/b c.md\nunix mount: / ext4\nattributes:\n  standard::content-type: text/markdown\nuri: file:///a/d\nlocal path: /a/d\nattributes:\n  standard::content-type: inode/directory\n";
        assert_eq!(
            parse_mimes(text),
            [
                ("/a/b c.md".into(), "text/markdown".into()),
                ("/a/d".into(), "inode/directory".into())
            ]
        );
    }

    #[test]
    fn a_starter_hides_behind_its_file_name_until_it_is_trusted() {
        let folder = std::env::temp_dir().join(format!("shellwiz-icons-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("photo.desktop");
        fs::write(
            &path,
            "[Desktop Entry]\nType=Application\nName=photo.jpg\nExec=true\n",
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        let env = Environment::current();
        let before = item(path.clone(), String::new(), &env);
        assert_eq!(before.entry.label, "photo.desktop");
        assert!(!before.trusted);
        trust(&path).unwrap();
        let after = item(path, String::new(), &env);
        assert_eq!(after.entry.label, "photo.jpg");
        assert!(trusted(&after));
        // Another file with the same name takes its place.
        fs::set_permissions(&after.entry.path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!trusted(&after));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn new_items_get_a_free_name() {
        let folder = std::env::temp_dir().join(format!("shellwiz-new-{}", std::process::id()));
        fs::create_dir_all(folder.join("New folder")).unwrap();
        assert_eq!(free_folder_name(&folder), "New folder 2");
        assert!(
            new_document(&folder)
                .unwrap()
                .ends_with("New text file.txt")
        );
        assert!(
            new_document(&folder)
                .unwrap()
                .ends_with("New text file 2.txt")
        );
        fs::remove_dir_all(folder).unwrap();
    }
}
