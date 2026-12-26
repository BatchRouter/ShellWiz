//! What the search asks Linux to do: start programs, the dark look, the Trash,
//! ending programs and looking into files.
use super::content::{self, Ask, Hit, Offer, Shared};
use super::programs::{self, Facts, Me, Program};
use super::state::Outcome;
use crate::{control, tasks::Task};
use shellwiz::catalog::{self, desktop_entry};
#[path = "search/documents.rs"]
mod documents;
#[path = "search/inside.rs"]
mod inside;

use std::{
    fs,
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, PoisonError, atomic::AtomicBool, atomic::Ordering},
    time::Duration,
};

fn installed(name: &str) -> Option<PathBuf> {
    desktop_entry::find_program(name, &desktop_entry::Environment::current().path)
}

/// Whether the text inside files can be searched. Tests draw the same results
/// on every computer.
pub fn content_tool() -> bool {
    !cfg!(test) && installed("gwz").is_some()
}

/// Searches away from the screen until it is done or `stop` is set.
pub fn inside(
    ask: Ask,
    left_out: Vec<PathBuf>,
    stop: Arc<AtomicBool>,
    progress: Shared,
    changed: impl Fn() + Send + 'static,
) {
    let say = |progress: &Shared, change: &dyn Fn(&mut content::Progress)| {
        change(&mut progress.lock().unwrap_or_else(PoisonError::into_inner));
    };
    std::thread::spawn(move || {
        // Typing on should not start a search for every letter.
        std::thread::sleep(Duration::from_millis(250));
        let _one = inside::ONE.lock().unwrap_or_else(PoisonError::into_inner);
        if stop.load(Ordering::Acquire) {
            return;
        }
        let Some(tools) = installed("gwz").map(|grep| inside::Tools {
            grep,
            pdftotext: installed("pdftotext"),
        }) else {
            return;
        };
        let home = std::env::home_dir().unwrap_or_default();
        let places: Vec<_> = catalog::places()
            .into_iter()
            .map(|place| (place.label, place.path))
            .collect();
        let folders = match &ask.folder {
            Some(typed) => {
                let Some(folder) = inside::named(typed, &home, &places) else {
                    say(&progress, &|progress| {
                        progress.problem = Some(format!("There is no folder called “{typed}”"));
                    });
                    changed();
                    return;
                };
                vec![folder]
            }
            None => ["Documents", "Desktop", "Downloads"]
                .iter()
                .filter_map(|wanted| places.iter().find(|(name, _)| name == wanted))
                .map(|(_, path)| path.clone())
                .collect(),
        };
        let found = |lines: Vec<inside::Line>| {
            say(&progress, &|progress| {
                progress.hits.extend(lines.iter().map(|line| Hit {
                    path: line.path.clone(),
                    line: line.number,
                    text: line.text.clone(),
                    marks: line.marks.clone(),
                }));
            });
            changed();
        };
        inside::search(
            &tools,
            &folders,
            &ask.words,
            &left_out,
            content::MOST,
            &stop,
            found,
        );
        say(&progress, &|progress| progress.done = true);
        changed();
    });
}

/// What could be listed to make the search for names faster.
pub fn index_offer() -> Option<Offer> {
    if cfg!(test) {
        return None;
    }
    let (roots, rebuild) = catalog::index_offer()?;
    Some(Offer { roots, rebuild })
}

pub fn make_index(offer: &Offer) -> bool {
    catalog::make_index(&offer.roots, offer.rebuild)
}

/// What the open windows say about their programs.
pub struct Windows(Vec<(u32, String, String)>);

impl From<&[Task]> for Windows {
    fn from(tasks: &[Task]) -> Self {
        let window = |task: &Task| (task.pid, task.app.clone(), task.title.clone());
        Self(tasks.iter().map(window).collect())
    }
}

/// Starts a program with its arguments, never through a shell.
pub fn start(line: &[String], terminal: bool) -> Result<(), String> {
    let path = desktop_entry::Environment::current().path;
    let [name, arguments @ ..] = line else {
        return Err("There is nothing to start.".into());
    };
    let program = desktop_entry::find_program(name, &path)
        .ok_or_else(|| format!("There is no program called “{name}”."))?;
    let mut command = if terminal {
        let mut terminal = catalog::terminal(&path).ok_or("No terminal was found.")?;
        let first = terminal.remove(0);
        let mut command = Command::new(first);
        command.args(terminal).arg(program);
        command
    } else {
        Command::new(program)
    };
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(home) = std::env::home_dir().filter(|home| home.is_dir()) {
        command.current_dir(home);
    }
    // Its own session: what stops the taskbar does not stop it.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("{name} could not start: {error}."))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

const SCHEME: &str = "color-scheme";

/// The desktop's own schema, or the one apps read through the portal.
fn schema() -> Option<&'static str> {
    ["org.x.apps.portal", "org.gnome.desktop.interface"]
        .into_iter()
        .find(|schema| control::has_key(schema, SCHEME))
}

/// Whether apps are asked to be dark. None without such a choice.
pub fn dark() -> Option<bool> {
    let value = control::get(schema()?, SCHEME).ok()?;
    Some(value == "prefer-dark")
}

pub fn set_dark(on: bool) -> Result<(), String> {
    let value = if on { "prefer-dark" } else { "default" };
    let schema = schema().ok_or("This desktop has no such choice.")?;
    control::set(schema, SCHEME, &control::text(value))
}

