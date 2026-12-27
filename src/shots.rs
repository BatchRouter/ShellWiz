//! Screenshots and the color picker. Each window of this is a process of its
//! own, so the taskbar never waits for a picture and a crash takes nothing
//! else with it.

use std::{env, path::PathBuf, process::Command};

#[path = "shots/choose.rs"]
mod choose;
#[path = "shots/color.rs"]
mod color;
#[path = "shots/edit.rs"]
mod edit;
#[path = "shots/float.rs"]
mod float;
#[path = "shots/marks.rs"]
mod marks;
#[path = "linux/shots.rs"]
mod native;
#[path = "shots/page.rs"]
mod page;
#[path = "shots/pick.rs"]
mod pick;
#[path = "shots/picture.rs"]
mod picture;
#[path = "shots/reader.rs"]
mod reader;
#[path = "shots/record.rs"]
mod record;
#[path = "shots/save.rs"]
pub mod save;
#[path = "shots/window.rs"]
pub mod window;
#[path = "shots/words.rs"]
mod words;

pub use native::locked;
pub use record::recorded;

use picture::Picture;

/// The first word after this asks for one of these windows.
pub const OPTION: &str = "--shot";

/// What a command or a key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    /// The picker, which starts with an area.
    Pick,
    Area,
    /// The window in use, at once.
    Window,
    /// The window in use with all of the page in it, at once.
    Page,
    /// The screen in use, at once.
    Screen,
    CopyArea,
    CopyWindow,
    CopyScreen,
    /// The picker, and then the words in what was chosen.
    Text,
    Color,
    /// Records the screen, or ends the recording that runs.
    Record,
}

impl Take {
    const ALL: [(Self, &'static str); 11] = [
        (Self::Pick, "pick"),
        (Self::Area, "area"),
        (Self::Window, "window"),
        (Self::Page, "page"),
        (Self::Screen, "screen"),
        (Self::CopyArea, "copy-area"),
        (Self::CopyWindow, "copy-window"),
        (Self::CopyScreen, "copy-screen"),
        (Self::Text, "text"),
        (Self::Color, "color"),
        (Self::Record, "record"),
    ];

    fn word(self) -> &'static str {
        let mut all = Self::ALL.iter();
        all.find(|(take, _)| *take == self)
            .map_or("pick", |(_, word)| word)
    }

    fn of(word: &str) -> Option<Self> {
        let mut all = Self::ALL.iter();
        all.find(|(_, known)| *known == word).map(|(take, _)| *take)
    }
}

/// What this process is asked to do.
#[derive(Debug, PartialEq, Eq)]
enum Job {
    Take(Take),
    /// With a sentence about the picture, or none.
    Edit(PathBuf, String),
    Float(PathBuf),
    /// Reads the words in the picture.
    Words(PathBuf),
    Hold {
        mime: &'static str,
        file: PathBuf,
    },
    Count(PathBuf),
    Recorder(PathBuf),
    Recorded {
        sentence: String,
        file: Option<PathBuf>,
    },
}

fn job(words: &[String]) -> Option<Job> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    Some(match words[..] {
        ["edit", file] => Job::Edit(file.into(), String::new()),
        ["edit", file, sentence] => Job::Edit(file.into(), sentence.into()),
        ["float", file] => Job::Float(file.into()),
        ["words", file] => Job::Words(file.into()),
        ["hold", "image", file] => Job::Hold {
            mime: native::IMAGE,
            file: file.into(),
        },
        ["hold", "text", file] => Job::Hold {
            mime: native::TEXT,
            file: file.into(),
        },
        ["record-count", file] => Job::Count(file.into()),
        ["record-run", file] => Job::Recorder(file.into()),
        ["record-done", sentence, file] => Job::Recorded {
            sentence: sentence.into(),
            file: (!file.is_empty()).then(|| file.into()),
        },
        [take] => Job::Take(Take::of(take)?),
        _ => return None,
    })
}

