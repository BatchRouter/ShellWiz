//! Our colors in Qt apps, with nothing that has to be installed.
//!
//! Qt reads the settings file of another desktop, `kdeglobals`, when it is asked
//! to. Ours is in a folder of its own behind the person's configuration folder,
//! so whatever they wrote in theirs still counts, key by key. Qt comes with a
//! part that follows GTK instead, and where that is installed it goes first:
//! from Qt 6.5 it takes over the GTK colors, so our GTK theme covers those apps,
//! and older ones keep colors of their own. Nothing from outside can change that.
use crate::{app_theme, control};
use eframe::egui::Color32;
use std::{
    ffi::OsString,
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
};
use wiz_ui::Palette;

const PLATFORM: &str = "QT_QPA_PLATFORMTHEME";
const VERSION: &str = "KDE_SESSION_VERSION";
const FOLDERS: &str = "XDG_CONFIG_DIRS";
const FILE: &str = "kdeglobals";
/// Where X11 sessions read what a person wants set at sign-in.
const SIGN_IN: &str = ".xprofile";
const START: &str = "# >>> shellwiz qt";
const END: &str = "# <<< shellwiz qt\n";
/// Said on the first line, so that turning it off leaves the file as it was.
const MADE_FILE: &str = " +file";
const MADE_LINE: &str = " +line";
/// What was there before a trial, in the settings folder of the trial.
const WAS: &str = "qt-before";
const WAS_COLORS: &str = "qt-colors-before";

fn folder() -> io::Result<PathBuf> {
    Ok(app_theme::data()?.join("shellwiz/qt"))
}

fn sign_in_file() -> io::Result<PathBuf> {
    shellwiz::native::absolute("HOME")
        .map(|home| home.join(SIGN_IN))
        .ok_or_else(|| io::Error::other("there is no home folder"))
}

/// Writes the colors, and returns the folder they are in.
pub fn save(palette: &Palette) -> io::Result<PathBuf> {
    let chosen = |key| control::get("org.cinnamon.desktop.interface", key).unwrap_or_default();
    let text = colors(
        palette,
        &chosen("font-name"),
        &chosen("monospace-font-name"),
        &chosen("icon-theme"),
    );
    keep()?;
    let folder = folder()?;
    crate::looks::save(&folder.join(FILE), text.as_bytes())?;
    Ok(folder)
}

fn colors(palette: &Palette, font: &str, fixed: &str, icons: &str) -> String {
    let p = palette;
    let mut text = String::from("[General]\nwidgetStyle=fusion\n");
    for (key, name) in [("font", font), ("fixed", fixed)] {
        if let Some((family, size)) = font_of(name) {
            let _ = writeln!(text, "{key}=\"{family},{size},-1,5,50,0,0,0,0,0\"");
        }
    }
    // Without this, such apps open things with one click.
    text += "\n[KDE]\nSingleClick=false\nwidgetStyle=fusion\n";
    if !icons.is_empty() && !icons.contains(['\n', '\\', '"']) {
        let _ = write!(text, "\n[Icons]\nTheme={icons}\n");
    }
    for (group, back, front) in [
        ("Window", p.panel, p.text),
        ("Button", under_the_shine(p.surface, p.light), p.text),
        ("View", p.bg, p.text),
        ("Selection", p.accent, p.ink),
        ("Tooltip", p.surface, p.text),
    ] {
        let rgb = |c: Color32| format!("{},{},{}", c.r(), c.g(), c.b());
        let _ = write!(
            text,
            "\n[Colors:{group}]\nBackgroundNormal={}\nForegroundNormal={}\n",
            rgb(back),
            rgb(front)
        );
        if group == "View" {
            let _ = writeln!(
                text,
                "BackgroundAlternate={}\nForegroundInactive={}\nForegroundLink={}",
                rgb(p.panel),
                rgb(p.muted),
                rgb(p.accent)
            );
        }
    }
    text
}

