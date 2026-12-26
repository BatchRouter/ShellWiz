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
use wiz_ui::{Frame, Look, Palette, Product};

pub const NAME: &str = "ShellWiz";
/// GTK reads its theme name from this variable first.
pub const VARIABLE: &str = "GTK_THEME";
/// Apps keep a theme they have read, so each set of colors gets its own name.
pub const SHARED: &str = "Wiz-";
const KEY: &str = "gtk-theme";
/// The theme from before ours, in the settings folder.
const BEFORE: &str = "app-theme-before";

pub fn data() -> io::Result<PathBuf> {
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
    write(&data()?.join("themes").join(NAME), &palette(), frame())
}

/// The corners and the line that the person chose for windows.
fn frame() -> Frame {
    wiz_ui::theme::read_look().unwrap_or_default().frame
}

pub fn palette() -> Palette {
    let product = wiz_ui::theme::read().ok().flatten();
    let look = wiz_ui::theme::read_look().unwrap_or_default();
    look.palette(product.unwrap_or(Product::ShellWiz))
}

fn write(theme: &Path, palette: &Palette, frame: Frame) -> io::Result<()> {
    for (folder, base) in bases(palette) {
        let folder = theme.join(folder);
        fs::create_dir_all(&folder)?;
        // Another session of the same user may be reading the old file.
        let draft = folder.join(format!(".gtk-{}.css", std::process::id()));
        fs::write(&draft, css(base, palette, frame))?;
        for (name, picture) in marks(palette) {
            fs::write(folder.join(name), picture)?;
        }
        fs::write(folder.join(DARK), "@import url(\"gtk.css\");\n")?;
        fs::rename(draft, folder.join("gtk.css"))?;
    }
    Ok(())
}

/// Apps that ask for a dark window read this file instead.
const DARK: &str = "gtk-dark.css";

/// The marks on the window buttons, drawn as in wiz-ui: 10 pixels wide in a
/// picture of 14.
const MARKS: [(&str, &str); 4] = [
    ("minimize", "M2 7H12"),
    (
        "maximize",
        "M3.5 2h7a1.5 1.5 0 0 1 1.5 1.5v7a1.5 1.5 0 0 1-1.5 1.5h-7a1.5 1.5 0 0 1-1.5-1.5v-7a1.5 1.5 0 0 1 1.5-1.5z",
    ),
    (
        "restore",
        "M3.5 4.5h4.5a1.5 1.5 0 0 1 1.5 1.5v4.5a1.5 1.5 0 0 1-1.5 1.5h-4.5a1.5 1.5 0 0 1-1.5-1.5v-4.5a1.5 1.5 0 0 1 1.5-1.5zM4.5 2H12V9.5",
    ),
    ("close", "M2 2L12 12M12 2L2 12"),
];

fn mark_file(mark: &str, hovered: bool, scale: u8) -> String {
    let state = if hovered { "-hover" } else { "" };
    format!("{mark}{state}@{scale}.svg")
}

fn marks(palette: &Palette) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for (mark, path) in MARKS {
        for (hovered, scale) in [(false, 1), (false, 2), (true, 1), (true, 2)] {
            let color = match (hovered, mark) {
                (false, _) => palette.muted,
                (true, "close") => Color32::WHITE,
                (true, _) => palette.text,
            };
            // Upright and level lines sit in the middle of a pixel, as in `wiz-ui`,
            // or they would be blurred over two.
            let half = 0.5 / f32::from(scale);
            let (x, y) = match mark {
                "minimize" => (0., half),
                "close" => (0., 0.),
                _ => (half, half),
            };
            let size = 16 * scale;
            files.push((
                mark_file(mark, hovered, scale),
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="-1 -1 16 16"><path d="{path}" transform="translate({x} {y})" fill="none" stroke="{}" stroke-width="1.2"/></svg>"#,
                    hex(color)
                ),
            ));
        }
    }
    files
}

/// Puts the marks on the buttons of a window.
fn mark_rules() -> String {
    let mut css = String::new();
    for (mark, _) in MARKS {
        // One button does both, and a window that fills the screen has a class.
        let (window, button) = match mark {
            "restore" => (".maximized ", "maximize"),
            _ => ("", mark),
        };
        for hovered in [false, true] {
            let state = if hovered { ":hover" } else { "" };
            let _ = writeln!(
                css,
                "{window}button.titlebutton.{button}{state}, \
                 {window}windowcontrols > button.{button}:not(.titlebutton){state} {{\n  \
                 background-image: -gtk-scaled(url(\"{}\"), url(\"{}\"));\n}}",
                mark_file(mark, hovered, 1),
                mark_file(mark, hovered, 2),
            );
        }
    }
    css
}

