//! Gives the windows of other apps the Wiz look.
//!
//! The window manager draws title bars with the GTK theme, so one theme covers
//! those and the GTK apps themselves. ShellWiz's own session chooses it through
//! the environment, which leaves the settings of other desktops alone. On
//! another desktop it is an ordinary theme that the settings can choose, and
//! the one from before comes back when that is turned off.
use crate::control::{self, Desktop};
use eframe::egui::Color32;
use std::{
    fmt::Write as _,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, mpsc},
};
use wiz_ui::{Palette, Product};

pub const NAME: &str = "ShellWiz";
/// GTK reads its theme name from this variable first.
pub const VARIABLE: &str = "GTK_THEME";
/// Apps keep a theme they have read, so each set of colors gets its own name.
pub const SHARED: &str = "Wiz-";
const KEY: &str = "gtk-theme";

fn data() -> io::Result<PathBuf> {
    shellwiz::native::absolute("XDG_DATA_HOME")
        .or_else(|| shellwiz::native::absolute("HOME").map(|home| home.join(".local/share")))
        .ok_or_else(|| io::Error::other("there is no home folder"))
}

/// A data folder for the window manager alone. It draws title bars with the
/// theme of the Cinnamon settings and ignores [`VARIABLE`], so the ShellWiz
/// theme carries that name here.
pub fn title_bars() -> io::Result<PathBuf> {
    let chosen = crate::control::get("org.cinnamon.desktop.interface", "gtk-theme")
        .map_err(io::Error::other)?;
    if chosen.is_empty() || chosen.starts_with('.') || chosen.contains('/') {
        return Err(io::Error::other("the current theme has no usable name"));
    }
    let theme = data()?.join("themes").join(NAME);
    let folder = data()?.join("shellwiz/title-bars");
    let names = folder.join("themes");
    fs::create_dir_all(&names)?;
    match symlink(theme, names.join(chosen)) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
        _ => Ok(folder),
    }
}

/// Saves the theme in the colors chosen in ShellWiz. Apps read it when they
/// start.
pub fn save() -> io::Result<()> {
    write(&data()?.join("themes").join(NAME), &palette())
}

fn palette() -> Palette {
    wiz_ui::theme::read()
        .ok()
        .flatten()
        .unwrap_or(Product::ShellWiz)
        .palette()
}

fn write(theme: &Path, palette: &Palette) -> io::Result<()> {
    for (folder, base) in BASES {
        let folder = theme.join(folder);
        fs::create_dir_all(&folder)?;
        // Another session of the same user may be reading the old file.
        let draft = folder.join(format!(".gtk-{}.css", std::process::id()));
        fs::write(&draft, css(base, palette))?;
        fs::rename(draft, folder.join("gtk.css"))?;
    }
    Ok(())
}

/// The settings that hold the theme on this desktop.
fn schema() -> Option<&'static str> {
    let schema = match control::desktop() {
        Desktop::Cinnamon => "org.cinnamon.desktop.interface",
        Desktop::Gnome => "org.gnome.desktop.interface",
        _ => return None,
    };
    control::has_key(schema, KEY).then_some(schema)
}

/// The theme from before, which also tells that the look was turned on once.
fn before() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join("app-theme-before"))
}

/// Whether other apps use the look now. `None` when this desktop keeps its
/// theme somewhere else.
pub fn matching() -> Option<bool> {
    let chosen = control::get(schema()?, KEY).ok()?;
    Some(chosen.starts_with(SHARED))
}

pub fn set_matching(on: bool) -> Result<(), String> {
    let schema = schema().ok_or("This desktop keeps its app theme somewhere else.")?;
    let chosen = control::get(schema, KEY)?;
    let before = before().ok_or("There is no settings folder.")?;
    if !on {
        return match fs::read_to_string(before) {
            Ok(theme) if !theme.is_empty() => control::set(schema, KEY, &control::text(&theme)),
            _ => control::reset(schema, KEY),
        };
    }
    let save = |error: io::Error| format!("The theme could not be saved: {error}");
    if !chosen.starts_with(SHARED) {
        if let Some(folder) = before.parent() {
            fs::create_dir_all(folder).map_err(save)?;
        }
        fs::write(before, &chosen).map_err(save)?;
    }
    let palette = palette();
    let mut colors = DefaultHasher::new();
    BASES.map(|(_, base)| css(base, &palette)).hash(&mut colors);
    let name = format!("{SHARED}{:08x}", colors.finish() as u32);
    if name == chosen {
        return Ok(());
    }
    let themes = data().map_err(save)?.join("themes");
    remove_old(&themes, [&chosen, &name]);
    write(&themes.join(&name), &palette).map_err(save)?;
    control::set(schema, KEY, &control::text(&name))
}

