//! The notification of something that is up, and its sound.
use super::{Message, send, state::Due};
use crate::{civil::clock_text, notices};
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

const LONGEST: Duration = Duration::from_secs(60);
const PAUSE: Duration = Duration::from_secs(1);
const PLAYERS: [&str; 2] = ["pw-play", "paplay"];

struct Ring {
    number: u64,
    note: u32,
    due: Due,
}

#[derive(Default)]
pub struct Ringing {
    up: Vec<Ring>,
    last: u64,
    sound: Option<Sound>,
}

/// Title and text of what is up.
fn words(due: &Due, twelve: bool) -> (String, String) {
    let at = clock_text(due.local, twelve);
    let kind = if due.alarm { "Alarm" } else { "Timer" };
    let name = if due.name.is_empty() { kind } else { &due.name };
    match (due.late, due.alarm) {
        (false, false) => (name.into(), format!("Time is up. It ended at {at}.")),
        (false, true) => (name.into(), format!("It is {at}.")),
        (true, false) => (format!("{name} ended"), format!("It ended at {at}.")),
        (true, true) if due.name.is_empty() => {
            ("Missed alarm".into(), format!("It was set for {at}."))
        }
        (true, true) => ("Missed alarm".into(), format!("{name} was set for {at}.")),
    }
}

impl Ringing {
    pub fn announce(&mut self, due: &Due, twelve: bool) {
        self.last += 1;
        let number = self.last;
        let (title, body) = words(due, twelve);
        // One that is too late only says so.
        if due.late {
            notices::post("Clock", &title, &body, 2, &[], None);
            return;
        }
        let actions = [("stop", "Stop"), ("snooze", "Snooze 5 min")];
        let heard = Arc::new(move |key: &str| send(Message::Answer(number, key.to_owned())));
        let note = notices::post("Clock", &title, &body, 2, &actions, Some(heard));
        self.up.push(Ring {
            number,
            note,
            due: due.clone(),
        });
        let sound = self.sound.get_or_insert_with(Sound::new);
        sound.until = Instant::now() + LONGEST;
    }

    /// A button was chosen. Returns what has to ring again later.
    pub fn answer(&mut self, number: u64, key: &str) -> Option<Due> {
        let at = self.up.iter().position(|ring| ring.number == number)?;
        let ring = self.up.remove(at);
        (key == "snooze").then_some(ring.due)
    }

    /// Keeps the sound going. True while something has to be watched.
    pub fn tick(&mut self) -> bool {
        // Closing the notification stops it as well.
        self.up.retain(|ring| notices::there(ring.note));
        let over = self
            .sound
            .as_ref()
            .is_none_or(|sound| Instant::now() >= sound.until);
        if self.up.is_empty() || over {
            self.sound = None;
            // A button still sends a word, and a closed note costs nothing.
            return false;
        }
        if let Some(sound) = &mut self.sound {
            sound.keep_playing();
        }
        true
    }
}

struct Sound {
    file: Option<PathBuf>,
    until: Instant,
    playing: Option<Child>,
    after: Instant,
    player: usize,
}

/// The alarm of the chosen sound theme, or the one every theme falls back to.
fn find(folders: &[PathBuf], theme: &str) -> Option<PathBuf> {
    let themes = [theme, "freedesktop"];
    let mut places = themes
        .iter()
        .filter(|theme| !theme.is_empty())
        .flat_map(|theme| {
            folders.iter().flat_map(move |folder| {
                let stereo = folder.join(theme).join("stereo");
                ["oga", "ogg", "wav"].map(|kind| stereo.join(format!("alarm-clock-elapsed.{kind}")))
            })
        });
    places.find(|path| path.is_file())
}

fn theme_file() -> Option<PathBuf> {
    let mut schemas = ["org.cinnamon.desktop.sound", "org.gnome.desktop.sound"].iter();
    let theme = schemas.find_map(|schema| crate::control::get(schema, "theme-name").ok());
    let own = shellwiz::native::absolute("XDG_DATA_HOME")
        .or_else(|| Some(std::env::home_dir()?.join(".local/share")));
    let folders: Vec<_> = own
        .map(|folder| folder.join("sounds"))
        .into_iter()
        .chain([PathBuf::from("/usr/share/sounds")])
        .collect();
    let theme = theme.unwrap_or_default();
    // A theme's name is one folder.
    find(&folders, if theme.contains('/') { "" } else { &theme })
}

impl Sound {
    fn new() -> Self {
        Self {
            file: theme_file(),
            until: Instant::now(),
            playing: None,
            after: Instant::now(),
            player: 0,
        }
    }

    fn keep_playing(&mut self) {
        if let Some(child) = &mut self.playing {
            match child.try_wait() {
                Ok(None) => return,
                Ok(Some(status)) if status.success() => {}
                _ => self.player += 1,
            }
            self.playing = None;
            self.after = Instant::now() + PAUSE;
        }
        let Some(file) = &self.file else { return };
        if Instant::now() < self.after {
            return;
        }
        self.after = Instant::now() + PAUSE;
        let mut command = Command::new(PLAYERS[self.player % PLAYERS.len()]);
        command.arg(file).stdin(Stdio::null());
        command.stdout(Stdio::null()).stderr(Stdio::null());
        match command.spawn() {
            Ok(child) => self.playing = Some(child),
            Err(_) => self.player += 1,
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        if let Some(mut child) = self.playing.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_up_is_said_in_plain_words() {
        let due = |alarm, late, name: &str| Due {
            local: 7 * 3600,
            name: name.into(),
            alarm,
            minutes: 10,
            late,
        };
        let said = |due| words(&due, false);
        assert_eq!(said(due(false, false, "")).0, "Timer");
        assert_eq!(said(due(false, true, "")).0, "Timer ended");
        assert_eq!(said(due(true, false, "Up")).1, "It is 07:00.");
        assert_eq!(said(due(true, true, "Up")).1, "Up was set for 07:00.");
        assert_eq!(said(due(true, true, "")).0, "Missed alarm");
    }

    #[test]
    fn the_theme_comes_before_the_common_sound() {
        let folder = std::env::temp_dir().join(format!("shellwiz-sounds-{}", std::process::id()));
        let put = |theme: &str| {
            let stereo = folder.join(theme).join("stereo");
            std::fs::create_dir_all(&stereo).unwrap();
            let file = stereo.join("alarm-clock-elapsed.oga");
            std::fs::write(&file, b"x").unwrap();
            file
        };
        let folders = [folder.clone()];
        assert_eq!(find(&folders, "sea"), None);
        let common = put("freedesktop");
        assert_eq!(find(&folders, "sea"), Some(common.clone()));
        assert_eq!(find(&folders, ""), Some(common));
        let own = put("sea");
        assert_eq!(find(&folders, "sea"), Some(own));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