fn hex(color: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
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
    shellwiz::settings_dir().map(|folder| folder.join(BEFORE))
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
    if let Err(error) = crate::qt_theme::refresh(&palette) {
        crate::log(&format!("Qt apps: {error}"));
    }
    let mut colors = DefaultHasher::new();
    bases(&palette)
        .map(|(_, base)| css(base, &palette, frame()))
        .hash(&mut colors);
    let name = format!("{SHARED}{:08x}", colors.finish() as u32);
    if name == chosen {
        return Ok(());
    }
    let themes = data().map_err(save)?.join("themes");
    remove_old(&themes, [&chosen, &name]);
    write(&themes.join(&name), &palette, frame()).map_err(save)?;
    control::set(schema, KEY, &control::text(&name))
}

/// Asks websites and apps that have both to be light or dark.
fn set_scheme(light: bool) -> Result<(), String> {
    const KEY: &str = "color-scheme";
    let schemas = ["org.x.apps.portal", "org.gnome.desktop.interface"];
    let mut schemas = schemas.into_iter();
    let Some(schema) = schemas.find(|schema| control::has_key(schema, KEY)) else {
        return Ok(());
    };
    let value = if light { "prefer-light" } else { "prefer-dark" };
    control::set(schema, KEY, &control::text(value))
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
        for folder in FOLDERS {
            let folder = theme.path().join(folder);
            for name in ["gtk.css".to_owned(), DARK.to_owned()]
                .into_iter()
                .chain(marks(&palette()).into_iter().map(|(name, _)| name))
            {
                let _ = fs::remove_file(folder.join(name));
            }
            let _ = fs::remove_dir(folder);
        }
        let _ = fs::remove_dir(theme.path());
    }
}

/// Keeps the look in the current colors. The first call turns it on once, and
/// after that the choice in the settings counts.
pub fn follow(colors: Option<Product>, look: Look) {
    // Whether it became dark or light, which is not known at first.
    static WORKER: OnceLock<mpsc::Sender<Option<bool>>> = OnceLock::new();
    static LAST: Mutex<Option<(Option<Product>, Look)>> = Mutex::new(None);
    let turned = {
        let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let before = last.replace((colors, look));
        if before == Some((colors, look)) {
            return;
        }
        before
            .is_some_and(|(_, before)| before.light != look.light)
            .then_some(look.light)
    };
    let worker = WORKER.get_or_init(|| {
        let (sender, changes) = mpsc::channel();
        std::thread::spawn(move || {
            for turned in changes {
                if crate::session::own() {
                    // Apps that start from now on read it.
                    if let Err(error) = save() {
                        crate::log(&format!("App windows: {error}"));
                    }
                    if let Err(error) = crate::qt_theme::save(&palette()) {
                        crate::log(&format!("Qt apps: {error}"));
                    }
                    continue;
                }
                // A trial leaves other apps alone until somebody asks for it.
                let trial = shellwiz::native::trial().is_some();
                let first = !trial && before().is_some_and(|before| !before.exists());
                if (first || matching() == Some(true))
                    && schema().is_some()
                    && let Err(error) = set_matching(true)
                {
                    crate::log(&format!("App windows: {error}"));
                }
                // Websites and apps with a look of their own turn with ours.
                if let Some(light) = turned
                    && matching() == Some(true)
                    && let Err(error) = set_scheme(light)
                {
                    crate::log(&format!("App windows: {error}"));
                }
            }
        });
        sender
    });
    let _ = worker.send(turned);
}

/// Gives other apps their theme back when it was changed during a trial, which
/// kept its settings in this folder.
pub fn end_trial(settings: &Path) -> Result<(), String> {
    let (Ok(before), Some(schema)) = (fs::read_to_string(settings.join(BEFORE)), schema()) else {
        return Ok(());
    };
    let chosen = control::get(schema, KEY)?;
    if chosen.starts_with(SHARED) {
        control::set(schema, KEY, &control::text(&before))?;
        let themes = data().map_err(|error| error.to_string())?.join("themes");
        remove_old(&themes, ["", &before]);
    }
    Ok(())
}