/// Removes themes for colors that are no longer in use.
fn remove_old(themes: &Path, keep: [&str; 2]) {
    let ours = |name: &str| {
        name.strip_prefix(SHARED)
            .is_some_and(|rest| rest.len() == 8 && rest.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    for theme in fs::read_dir(themes).into_iter().flatten().flatten() {
        let name = theme.file_name();
        if !name
            .to_str()
            .is_some_and(|name| ours(name) && !keep.contains(&name))
        {
            continue;
        }
        // Only what `write` made, so nothing else can be lost.
        for (folder, _) in BASES {
            let folder = theme.path().join(folder);
            let _ = fs::remove_file(folder.join("gtk.css"));
            let _ = fs::remove_dir(folder);
        }
        let _ = fs::remove_dir(theme.path());
    }
}

/// Keeps the look in the current colors. The first call turns it on once, and
/// after that the choice in the settings counts.
pub fn follow(colors: Option<Product>) {
    static WORKER: OnceLock<mpsc::Sender<()>> = OnceLock::new();
    static LAST: Mutex<Option<Option<Product>>> = Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if last.replace(colors) == Some(colors) {
            return;
        }
    }
    let worker = WORKER.get_or_init(|| {
        let (sender, changes) = mpsc::channel();
        std::thread::spawn(move || {
            for () in changes {
                let first = before().is_some_and(|before| !before.exists());
                if (first || matching() == Some(true))
                    && schema().is_some()
                    && let Err(error) = set_matching(true)
                {
                    crate::log(&format!("App windows: {error}"));
                }
            }
        });
        sender
    });
    let _ = worker.send(());
}

/// The folder of each GTK version and the built-in theme the rules build on.
const BASES: [(&str, &str); 2] = [
    ("gtk-3.0", "Adwaita/gtk-contained-dark.css"),
    ("gtk-4.0", "Default/Default-dark.css"),
];

fn css(base: &str, palette: &Palette) -> String {
    let mut css = format!("@import url(\"resource:///org/gtk/libgtk/theme/{base}\");\n");
    let hex = |color: Color32| format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
    for (names, color) in [
        ("wiz_bg theme_base_color content_view_bg", palette.bg),
        ("wiz_panel theme_bg_color", palette.panel),
        ("wiz_surface", palette.surface),
        ("wiz_line borders unfocused_borders", palette.line),
        ("wiz_text theme_fg_color theme_text_color", palette.text),
        ("wiz_muted theme_unfocused_fg_color", palette.muted),
        ("wiz_accent theme_selected_bg_color", palette.accent),
        ("wiz_ink theme_selected_fg_color", palette.ink),
        ("wiz_hover", palette.hover),
        ("wiz_active", palette.active),
    ] {
        for name in names.split(' ') {
            let _ = writeln!(css, "@define-color {name} {};", hex(color));
        }
    }
    css + include_str!("app_theme.css")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_unused_themes_are_removed() {
        let themes = std::env::temp_dir().join(format!("shellwiz-themes-{}", std::process::id()));
        let palette = Product::ShellWiz.palette();
        for name in [
            "Wiz-00000001",
            "Wiz-00000002",
            "Wiz-00000003",
            "Wiz-mine",
            "Mint",
        ] {
            write(&themes.join(name), &palette).unwrap();
        }
        fs::write(themes.join("Wiz-00000003/notes"), "mine").unwrap();
        remove_old(&themes, ["Mint-Y", "Wiz-00000002"]);
        let mut left: Vec<_> = fs::read_dir(&themes)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort_unstable();
        // The extra file keeps its folder.
        assert_eq!(left, ["Mint", "Wiz-00000002", "Wiz-00000003", "Wiz-mine"]);
        fs::remove_dir_all(themes).unwrap();
    }

    #[test]
    fn every_color_the_rules_use_is_defined() {
        let css = css("base.css", &Product::ShellWiz.palette());
        let end = |c: char| !c.is_ascii_alphanumeric() && c != '_';
        let mut used = 0;
        for name in css.split('@').skip(1).map(|rest| rest.split(end).next()) {
            let name = name.unwrap();
            if name.starts_with("wiz_") {
                assert!(css.contains(&format!("@define-color {name} #")), "{name}");
                used += 1;
            }
        }
        assert!(used > 20);
        assert_eq!(css.matches('{').count(), css.matches('}').count());
    }
}