/// Runs the process that was started with `OPTION`.
pub fn run(words: &[String]) -> Result<(), String> {
    match job(words).ok_or("Unknown screenshot request.")? {
        Job::Take(take) => begin(take).inspect_err(|error| {
            // Nothing opens over a locked screen.
            if !native::locked() {
                window::notice(error);
            }
        }),
        Job::Edit(file, said) => edit::run(Picture::take_from(&file)?, said),
        Job::Float(file) => float::run(Picture::take_from(&file)?),
        Job::Words(file) => words::run(Picture::take_from(&file)?),
        Job::Hold { mime, file } => {
            let data = std::fs::read(&file).map_err(|error| error.to_string());
            let _ = std::fs::remove_file(&file);
            native::hold(mime, data?)
        }
        Job::Count(file) => record::count(&file).or_else(|sentence| record::done(&sentence, None)),
        Job::Recorder(file) => crate::record::run(&file),
        Job::Recorded { sentence, file } => record::done(&sentence, file),
    }
}

const NO_WINDOW: &str = "There is no window to take a picture of.";

fn begin(take: Take) -> Result<(), String> {
    // The same key or command ends a recording, and a countdown is left alone.
    if take == Take::Record && (crate::record::stop() || crate::record::counting().is_none()) {
        return Ok(());
    }
    let scene = native::capture()?;
    let at_once = |area: Option<choose::Area>| -> Result<Picture, String> {
        let area = area.ok_or(NO_WINDOW)?;
        scene
            .picture
            .part(area)
            .ok_or("Nothing to see there.".into())
    };
    match take {
        Take::Pick | Take::Area => pick::run(scene, pick::For::Picture),
        Take::CopyArea => pick::run(scene, pick::For::Clipboard),
        Take::Text => pick::run(scene, pick::For::Text),
        Take::Record => pick::run(scene, pick::For::Video),
        Take::Window => show(at_once(scene.active)?),
        Take::Page => {
            let area = pick::units(&scene, scene.active.ok_or(NO_WINDOW)?);
            let (picture, said) = page::take(&scene, None, area)?;
            show_and_say(&picture, said.unwrap_or_default())
        }
        Take::Screen => show(at_once(scene.here())?),
        Take::CopyWindow => copy(&at_once(scene.active)?),
        Take::CopyScreen => copy(&at_once(scene.here())?),
        Take::Color => color::run(scene),
    }
}

/// Starts another process of this program for one of these windows.
fn spawn(words: &[&str]) -> Result<(), String> {
    let program = env::current_exe().map_err(|error| error.to_string())?;
    let mut command = Command::new(program);
    command.arg(OPTION).args(words);
    crate::catalog::detach(command)
}

/// Asked by a command or a key in the running taskbar.
pub fn start(take: Take) -> Result<(), String> {
    spawn(&[take.word()])
}

/// Hands a picture to a new process through a file that it deletes.
fn pass_on(to: &str, picture: &Picture) -> Result<(), String> {
    let file = save::runtime_file(&picture.raw())?;
    spawn(&[to, &file.to_string_lossy()])
}

/// Opens the window that shows what was taken.
fn show(picture: Picture) -> Result<(), String> {
    pass_on("edit", &picture)
}

/// The same, with a sentence about it.
fn show_and_say(picture: &Picture, sentence: &str) -> Result<(), String> {
    let file = save::runtime_file(&picture.raw())?;
    spawn(&["edit", &file.to_string_lossy(), sentence])
}

/// Keeps the picture on the clipboard after our windows close.
fn copy(picture: &Picture) -> Result<(), String> {
    let file = save::runtime_file(&picture.png()?)?;
    spawn(&["hold", "image", &file.to_string_lossy()])
}

fn copy_text(text: &str) -> Result<(), String> {
    let file = save::runtime_file(text.as_bytes())?;
    spawn(&["hold", "text", &file.to_string_lossy()])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn only_known_requests_are_taken() {
        for (take, word) in Take::ALL {
            assert_eq!(Take::of(word), Some(take));
            assert_eq!(job(&words(word)), Some(Job::Take(take)));
        }
        assert_eq!(
            job(&words("edit /a")),
            Some(Job::Edit("/a".into(), String::new()))
        );
        let done = |file: &str| {
            let words = ["record-done", "Saved.", file].map(str::to_owned);
            job(&words)
        };
        let none = Job::Recorded {
            sentence: "Saved.".into(),
            file: None,
        };
        assert_eq!(done(""), Some(none));
        for wrong in ["", "all", "area now", "hold sound /a", "edit", "record-run"] {
            assert_eq!(job(&words(wrong)), None, "{wrong}");
        }
    }
}