/// The style that draws these apps makes a dark button lighter and grayer than
/// the color it is given, so it gets one that comes out as ours in the middle.
fn under_the_shine(color: Color32, light: bool) -> Color32 {
    if light {
        return color;
    }
    let channels = [color.r(), color.g(), color.b()].map(f32::from);
    let top = channels.into_iter().fold(0., f32::max);
    // It keeps about three quarters of the saturation.
    let strong = channels.map(|c| (top - (top - c) / 0.74).max(0.));
    let mut under = strong;
    // How much lighter depends on the color that is given, so a few rounds.
    for _ in 0..3 {
        let [r, g, b] = under;
        let gray = (r * 11. + g * 16. + b * 5.) / 32.;
        // Over the whole button lies a shine that adds 8 percent in its middle.
        let lighter = (1. + ((180. - gray) / 6.).max(1.) / 100.) * 1.08;
        under = strong.map(|c| c / lighter);
    }
    let [r, g, b] = under.map(|c| c.round() as u8);
    Color32::from_rgb(r, g, b)
}

/// The family and size in a name such as "Noto Sans 10".
fn font_of(name: &str) -> Option<(&str, u32)> {
    let (family, size) = name.trim().rsplit_once(' ')?;
    let size = size.parse().ok().filter(|size| (4..=72).contains(size))?;
    let family = family.strip_suffix(" Regular").unwrap_or(family);
    (!family.contains(['\n', '\\', '"', ','])).then_some((family, size))
}

/// What our own session adds to the environment. Nothing when the person chose
/// how Qt apps look.
pub fn session_env(
    folder: &Path,
    get: impl Fn(&str) -> Option<OsString>,
) -> Vec<(&'static str, OsString)> {
    let get = |name| get(name).filter(|value| !value.is_empty());
    if get(PLATFORM).is_some() {
        return Vec::new();
    }
    let mut folders = folder.as_os_str().to_owned();
    folders.push(":");
    folders.push(get(FOLDERS).unwrap_or_else(|| "/etc/xdg".into()));
    let mut vars = vec![(PLATFORM, "kde".into()), (FOLDERS, folders)];
    if get(VERSION).is_none() {
        vars.push((VERSION, "5".into()));
    }
    vars
}

/// The variables to take back at the end of our own session, each with the
/// value it gets. `None` removes it.
pub fn to_withdraw(
    folder: &Path,
    get: impl Fn(&str) -> Option<OsString>,
) -> Vec<(&'static str, Option<String>)> {
    let text = |name| get(name).and_then(|value| value.into_string().ok());
    let ours = format!("{}:", folder.display());
    let Some(rest) = text(FOLDERS).and_then(|all| all.strip_prefix(&ours).map(str::to_owned))
    else {
        return Vec::new();
    };
    let mut vars = vec![(FOLDERS, Some(rest))];
    for (name, value) in [(PLATFORM, "kde"), (VERSION, "5")] {
        if text(name).as_deref() == Some(value) {
            vars.push((name, None));
        }
    }
    vars
}

/// The folder of [`to_withdraw`] for this computer.
pub fn own_folder() -> Option<PathBuf> {
    folder().ok()
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

/// What is added to the sign-in file. It does nothing when the person chose
/// how Qt apps look, in a session of the desktop whose file this is, or when
/// our colors are gone.
fn block(folder: &Path, made: &str) -> String {
    let file = quoted(&folder.join(FILE));
    let folder = quoted(folder);
    format!(
        "{START}{made}\n\
         case \":${{XDG_CURRENT_DESKTOP-}}:\" in *:KDE:*) ;; *)\n\
         if [ -z \"${{{PLATFORM}-}}\" ] && [ -r {file} ]; then\n    \
         export {PLATFORM}=kde {VERSION}=\"${{{VERSION}:-5}}\"\n    \
         export {FOLDERS}={folder}:\"${{{FOLDERS}:-/etc/xdg}}\"\n\
         fi ;;\n\
         esac\n\
         {END}"
    )
}

/// The sign-in file with our lines. `None` when they are in it already.
fn with_block(before: Option<&str>, folder: &Path) -> Option<String> {
    let text = before.unwrap_or_default();
    if text.contains(START) {
        return None;
    }
    let (line, made) = match before {
        None => ("", MADE_FILE),
        Some(text) if !text.is_empty() && !text.ends_with('\n') => ("\n", MADE_LINE),
        Some(_) => ("", ""),
    };
    Some(format!("{text}{line}{}", block(folder, made)))
}

/// The sign-in file without our lines, and `None` in it when the file goes too.
/// Fails when somebody changed the lines, which then stay.
fn without_block(text: &str, folder: &Path) -> Result<Option<String>, ()> {
    let Some(start) = text.find(START) else {
        return Ok(Some(text.to_owned()));
    };
    let (head, tail) = text.split_at(start);
    let made = [MADE_FILE, MADE_LINE, ""]
        .into_iter()
        .find(|made| tail.starts_with(&block(folder, made)))
        .ok_or(())?;
    let tail = &tail[block(folder, made).len()..];
    let head = match made {
        MADE_LINE if tail.is_empty() => head.strip_suffix('\n').unwrap_or(head),
        _ => head,
    };
    let left = format!("{head}{tail}");
    Ok((made != MADE_FILE || !left.is_empty()).then_some(left))
}

fn read(file: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        text => text.map(Some),
    }
}