const FOLDERS: [&str; 2] = ["gtk-3.0", "gtk-4.0"];

/// The folder of each GTK version and the built-in theme the rules build on.
fn bases(palette: &Palette) -> [(&'static str, &'static str); 2] {
    let bases = if palette.light {
        ["Adwaita/gtk-contained.css", "Default/Default-light.css"]
    } else {
        ["Adwaita/gtk-contained-dark.css", "Default/Default-dark.css"]
    };
    [(FOLDERS[0], bases[0]), (FOLDERS[1], bases[1])]
}

fn css(base: &str, palette: &Palette, frame: Frame) -> String {
    let mut css = format!("@import url(\"resource:///org/gtk/libgtk/theme/{base}\");\n");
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
        ("wiz_edge", wiz_ui::window::outline(palette, true)),
    ] {
        for name in names.split(' ') {
            let _ = writeln!(css, "@define-color {name} {};", hex(color));
        }
    }
    css + include_str!("app_theme.css") + &edge_rules(frame) + &mark_rules()
}

/// The corners of windows and the line around them. The built-in theme has
/// longer rules for some of it, so these name the same things. With `ssd` the
/// window manager draws the bar and the shadow, and only the bar can be cut.
fn edge_rules(frame: Frame) -> String {
    let (radius, line) = (frame.corners.radius(), frame.line.width());
    format!(
        "decoration {{ border-radius: {radius}px; \
         box-shadow: 0 0 0 {line}px @wiz_edge, 0 8px 24px rgba(0, 0, 0, 0.45); }}\n\
         decoration:backdrop {{ \
         box-shadow: 0 0 0 {line}px @wiz_line, 0 8px 24px rgba(0, 0, 0, 0.45); }}\n\
         window.csd {{ border-radius: {radius}px; }}\n\
         .ssd decoration {{ border-radius: {radius}px {radius}px 0 0; \
         box-shadow: 0 0 0 {line}px @wiz_edge; }}\n\
         .ssd decoration:backdrop {{ box-shadow: 0 0 0 {line}px @wiz_line; }}\n\
         headerbar, .titlebar, .titlebar:backdrop, headerbar:backdrop, \
         headerbar.default-decoration, .default-decoration.titlebar:not(headerbar), \
         window headerbar, window headerbar:backdrop, \
         .background .titlebar, .background .titlebar:backdrop {{ \
         border-radius: {radius}px {radius}px 0 0; }}\n\
         window headerbar:first-child:not(:last-child), \
         window headerbar:first-child:not(:last-child):backdrop {{ \
         border-radius: {radius}px 0 0 0; }}\n\
         window headerbar:last-child:not(:first-child), \
         window headerbar:last-child:not(:first-child):backdrop {{ \
         border-radius: 0 {radius}px 0 0; }}\n\
         .maximized decoration, .fullscreen decoration, \
         window.maximized, window.fullscreen, .maximized headerbar, .maximized .titlebar, \
         .fullscreen headerbar, .maximized headerbar:first-child:not(:last-child), \
         .maximized headerbar:last-child:not(:first-child) {{ border-radius: 0; }}\n"
    )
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
            write(&themes.join(name), &palette, Frame::default()).unwrap();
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
    fn windows_of_other_apps_have_the_corners_and_the_line_of_ours() {
        use wiz_ui::{Corners, Line};
        for (corners, line) in [
            (Corners::Square, Line::Thin),
            (Corners::Small, Line::Thick),
            (Corners::Round, Line::Thin),
        ] {
            let css = css("x", &Product::ShellWiz.palette(), Frame { corners, line });
            let (radius, line) = (corners.radius(), line.width());
            assert!(css.contains(&format!("decoration {{ border-radius: {radius}px;")));
            assert!(css.contains(&format!("0 0 0 {line}px @wiz_edge, 0 8px")));
            assert!(css.contains(&format!("0 0 0 {line}px @wiz_edge; }}")));
            assert!(css.contains(&format!("border-radius: {radius}px {radius}px 0 0;")));
        }
    }

    #[test]
    fn every_color_the_rules_use_is_defined() {
        let css = css("base.css", &Product::ShellWiz.palette(), Frame::default());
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
