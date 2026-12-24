//! Gives the windows of other apps the Wiz look in ShellWiz's own session.
//!
//! The window manager draws title bars with the GTK theme, so one theme covers
//! those and the GTK apps themselves. It is chosen through the environment of
//! the session, which leaves the settings of other desktops alone.
use eframe::egui::Color32;
use std::{fmt::Write as _, fs, io, os::unix::fs::symlink, path::PathBuf};
use wiz_ui::{Palette, Product};

pub const NAME: &str = "ShellWiz";
/// GTK reads its theme name from this variable first.
pub const VARIABLE: &str = "GTK_THEME";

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
    let data = data()?;
    let palette = wiz_ui::theme::read()
        .ok()
        .flatten()
        .unwrap_or(Product::ShellWiz)
        .palette();
    for (folder, base) in [
        ("gtk-3.0", "Adwaita/gtk-contained-dark.css"),
        ("gtk-4.0", "Default/Default-dark.css"),
    ] {
        let folder: PathBuf = data.join("themes").join(NAME).join(folder);
        fs::create_dir_all(&folder)?;
        // Another session of the same user may be reading the old file.
        let draft = folder.join(format!(".gtk-{}.css", std::process::id()));
        fs::write(&draft, css(base, &palette))?;
        fs::rename(draft, folder.join("gtk.css"))?;
    }
    Ok(())
}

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