/// Whether the sign-in file has our lines.
fn added() -> bool {
    let text = sign_in_file().and_then(|file| read(&file));
    matches!(text, Ok(Some(text)) if text.contains(START))
}

/// Adds or removes our lines. It is written in place, which keeps a link and
/// the rights of the file.
fn switch(file: &Path, folder: &Path, on: bool) -> Result<(), String> {
    let fail = |error: io::Error| format!("The sign-in file could not be changed: {error}");
    let before = read(file).map_err(fail)?;
    let after = if on {
        match with_block(before.as_deref(), folder) {
            Some(after) => Some(after),
            None => return Ok(()),
        }
    } else {
        let Some(before) = &before else { return Ok(()) };
        without_block(before, folder)
            .map_err(|()| "The sign-in file was changed by hand, so it was left as it is.")?
    };
    match after {
        Some(after) if before.as_ref() == Some(&after) => Ok(()),
        Some(after) => fs::write(file, after).map_err(fail),
        None => fs::remove_file(file).map_err(fail),
    }
}

/// Turns our colors in Qt apps on or off on another desktop, from the next
/// sign-in on.
pub fn set_matching(on: bool) -> Result<(), String> {
    let fail = |error: io::Error| format!("The colors could not be saved: {error}");
    keep().map_err(fail)?;
    let folder = if on {
        save(&app_theme::palette()).map_err(fail)?
    } else {
        folder().map_err(fail)?
    };
    switch(&sign_in_file().map_err(fail)?, &folder, on)
}

/// Keeps the colors current once somebody has turned this on.
pub fn refresh(palette: &Palette) -> io::Result<()> {
    if added() {
        save(palette)?;
    }
    Ok(())
}

/// Notes how things were before a trial changes them for the first time.
fn keep() -> io::Result<()> {
    if shellwiz::native::trial().is_none() {
        return Ok(());
    }
    let settings = shellwiz::settings_dir().ok_or(io::ErrorKind::NotFound)?;
    keep_in(&settings, &folder()?, added())
}

fn keep_in(settings: &Path, folder: &Path, added: bool) -> io::Result<()> {
    if settings.join(WAS).exists() {
        return Ok(());
    }
    fs::create_dir_all(settings)?;
    if let Some(colors) = read(&folder.join(FILE))? {
        fs::write(settings.join(WAS_COLORS), colors)?;
    }
    fs::write(settings.join(WAS), if added { "on" } else { "off" })
}

/// Puts back what a trial changed.
pub fn end_trial(settings: &Path) -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    give_back(
        settings,
        &folder().map_err(text)?,
        &sign_in_file().map_err(text)?,
    )
}

fn give_back(settings: &Path, folder: &Path, sign_in: &Path) -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    let Some(was) = read(&settings.join(WAS)).map_err(text)? else {
        return Ok(());
    };
    switch(sign_in, folder, was == "on")?;
    match read(&settings.join(WAS_COLORS)).map_err(text)? {
        Some(colors) => crate::looks::save(&folder.join(FILE), colors.as_bytes()).map_err(text),
        None => {
            match fs::remove_file(folder.join(FILE)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(text(error)),
                _ => {}
            }
            // Stays when something else is in it.
            let _ = fs::remove_dir(folder);
            Ok(())
        }
    }
}

#[cfg(test)]
#[path = "qt_theme_tests.rs"]
mod tests;
