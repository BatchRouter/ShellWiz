//! Our sounds as a sound theme, which apps on every desktop ask for. Cinnamon
//! names a file for each of its own events as well.
use super::{Event, file_name, names, write};
use crate::control;
use std::{
    fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const NAME: &str = "Wiz";
const THEME: &str = "theme-name";
const THEMES: [&str; 2] = ["org.cinnamon.desktop.sound", "org.gnome.desktop.sound"];
const CINNAMON: &str = "org.cinnamon.sounds";
/// The events that Cinnamon plays by itself. Which of them make a sound stays
/// as the person chose it.
const FILES: [(&str, &str, Event); 13] = [
    (THEMES[0], "volume-sound-file", Event::Volume),
    (CINNAMON, "notification-file", Event::Message),
    (CINNAMON, "plug-file", Event::Connected),
    (CINNAMON, "unplug-file", Event::Removed),
    (CINNAMON, "login-file", Event::Hello),
    (CINNAMON, "logout-file", Event::Goodbye),
    (CINNAMON, "switch-file", Event::Window),
    (CINNAMON, "map-file", Event::Window),
    (CINNAMON, "close-file", Event::Window),
    (CINNAMON, "minimize-file", Event::Window),
    (CINNAMON, "maximize-file", Event::Window),
    (CINNAMON, "unmaximize-file", Event::Window),
    (CINNAMON, "tile-file", Event::Window),
];
/// What was chosen before ours, in the settings folder.
const BEFORE: &str = "sounds-before.json";
const PLAYERS: [&str; 3] = ["pw-play", "paplay", "aplay"];
const LONGEST: Duration = Duration::from_secs(20);

/// Schema, key and value.
type Kept = Vec<(String, String, String)>;

fn schema() -> Option<&'static str> {
    let mut schemas = THEMES.into_iter();
    schemas.find(|schema| control::has_key(schema, THEME))
}

fn folder() -> Result<PathBuf, String> {
    let data = shellwiz::native::absolute("XDG_DATA_HOME")
        .or_else(|| Some(std::env::home_dir()?.join(".local/share")))
        .ok_or("There is no home folder.")?;
    Ok(data.join("sounds").join(NAME))
}

/// Writes the theme when it is not there, and names the folder of its files.
fn theme() -> Result<PathBuf, String> {
    let folder = folder()?;
    save(&folder).map_err(|error| format!("The sounds could not be saved: {error}"))?;
    Ok(folder.join("stereo"))
}

fn save(folder: &Path) -> io::Result<()> {
    let files = folder.join("stereo");
    write(&files)?;
    for (event, _) in super::EVENTS {
        for name in names(event).iter().skip(1) {
            match symlink(file_name(event), files.join(format!("{name}.wav"))) {
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
                _ => {}
            }
        }
    }
    let index = "[Sound Theme]\nName=Wiz\nInherits=freedesktop\nDirectories=stereo\n\n\
                 [stereo]\nOutputProfile=stereo\n";
    fs::write(folder.join("index.theme"), index)
}

pub fn chosen() -> Option<bool> {
    Some(control::get(schema()?, THEME).ok()? == NAME)
}

pub fn choose(on: bool) -> Result<(), String> {
    let schema = schema().ok_or("This desktop keeps its sounds somewhere else.")?;
    let settings = shellwiz::settings_dir().ok_or("There is no settings folder.")?;
    let now = control::get(schema, THEME)? == NAME;
    if !on {
        return if now {
            give_back(&settings.join(BEFORE), schema)
        } else {
            Ok(())
        };
    }
    let files = theme()?;
    let keys: Vec<_> = FILES
        .into_iter()
        .filter(|(schema, key, _)| control::has_key(schema, key))
        .collect();
    if !now {
        let kept: Result<Kept, String> = keys
            .iter()
            .map(|(schema, key, _)| (*schema, *key))
            .chain([(schema, THEME)])
            .map(|(schema, key)| Ok((schema.into(), key.into(), control::get(schema, key)?)))
            .collect();
        let text = serde_json::to_vec(&kept?).map_err(|error| error.to_string())?;
        crate::looks::save(&settings.join(BEFORE), &text)
            .map_err(|error| format!("The sounds from before could not be kept: {error}"))?;
    }
    for (schema, key, event) in keys {
        let file = files.join(file_name(event));
        control::set(schema, key, &control::text(&file.to_string_lossy()))?;
    }
    // Last, because this one says that ours are chosen.
    control::set(schema, THEME, &control::text(NAME))
}

/// Only what is still ours, because the person may have picked another file
/// for one event since then.
fn give_back(before: &Path, schema: &str) -> Result<(), String> {
    let kept: Kept = fs::read(before)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default();
    let ours = folder()?;
    for (schema, key, value) in &kept {
        let now = control::get(schema, key)?;
        if now == NAME || Path::new(&now).starts_with(&ours) {
            control::set(schema, key, &control::text(value))?;
        }
    }
    if control::get(schema, THEME)? == NAME {
        control::reset(schema, THEME)?;
    }
    Ok(())
}

pub fn listen(event: Event) -> Result<(), String> {
    play_file(&theme()?.join(file_name(event)))
}

pub fn play_file(file: &Path) -> Result<(), String> {
    if !file.is_file() {
        return Err("The sound file is gone.".into());
    }
    let mut problem = String::new();
    for player in PLAYERS {
        match control::run(player, &[&file.to_string_lossy()], LONGEST) {
            Ok(_) => return Ok(()),
            Err(error) => problem = error,
        }
    }
    Err(format!("The sound could not be played. {problem}"))
}

/// For what this program handles itself, such as notifications when no other
/// program shows them. Does nothing unless ours are chosen.
pub fn play(event: Event) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    // Many at once would only be noise.
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let work = move || {
        if chosen() == Some(true)
            && let Err(error) = listen(event)
        {
            crate::log(&format!("Sound: {error}"));
        }
        BUSY.store(false, Ordering::Release);
    };
    let started = std::thread::Builder::new().name("sound".into()).spawn(work);
    if started.is_err() {
        BUSY.store(false, Ordering::Release);
    }
}

/// Puts the sounds back that were changed during a trial, which kept its
/// settings in this folder.
pub fn end_trial(settings: &Path) -> Result<(), String> {
    let before = settings.join(BEFORE);
    let Some(schema) = schema().filter(|_| before.is_file()) else {
        return Ok(());
    };
    give_back(&before, schema)?;
    remove(&folder()?);
    Ok(())
}

/// Only what `save` made, so nothing else can be lost.
fn remove(folder: &Path) {
    let files = folder.join("stereo");
    for name in super::EVENTS.iter().flat_map(|(_, names)| *names) {
        let _ = fs::remove_file(files.join(format!("{name}.wav")));
    }
    let _ = fs::remove_dir(files);
    let _ = fs::remove_file(folder.join("index.theme"));
    let _ = fs::remove_dir(folder);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_answers_to_every_name_and_leaves_nothing_behind() {
        let folder = std::env::temp_dir().join(format!("wiz-sounds-{}", std::process::id()));
        // Twice, because it is also written over itself.
        for _ in 0..2 {
            save(&folder).unwrap();
        }
        for name in super::super::EVENTS.iter().flat_map(|(_, names)| *names) {
            let file = fs::read(folder.join(format!("stereo/{name}.wav"))).unwrap();
            assert_eq!(&file[..4], b"RIFF", "{name}");
        }
        remove(&folder);
        assert!(!folder.exists());
    }
}