/// The folders that hold trashed things: the home one and those of drives in
/// this computer. Others are left alone, because a silent server would hang.
fn trash_folders() -> Vec<PathBuf> {
    let user = unsafe { libc::getuid() };
    let data = shellwiz::native::absolute("XDG_DATA_HOME")
        .or_else(|| Some(std::env::home_dir()?.join(".local/share")));
    let mounts = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let drives = mounts
        .lines()
        .filter(|line| line.starts_with("/dev/"))
        .filter_map(|line| line.split(' ').nth(1))
        .map(|at| PathBuf::from(at.replace("\\040", " ")))
        .flat_map(|drive| {
            [
                drive.join(format!(".Trash-{user}/files")),
                drive.join(format!(".Trash/{user}/files")),
            ]
        });
    let mut folders: Vec<_> = data
        .map(|data| data.join("Trash/files"))
        .into_iter()
        .chain(drives)
        .collect();
    folders.sort();
    folders.dedup();
    folders
}

pub fn trash_count() -> Option<usize> {
    let count = |folder: &PathBuf| fs::read_dir(folder).map_or(0, |things| things.count());
    Some(trash_folders().iter().map(count).sum())
}

/// Deletes for good. The person was asked first.
pub fn empty_trash() -> Result<(), String> {
    control::run("gio", &["trash", "--empty"], Duration::from_secs(120))
        .map(drop)
        .map_err(|_| "The Trash could not be emptied.".into())
}

/// The state, parent and start time of a process.
fn stat(folder: &Path) -> Option<(char, u32, String)> {
    let stat = fs::read_to_string(folder.join("stat")).ok()?;
    // The name can contain spaces and brackets.
    let (_, fields) = stat.rsplit_once(')')?;
    let mut fields = fields.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let parent = fields.next()?.parse().ok()?;
    // Start time is field 22.
    Some((state, parent, fields.nth(17)?.to_owned()))
}

/// A command line in one row. The system puts a zero after every part.
fn words(line: &[u8]) -> String {
    let text = String::from_utf8_lossy(line);
    let parts: Vec<_> = text.split('\0').filter(|part| !part.is_empty()).collect();
    let flat = |character: char| {
        if character.is_control() {
            ' '
        } else {
            character
        }
    };
    parts.join(" ").chars().map(flat).take(200).collect()
}

fn facts(pid: u32) -> Option<Facts> {
    let folder = PathBuf::from(format!("/proc/{pid}"));
    let user = fs::metadata(&folder).ok()?.uid();
    let (state, parent, started) = stat(&folder)?;
    let own = fs::read_to_string(folder.join("comm")).unwrap_or_default();
    let file = fs::read_link(folder.join("exe"))
        .ok()
        .and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()));
    let names = std::iter::once(own.trim().to_owned())
        .chain(file)
        .filter(|name| !name.is_empty())
        .collect();
    let line = fs::read(folder.join("cmdline")).unwrap_or_default();
    (state != 'Z').then_some(Facts {
        pid,
        parent,
        user,
        names,
        line: words(&line),
        started,
    })
}

/// The programs of this person that may be ended.
pub fn programs(windows: Windows) -> Vec<Program> {
    let all: Vec<_> = fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|folder| facts(folder.file_name().to_str()?.parse().ok()?))
        .collect();
    let me = Me {
        pid: std::process::id(),
        user: unsafe { libc::getuid() },
    };
    programs::offered(&all, &me, &windows.0)
}

/// Whether this very process is still there.
fn running(pid: u32, started: &str) -> bool {
    stat(Path::new(&format!("/proc/{pid}")))
        .is_some_and(|(state, _, now)| state != 'Z' && now == started)
}

/// Asks the program to end, or ends it.
pub fn end(program: Program, force: bool) -> Outcome {
    let signal = if force { libc::SIGKILL } else { libc::SIGTERM };
    let mut refused = false;
    for (pid, started) in &program.processes {
        // A number that was used again belongs to something else.
        if let Ok(number) = i32::try_from(*pid)
            && number > 1
            && running(*pid, started)
        {
            refused |= unsafe { libc::kill(number, signal) } != 0;
        }
    }
    let left = || program.processes.iter().any(|(p, s)| running(*p, s));
    for _ in 0..30 {
        if !left() {
            return Outcome::Done;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if force || refused {
        return Outcome::Failed(format!("{} could not be ended.", program.name));
    }
    Outcome::Still(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_is_not_there_is_said() {
        let line = vec!["no-such-program-here".to_owned()];
        assert_eq!(
            start(&line, false),
            Err("There is no program called “no-such-program-here”.".into())
        );
    }

    #[test]
    fn a_command_line_is_one_row() {
        assert_eq!(
            words(b"python3\0my server.py\0\0a\nb\0"),
            "python3 my server.py a b"
        );
    }

    #[test]
    fn only_the_process_that_was_listed_is_ended() {
        let mut child = Command::new("sleep").arg("30").spawn().expect("sleep");
        let found = facts(child.id()).expect("facts");
        let mut program = Program::named("sleep");
        program.processes = vec![(found.pid, "another time".into())];
        assert!(matches!(end(program.clone(), true), Outcome::Done));
        assert!(child.try_wait().expect("state").is_none());
        program.processes = vec![(found.pid, found.started)];
        assert!(matches!(end(program, false), Outcome::Done));
        assert!(!child.wait().expect("ended").success());
    }
}
